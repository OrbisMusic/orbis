use crate::core_bus::OrbisCore;
use orbis_db::IngestTrack;
use orbis_db::tag_credits::extract_file_tag_graph;
use orbis_deck::{DeckLayout, DeckSandbox, DeckTheme};
use orbis_library::{fingerprint_file, reconcile_online_volumes};
use orbis_types::{CoreEvent, CurationState, Movement, OrbisResponse, Track, VolumeMode, Work};
use std::collections::{BTreeMap, HashSet};

/// Largest volume increase a single AI/MCP command may apply.
const AI_MAX_VOLUME_STEP: u8 = 10;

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

    pub(crate) fn bootstrap_graph_and_analysis(&mut self) {
        let pending = tracks_needing_ingest(&self.db, &self.tracks);
        if !pending.is_empty() {
            ingest_into_db(&self.db, &pending);
        }
        let _ = self.search.sync_from_db(&self.db);
        let analyzed = self.db.settled_analysis_ids(orbis_analysis::EMBEDDING_DIM).unwrap_or_default();
        for tr in &self.tracks {
            if !analyzed.contains(&tr.id) && tr.audio_path.exists() {
                self.analyzer.enqueue(tr.id.clone(), tr.audio_path.clone());
            }
        }
    }

    /// `persist: false` when the caller already wrote the tracks' rows (a folder scan, `scan_job`).
    pub(crate) fn handle_ingest_tracks(&mut self, incoming: Vec<Track>, append_to_queue: bool, persist: bool) -> OrbisResponse {
        let (mut fresh, mut retagged, mut queued) = (Vec::new(), Vec::new(), Vec::new());
        for tr in incoming {
            match self.track_index.get(&tr.id) {
                // Same file, new tags (retagged in another app): refresh DB and search, keep queue order.
                Some(&i) => {
                    if self.tracks[i] != tr {
                        self.tracks[i] = tr.clone();
                        retagged.push(tr);
                    }
                }
                None => {
                    self.track_index.insert(tr.id.clone(), self.tracks.len());
                    if append_to_queue {
                        queued.push(tr.id.clone());
                    }
                    fresh.push(tr.clone());
                    self.tracks.push(tr);
                }
            }
        }
        if !fresh.is_empty() || !retagged.is_empty() {
            if persist {
                let all: Vec<Track> = fresh.iter().chain(&retagged).cloned().collect();
                ingest_into_db(&self.db, &all);
            }
            let _ = self.search.sync_from_db(&self.db);
            for tr in &fresh {
                if std::fs::symlink_metadata(&tr.audio_path).is_ok_and(|m| m.file_type().is_file()) {
                    self.analyzer.enqueue(tr.id.clone(), tr.audio_path.clone());
                }
            }
            self.emit(CoreEvent::LibraryUpdated { track_count: self.tracks.len() });
        }
        // After the ingest: the queue holds catalog rows, which it just wrote.
        let (entries, _) = self.queue_entries(&queued, false);
        self.queue.append(entries);
        OrbisResponse::Ok { message: format!("ingested {} tracks, refreshed {}", fresh.len(), retagged.len()) }
    }

    /// The library copy and DB shrink. The queue drops the tracks here, while their rows still map to these ids (the
    /// UI's `RemoveIds` that follows finds none left).
    pub(crate) fn handle_remove_tracks(&mut self, ids: Vec<String>) -> OrbisResponse {
        let rows: HashSet<i64> = self.db.rows_for_ids(&ids).unwrap_or_default().into_iter().map(|(_, row, _)| row).collect();
        let removed = match self.db.forget_tracks(ids.clone()) {
            Ok(n) => n,
            Err(e) => return OrbisResponse::Error { code: "remove_failed".into(), message: e.to_string() },
        };
        let gone: std::collections::HashSet<&String> = ids.iter().collect();
        self.tracks.retain(|t| !gone.contains(&t.id));
        self.track_index = self.tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let _ = self.search.sync_from_db(&self.db);
        self.orbit_cache = None;
        let len = self.queue.len();
        let positions = self.queue.remove_ids(&rows);
        if !positions.is_empty() {
            self.slot = crate::queue_ops::slot_after_removal(len, self.slot, &positions);
            self.load_current_at(0.0, false);
        }
        self.emit(CoreEvent::LibraryUpdated { track_count: self.tracks.len() });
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

    pub(crate) fn apply_tag_patches_in_memory(&mut self, patches: &[orbis_types::TagPatch]) {
        let mut updated = Vec::new();
        for patch in patches {
            if let Some(tr) = self.track_index.get(&patch.track_id).map(|&i| &mut self.tracks[i]) {
                if let Some(ref v) = patch.title {
                    tr.title = v.clone();
                }
                if let Some(ref v) = patch.artist {
                    tr.artist = v.clone();
                }
                if let Some(ref v) = patch.album {
                    tr.album = v.clone();
                }
                if let Some(ref v) = patch.genre {
                    tr.genre = v.clone();
                }
                updated.push(tr.clone());
            }
        }
        if !updated.is_empty() {
            ingest_into_db(&self.db, &updated);
            let _ = self.search.sync_from_db(&self.db);
        }
    }

    pub(crate) fn poll_watcher(&mut self, force_volume_reconcile: bool) {
        let Some(ref mut w) = self.watcher else { return };
        let changed = w.poll_changed_paths();
        let volumes_changed = w.volumes_changed() | force_volume_reconcile;
        let mut gone = std::collections::HashSet::new();
        let known: HashSet<&std::path::Path> = self.tracks.iter().map(|t| t.audio_path.as_path()).collect();
        let (mut retagged, mut unknown) = (Vec::new(), Vec::new());
        for path in changed {
            if path.is_file() {
                if known.contains(path.as_path()) {
                    retagged.extend(orbis_db::scanner::read_track_from_path(&path));
                } else {
                    unknown.push(path);
                }
            } else if !path.exists() {
                gone.insert(path);
            }
        }
        drop(known);
        // Marked offline before the relink thread below queues its writes, so a move ends up online.
        let gone_ids: Vec<String> = self.tracks.iter().filter(|t| gone.contains(&t.audio_path)).map(|t| t.id.clone()).collect();
        for id in &gone_ids {
            let _ = self.db.set_online(id, false);
        }
        let moved = !unknown.is_empty();
        // A copy of thousands of files must not freeze play/pause: fingerprint moved files off the core thread.
        if moved {
            let db = self.db.clone();
            std::thread::spawn(move || {
                for path in unknown {
                    if let Ok(fp) = fingerprint_file(&path) {
                        let _ = db.relink_by_fingerprint(&fp, &path);
                    }
                }
            });
        }
        if !retagged.is_empty() {
            let _ = self.handle_ingest_tracks(retagged, false, true);
        }
        if volumes_changed {
            let _ = reconcile_online_volumes(&self.db, &self.tracks);
        }
        // Gone files are hidden (`missing`), never deleted: an unmounted disk or a move must not cost a row.
        if volumes_changed || !gone_ids.is_empty() || moved {
            self.spawn_reconcile();
        }
        if volumes_changed || !gone_ids.is_empty() {
            self.orbit_cache = None;
        }
    }
}

/// Library tracks the core has never ingested: all of them on an empty table, else the catalog rows still at `search_seq = 0`.
fn tracks_needing_ingest(db: &orbis_db::OrbisDb, tracks: &[Track]) -> Vec<Track> {
    if !db.has_tracks().unwrap_or(false) {
        return tracks.to_vec();
    }
    let pending = db.uningested_track_ids().unwrap_or_default();
    tracks.iter().filter(|t| pending.contains(&t.id)).cloned().collect()
}

/// Writes the tracks' graph rows (fingerprint, credits, works) and search docs through the writer.
pub(crate) fn ingest_into_db(db: &orbis_db::OrbisDb, tracks: &[Track]) {
    let (items, works) = build_ingest_batch(tracks);
    let _ = db.ingest_batch(items);
    for (w, mvs) in works {
        let _ = db.save_work(w, mvs);
    }
}

fn build_ingest_batch(tracks: &[Track]) -> (Vec<IngestTrack>, Vec<(Work, Vec<Movement>)>) {
    let mut items = Vec::with_capacity(tracks.len());
    let mut works_map: BTreeMap<String, (Work, Vec<Movement>)> = BTreeMap::new();
    for t in tracks {
        let exists = std::fs::symlink_metadata(&t.audio_path).is_ok_and(|m| m.file_type().is_file());
        let fp = if exists { fingerprint_file(&t.audio_path).unwrap_or_default() } else { String::new() };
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::tracks_needing_ingest;
    use orbis_db::{IngestTrack, OrbisDb};
    use orbis_types::Track;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            album: "A".into(),
            artist: "B".into(),
            genre: "Jazz".into(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/nonexistent/{id}.flac").into(),
        }
    }

    #[test]
    fn bootstrap_ingests_only_rows_the_core_never_saw() {
        let dir = std::env::temp_dir().join(format!("orbis-control-bootstrap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("orbis.sqlite");
        let db = OrbisDb::open(&path).unwrap();
        let all = [track("ingested"), track("ui-only")];
        let ids = |v: Vec<Track>| v.into_iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(ids(tracks_needing_ingest(&db, &all)), ["ingested", "ui-only"], "an empty table ingests everything");

        db.store(orbis_types::StoreWrite::UserTracks(all.to_vec())).unwrap();
        db.ingest_batch(vec![IngestTrack {
            track: all[0].clone(),
            label: String::new(),
            fingerprint_blake3: String::new(),
            curation: Default::default(),
            credits: Vec::new(),
            year: None,
            facts: Default::default(),
        }])
        .unwrap();
        assert_eq!(ids(tracks_needing_ingest(&db, &all)), ["ui-only"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
