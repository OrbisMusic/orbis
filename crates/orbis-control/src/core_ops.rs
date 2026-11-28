use crate::core_bus::OrbisCore;
use orbis_analysis::OrbitIndex;
use orbis_db::tag_credits::extract_file_tag_graph;
use orbis_db::IngestTrack;
use orbis_deck::{DeckLayout, DeckSandbox, DeckTheme};
use orbis_library::{fingerprint_file, reconcile_online_volumes};
use orbis_types::{CoreEvent, CurationState, Movement, OrbisResponse, PlaybackPolicy, Track, VolumeMode, Work};
use std::collections::{BTreeMap, HashSet};

impl OrbisCore {
    pub(crate) fn is_dop_locked(&self) -> bool {
        self.current_track().is_some_and(|t| t.is_dsd)
            && matches!(self.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware)
    }

    pub(crate) fn dop_locked_error(code: &str, action: &str) -> OrbisResponse {
        OrbisResponse::Error {
            code: code.into(),
            message: format!("DoP v1.1 interlock: {action} is blocked on BitPerfectDoP; switch to Dsp64Bit"),
        }
    }

    pub(crate) fn handle_set_volume(&mut self, volume: u8) -> OrbisResponse {
        if self.is_dop_locked() {
            return Self::dop_locked_error("dop_volume_locked", "software volume");
        }
        self.volume = volume.min(100);
        self.muted = false;
        self.sync_dsp();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn step_queue(&mut self, delta: isize) -> OrbisResponse {
        if self.queue.is_empty() { return OrbisResponse::Snapshot(self.snapshot()); }
        let len = self.queue.len() as isize;
        self.slot = (self.slot as isize + delta).rem_euclid(len) as usize;
        if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, 0.0, tr.duration, self.playing);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }
    pub(crate) fn bootstrap_graph_and_analysis(&mut self) {
        let existing_embs = self.db.list_tracks_with_embeddings().unwrap_or_default();
        if existing_embs.is_empty() && !self.tracks.is_empty() {
            let (items, works) = build_ingest_batch(&self.tracks);
            let _ = self.db.ingest_batch(items);
            for (w, mvs) in works { let _ = self.db.save_work(w, mvs); }
        }
        let _ = self.search.sync_from_db(&self.db);
        let analyzed: HashSet<String> = self
            .db
            .list_tracks_with_embeddings()
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, _, _, mel)| mel.len() == 64)
            .map(|(id, _, _, _)| id)
            .collect();
        for tr in &self.tracks {
            if !analyzed.contains(&tr.id) && tr.audio_path.exists() {
                self.analyzer.enqueue(tr.id.clone(), tr.audio_path.clone());
            }
        }
    }

    pub(crate) fn handle_ingest_tracks(&mut self, incoming: Vec<Track>, append_to_queue: bool) -> OrbisResponse {
        let mut seen: HashSet<String> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let mut fresh = Vec::new();
        for tr in incoming {
            if seen.insert(tr.id.clone()) {
                if append_to_queue {
                    self.queue.push(tr.id.clone());
                }
                fresh.push(tr.clone());
                self.tracks.push(tr);
            }
        }
        if !fresh.is_empty() {
            let (items, works) = build_ingest_batch(&fresh);
            let _ = self.db.ingest_batch(items);
            for (w, mvs) in works { let _ = self.db.save_work(w, mvs); }
            let _ = self.search.sync_from_db(&self.db);
            for tr in &fresh {
                if std::fs::symlink_metadata(&tr.audio_path).is_ok_and(|m| m.file_type().is_file()) {
                    self.analyzer.enqueue(tr.id.clone(), tr.audio_path.clone());
                }
            }
            self.emit(CoreEvent::LibraryUpdated { track_count: self.tracks.len() });
        }
        OrbisResponse::Ok { message: format!("ingested {} tracks", fresh.len()) }
    }

    pub(crate) fn handle_generated_deck(
        &mut self,
        slug: String,
        layout_json: String,
        theme_json: Option<String>,
        widget_js: Option<String>,
    ) -> OrbisResponse {
        if slug.len() > 64 || layout_json.len() > 64 * 1024
            || theme_json.as_ref().is_some_and(|s| s.len() > 32 * 1024)
            || widget_js.as_ref().is_some_and(|s| s.len() > 64 * 1024)
        {
            return OrbisResponse::Error {
                code: "deck_too_large".into(),
                message: "generated deck payload exceeds size limits".into(),
            };
        }
        if let Some(ref js) = widget_js {
            let check = DeckSandbox::default().render_widget(js, orbis_deck::PREVIEW_STATE_JSON);
            if check.tripped {
                return OrbisResponse::Error {
                    code: "sandbox_rejected".into(),
                    message: check.error.unwrap_or_else(|| "widget failed sandbox".into()),
                };
            }
        }
        let layout = match serde_json::from_str::<DeckLayout>(&layout_json) {
            Ok(l) => l,
            Err(e) => {
                return OrbisResponse::Error {
                    code: "invalid_layout".into(),
                    message: format!("invalid deck layout JSON: {e}"),
                };
            }
        };
        let mut theme = match theme_json.as_deref() {
            Some(raw) => match serde_json::from_str::<DeckTheme>(raw) {
                Ok(t) => t,
                Err(e) => {
                    return OrbisResponse::Error {
                        code: "invalid_theme".into(),
                        message: format!("invalid deck theme JSON: {e}"),
                    };
                }
            },
            None => DeckTheme::default(),
        };
        // Generated decks may never reference arbitrary filesystem font paths.
        if let Some(ref fp) = theme.custom_font_path {
            let rel = std::path::Path::new(fp.trim());
            let simple_rel = !rel.is_absolute()
                && rel.components().all(|c| matches!(c, std::path::Component::Normal(_)));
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

    pub(crate) fn handle_orbit(&mut self, seed: String, limit: usize, policy: PlaybackPolicy) -> OrbisResponse {
        let seed_id = if seed.is_empty() { self.queue.get(self.slot).cloned().unwrap_or_default() } else { seed };
        let rows = self.db.list_tracks_with_embeddings().unwrap_or_default();
        let idx = OrbitIndex::build(rows);
        let cap = if limit == 0 { 15 } else { limit.min(100) };
        let mut picks: Vec<String> = idx.nearest(&seed_id, cap).into_iter().map(|(id, _)| id).collect();
        // Fallback when tracks are still undergoing background analysis: match same genre/different track.
        if picks.is_empty() {
            let seed_genre = self.tracks.iter().find(|t| t.id == seed_id).map(|t| t.genre.clone()).unwrap_or_default();
            picks = self
                .tracks
                .iter()
                .filter(|t| t.id != seed_id && (seed_genre.is_empty() || t.genre.eq_ignore_ascii_case(&seed_genre)))
                .take(cap)
                .map(|t| t.id.clone())
                .collect();
        }
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            let mut at = (self.slot + 1).min(self.queue.len());
            for id in picks {
                self.queue.insert(at, id);
                at += 1;
            }
            self.preload_next_slot();
        } else if !picks.is_empty() {
            self.queue = picks;
            self.slot = 0;
            self.playing = true;
            if let Some(tr) = self.current_track().cloned() {
                self.audio.load(tr.audio_path, 0.0, tr.duration, true);
                self.loaded_track_id = Some(tr.id);
                self.sync_dsp();
                self.preload_next_slot();
            }
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn apply_tag_patches_in_memory(&mut self, patches: &[orbis_types::TagPatch]) {
        let mut updated = Vec::new();
        for patch in patches {
            if let Some(tr) = self.tracks.iter_mut().find(|t| t.id == patch.track_id) {
                if let Some(ref v) = patch.title { tr.title = v.clone(); }
                if let Some(ref v) = patch.artist { tr.artist = v.clone(); }
                if let Some(ref v) = patch.album { tr.album = v.clone(); }
                if let Some(ref v) = patch.genre { tr.genre = v.clone(); }
                updated.push(tr.clone());
            }
        }
        if !updated.is_empty() {
            let (items, works) = build_ingest_batch(&updated);
            let _ = self.db.ingest_batch(items);
            for (w, mvs) in works { let _ = self.db.save_work(w, mvs); }
            let _ = self.search.sync_from_db(&self.db);
        }
    }

    pub(crate) fn poll_watcher(&mut self, force_volume_reconcile: bool) {
        let Some(ref mut w) = self.watcher else { return };
        let changed = w.poll_changed_paths();
        let volumes_changed = w.volumes_changed() | force_volume_reconcile;
        let mut gone = std::collections::HashSet::new();
        for path in changed {
            if path.is_file() {
                if let Ok(fp) = fingerprint_file(&path) { let _ = self.db.relink_by_fingerprint(&fp, &path); }
            } else if !path.exists() {
                gone.insert(path);
            }
        }
        // Deleted files outside /Volumes are not covered by the per-volume reconcile below.
        if !gone.is_empty() {
            for tr in self.tracks.iter().filter(|t| gone.contains(&t.audio_path)) { let _ = self.db.set_online(&tr.id, false); }
        }
        if volumes_changed { let _ = reconcile_online_volumes(&self.db, &self.tracks); }
    }
}

fn build_ingest_batch(tracks: &[Track]) -> (Vec<IngestTrack>, Vec<(Work, Vec<Movement>)>) {
    let mut items = Vec::with_capacity(tracks.len());
    let mut works_map: BTreeMap<String, (Work, Vec<Movement>)> = BTreeMap::new();
    for t in tracks {
        let exists = std::fs::symlink_metadata(&t.audio_path).is_ok_and(|m| m.file_type().is_file());
        let fp = if exists { fingerprint_file(&t.audio_path).unwrap_or_default() } else { String::new() };
        let extracted = if exists { extract_file_tag_graph(&t.id, &t.artist, &t.title, &t.audio_path) } else { Default::default() };
        if let Some((w, mv)) = extracted.work {
            works_map.entry(w.id.clone()).or_insert_with(|| (w, Vec::new())).1.push(mv);
        }
        items.push(IngestTrack {
            track: t.clone(), label: extracted.label, fingerprint_blake3: fp,
            curation: CurationState::Standard, credits: extracted.credits,
        });
    }
    (items, works_map.into_values().collect())
}
