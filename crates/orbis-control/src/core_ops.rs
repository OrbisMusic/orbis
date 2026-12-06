mod tags;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
mod watcher;

use crate::core_bus::OrbisCore;
use orbis_db::tag_credits::extract_file_tag_graph;
use orbis_db::{IngestTrack, OrbisDb};
use orbis_deck::{DeckLayout, DeckSandbox, DeckTheme};
use orbis_library::fingerprint_file;
use orbis_types::{CoreEvent, CurationState, Movement, OrbisResponse, Track, VolumeMode, Work};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Largest volume increase a single AI/MCP command may apply.
const AI_MAX_VOLUME_STEP: u8 = 10;
/// Catalog rows one lookup reads when the core needs a batch of tracks (an ingest, tag edits, watcher events).
pub(crate) const READ_BATCH: usize = 500;

impl OrbisCore {
    pub(crate) fn is_dop_locked(&self) -> bool {
        self.current_track().is_some_and(|t| t.is_dsd) && matches!(self.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware)
    }

    pub(crate) fn dop_locked_error(code: &str, action: &str) -> OrbisResponse {
        OrbisResponse::Error { code: code.into(), message: format!("DoP v1.1 interlock: {action} is blocked on BitPerfectDoP; switch to Dsp64Bit") }
    }

    /// `from_ai`: raise at most `AI_MAX_VOLUME_STEP` per command and leave mute alone.
    pub(crate) fn handle_set_volume(&mut self, volume: u8, from_ai: bool) -> OrbisResponse {
        if self.is_dop_locked() {
            return Self::dop_locked_error("dop_volume_locked", "software volume");
        }
        self.volume = if from_ai { volume.min(self.volume.saturating_add(AI_MAX_VOLUME_STEP)) } else { volume }.min(100);
        if !from_ai {
            self.muted = false;
        }
        self.sync_dsp();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    /// `initial`: the start's library, ingested only into an empty catalog.
    pub(crate) fn bootstrap_graph_and_analysis(&mut self, initial: &[Track]) {
        ingest_pending(&self.db, initial);
        let _ = self.search.sync_from_db(&self.db);
        self.analyzer.start_backfill();
    }

    /// `known`: the incoming tracks the core had ingested before, as the catalog held them (`ingested_by_id`); the
    /// others are new. `persist: false` when the caller already wrote the tracks' rows and commits the search index
    /// itself (a folder scan, `scan_job`, which commits it at most every few seconds).
    pub(crate) fn handle_ingest_tracks(
        &mut self,
        incoming: Vec<Track>,
        mut known: HashMap<String, Track>,
        append_to_queue: bool,
        persist: bool,
    ) -> OrbisResponse {
        let (mut fresh, mut retagged, mut queued) = (Vec::new(), Vec::new(), Vec::new());
        for tr in incoming {
            match known.get_mut(&tr.id) {
                // Same file, new tags (retagged in another app): refresh DB and search, keep queue order.
                Some(old) => {
                    if *old != tr {
                        *old = tr.clone();
                        retagged.push(tr);
                    }
                }
                None => {
                    if append_to_queue {
                        queued.push(tr.id.clone());
                    }
                    fresh.push(tr.clone());
                    known.insert(tr.id.clone(), tr);
                }
            }
        }
        if !fresh.is_empty() || !retagged.is_empty() {
            if persist {
                let all: Vec<Track> = fresh.iter().chain(&retagged).cloned().collect();
                if let Err(e) = ingest_into_db(&self.db, &all) {
                    return OrbisResponse::Error { code: "ingest_failed".into(), message: e.to_string() };
                }
                let _ = self.search.sync_from_db(&self.db);
            }
            self.forget_cached_tracks();
            for tr in &fresh {
                self.analyzer.enqueue(tr.id.clone(), tr.audio_path.clone());
            }
            self.library_len += fresh.len();
            self.emit(CoreEvent::LibraryUpdated { track_count: self.library_len });
        }
        // After the ingest: the queue holds catalog rows, which it just wrote.
        match self.queue_entries(&queued) {
            Ok((entries, _)) => self.queue.append(entries),
            Err(e) => return crate::queue_ops::queue_read_failed(&e),
        }
        OrbisResponse::Ok { message: format!("ingested {} tracks, refreshed {}", fresh.len(), retagged.len()) }
    }

    /// The catalog shrinks. The queue drops the tracks here, while their rows still map to these ids (the UI's
    /// `RemoveIds` that follows finds none left).
    pub(crate) fn handle_remove_tracks(&mut self, ids: Vec<String>) -> OrbisResponse {
        // Read before anything is deleted: a failed read leaves the catalog and the queue as they are.
        let rows: HashSet<i64> = match self.db.rows_for_ids(&ids) {
            Ok(found) => found.into_iter().map(|(_, row, _)| row).collect(),
            Err(e) => return crate::queue_ops::queue_read_failed(&e),
        };
        let removed = match self.db.forget_tracks(ids.clone()) {
            Ok(n) => n,
            Err(e) => return OrbisResponse::Error { code: "remove_failed".into(), message: e.to_string() },
        };
        self.library_len = self.library_len.saturating_sub(usize::try_from(removed).unwrap_or(usize::MAX));
        self.forget_cached_tracks();
        let _ = self.search.sync_from_db(&self.db);
        let len = self.queue.len();
        let positions = self.queue.remove_ids(&rows);
        if !positions.is_empty() {
            self.slot = crate::queue_ops::slot_after_removal(len, self.slot, &positions);
            self.load_current_at(0.0, false);
        }
        self.emit(CoreEvent::LibraryUpdated { track_count: self.library_len });
        OrbisResponse::Ok { message: format!("removed {removed} tracks") }
    }

    pub(crate) fn handle_generated_deck(&mut self, slug: String, layout_json: String, theme_json: Option<String>, widget_js: Option<String>) -> OrbisResponse {
        if slug.len() > 64
            || layout_json.len() > 64 * 1024
            || theme_json.as_ref().is_some_and(|s| s.len() > 32 * 1024)
            || widget_js.as_ref().is_some_and(|s| s.len() > 64 * 1024)
        {
            return OrbisResponse::Error { code: "deck_too_large".into(), message: "generated deck payload exceeds size limits".into() };
        }
        if let Some(ref js) = widget_js {
            let check = DeckSandbox::default().render_widget(js, orbis_deck::PREVIEW_STATE_JSON);
            if check.tripped {
                return OrbisResponse::Error { code: "sandbox_rejected".into(), message: check.error.unwrap_or_else(|| "widget failed sandbox".into()) };
            }
        }
        let layout = match serde_json::from_str::<DeckLayout>(&layout_json) {
            Ok(l) => l,
            Err(e) => {
                return OrbisResponse::Error { code: "invalid_layout".into(), message: format!("invalid deck layout JSON: {e}") };
            }
        };
        let mut theme = match theme_json.as_deref() {
            Some(raw) => match serde_json::from_str::<DeckTheme>(raw) {
                Ok(t) => t,
                Err(e) => {
                    return OrbisResponse::Error { code: "invalid_theme".into(), message: format!("invalid deck theme JSON: {e}") };
                }
            },
            None => DeckTheme::default(),
        };
        // Generated decks may never reference arbitrary filesystem font paths.
        if let Some(ref fp) = theme.custom_font_path {
            let rel = std::path::Path::new(fp.trim());
            let simple_rel = !rel.is_absolute() && rel.components().all(|c| matches!(c, std::path::Component::Normal(_)));
            if !simple_rel {
                theme.custom_font_path = None;
            }
        }
        theme.normalize();
        match self.decks.save_new_personal(&slug, layout, theme, widget_js.as_deref()) {
            Ok(id) => {
                self.active_deck = id.clone();
                self.emit(CoreEvent::DeckChanged { deck_id: id.clone() });
                OrbisResponse::Ok { message: format!("activated deck {id}") }
            }
            Err(e) => OrbisResponse::Error { code: "deck_save_error".into(), message: e.to_string() },
        }
    }
}

/// Ingests the tracks the core has never ingested, one page at a time: all of `initial` on an empty table, else the
/// catalog rows still at `search_seq = 0`.
fn ingest_pending(db: &OrbisDb, initial: &[Track]) {
    if !db.has_tracks().unwrap_or(false) {
        if !initial.is_empty()
            && let Err(e) = ingest_into_db(db, initial)
        {
            eprintln!("orbis: startup ingest failed: {e}");
        }
        return;
    }
    let mut last_page = Vec::new();
    // Ingest sets `search_seq`, so each ask returns the next rows; a page that repeats means a write failed: stop.
    while let Ok(ids) = db.uningested_track_ids(READ_BATCH) {
        if ids.is_empty() || ids == last_page {
            break;
        }
        let tracks = db.tracks(&ids).unwrap_or_default();
        if let Err(e) = ingest_into_db(db, &tracks) {
            eprintln!("orbis: startup ingest failed: {e}");
            break;
        }
        last_page = ids;
    }
}

/// The catalog rows of `tracks` the core had ingested, by id (`handle_ingest_tracks`' `known`).
pub(crate) fn ingested_by_id(db: &OrbisDb, tracks: &[Track]) -> HashMap<String, Track> {
    let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
    ids.chunks(READ_BATCH).flat_map(|ids| db.ingested_tracks(ids).unwrap_or_default()).map(|t| (t.id.clone(), t)).collect()
}

/// Writes the tracks' graph rows (fingerprint, credits, works) and search docs through the writer.
pub(crate) fn ingest_into_db(db: &OrbisDb, tracks: &[Track]) -> crate::Result<()> {
    let (items, works) = build_ingest_batch(tracks, true);
    db.ingest_batch(items)?;
    for (w, mvs) in works {
        db.save_work(w, mvs)?;
    }
    Ok(())
}

/// Refreshes metadata and credits after in-place tag edits without re-hashing unchanged audio payloads.
pub(crate) fn refresh_tags_in_db(db: &OrbisDb, tracks: &[Track]) -> crate::Result<()> {
    let (items, works) = build_ingest_batch(tracks, false);
    db.ingest_batch(items)?;
    for (w, mvs) in works {
        db.save_work(w, mvs)?;
    }
    Ok(())
}

fn build_ingest_batch(tracks: &[Track], hash_audio: bool) -> (Vec<IngestTrack>, Vec<(Work, Vec<Movement>)>) {
    let mut items = Vec::with_capacity(tracks.len());
    let mut works_map: BTreeMap<String, (Work, Vec<Movement>)> = BTreeMap::new();
    for t in tracks {
        let exists = std::fs::symlink_metadata(&t.audio_path).is_ok_and(|m| m.file_type().is_file());
        let fp = if exists && hash_audio { fingerprint_file(&t.audio_path).unwrap_or_default() } else { String::new() };
        let extracted = if exists { extract_file_tag_graph(&t.id, &t.artist, &t.title, &t.audio_path) } else { Default::default() };
        if let Some((w, mut mv)) = extracted.work {
            let mvs = &mut works_map.entry(w.id.clone()).or_insert_with(|| (w, Vec::new())).1;
            // Missing/unparsable MOVEMENTNUMBER: a shared index would make INSERT OR REPLACE keep only one movement.
            if mv.index == 0 {
                mv.index = mvs.iter().map(|m| m.index).max().unwrap_or(0) + 1;
            }
            mvs.push(mv);
        }
        items.push(IngestTrack {
            track: t.clone(),
            label: extracted.label,
            fingerprint_blake3: fp,
            curation: CurationState::Standard,
            credits: extracted.credits,
            year: extracted.year,
            facts: extracted.facts,
        });
    }
    (items, works_map.into_values().collect())
}
