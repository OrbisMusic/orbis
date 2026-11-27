use crate::core_bus::OrbisCore;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_analysis::OrbitIndex;
use orbis_deck::{DeckLayout, DeckSandbox, DeckTheme};
use orbis_library::apply_tag_patches;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse, PlaybackPolicy, VolumeMode};

impl OrbisCore {
    pub fn handle_command(&mut self, cmd: OrbisCommand) -> OrbisResponse {
        match cmd {
            OrbisCommand::Play => {
                self.playing = !self.queue.is_empty();
                self.sync_loaded_play_state();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::Pause => {
                self.playing = false;
                self.audio.set_playing(false);
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::TogglePlay => {
                self.playing = !self.playing && !self.queue.is_empty();
                self.sync_loaded_play_state();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::Next => self.step_queue(1),
            OrbisCommand::Prev => self.step_queue(-1),
            OrbisCommand::Seek { seconds } => {
                self.audio.seek(seconds);
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::SetVolume { volume } => self.handle_set_volume(volume),
            OrbisCommand::SetVolumeMode { mode } => {
                self.volume_mode = mode;
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::SetMute { muted } => {
                self.muted = muted;
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::PlayTrack { track_id, policy } => self.handle_play_track(track_id, policy),
            OrbisCommand::EnqueueTrack { track_id } => {
                self.queue.push(track_id);
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::StartOrbitRadio { seed_track_id, limit, policy } => {
                self.handle_orbit(seed_track_id, limit, policy)
            }
            OrbisCommand::ApplyDsp { mut config } => {
                enforce_safe_headroom(&mut config);
                self.dsp = config;
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::ApplyGearProfile { profile_id } => {
                let Some(gp) = self.gear.get(&profile_id).cloned() else {
                    return OrbisResponse::Error {
                        code: "not_found".into(),
                        message: format!("unknown gear profile: {profile_id}"),
                    };
                };
                self.dsp = gp.dsp;
                if let Some(ref dev) = gp.output_device {
                    let _ = self.audio.select_target(dev, false, gp.resync_delay_ms);
                }
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::SwitchEdition { cluster_key, edition_label } => {
                if let Err(e) = self.db.set_preferred_edition(&cluster_key, &edition_label) {
                    return OrbisResponse::Error { code: "db_error".into(), message: e.to_string() };
                }
                self.emit_state_and_ledger();
                OrbisResponse::Ok { message: format!("switched {cluster_key} to {edition_label}") }
            }
            OrbisCommand::SetCuration { track_id, state } => {
                let _ = self.db.set_curation(&track_id, state);
                OrbisResponse::Ok { message: format!("{track_id} marked {}", state.as_str()) }
            }
            OrbisCommand::QueryLens { criteria } => match self.db.query_lens(&criteria) {
                Ok(res) => OrbisResponse::Lens(res),
                Err(e) => OrbisResponse::Error { code: "lens_error".into(), message: e.to_string() },
            },
            OrbisCommand::Search { query, limit } => {
                let _ = self.search.sync_from_db(&self.db);
                let cap = if limit == 0 { 25 } else { limit.min(100) };
                match self.search.unified_search(&query, cap) {
                    Ok(hits) => OrbisResponse::Search(hits),
                    Err(e) => OrbisResponse::Error { code: "search_error".into(), message: e.to_string() },
                }
            }
            OrbisCommand::SwitchDeck { deck_id } => {
                self.active_deck = deck_id.clone();
                self.emit(CoreEvent::DeckChanged { deck_id });
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::ResetDeckSafe => {
                self.active_deck = "studio-reference".into();
                self.emit(CoreEvent::DeckChanged { deck_id: self.active_deck.clone() });
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::ApplyGeneratedDeck { slug, layout_json, theme_json, widget_js } => {
                self.handle_generated_deck(slug, layout_json, theme_json, widget_js)
            }
            OrbisCommand::StageTagEdits { patches, dry_run } => match apply_tag_patches(&self.tracks, &patches, dry_run) {
                Ok(diffs) => OrbisResponse::TagPreview { applied: !dry_run, diffs },
                Err(e) => OrbisResponse::Error { code: "tag_error".into(), message: e.to_string() },
            },
            OrbisCommand::SelectTarget { name, exclusive, resync_delay_ms } => {
                let info = self.audio.select_target(&name, exclusive, resync_delay_ms);
                self.emit_state_and_ledger();
                OrbisResponse::Targets(vec![info])
            }
            OrbisCommand::ListTargets => OrbisResponse::Targets(self.audio.list_targets()),
            OrbisCommand::GetSnapshot => OrbisResponse::Snapshot(self.snapshot()),
            OrbisCommand::GetLedger => match self.current_track() {
                Some(t) => OrbisResponse::Ledger(self.audio.build_ledger(t, &self.dsp, self.volume_mode, self.volume)),
                None => OrbisResponse::Error { code: "no_track".into(), message: "no active track".into() },
            },
            OrbisCommand::GetMeter => OrbisResponse::Meter(self.audio.meter_snapshot()),
        }
    }

    fn handle_set_volume(&mut self, volume: u8) -> OrbisResponse {
        if let Some(cur) = self.current_track()
            && cur.is_dsd
            && matches!(self.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware)
        {
            return OrbisResponse::Error {
                code: "dop_volume_locked".into(),
                message: "DoP v1.1 interlock: software volume is blocked on BitPerfectDoP; switch to Dsp64Bit".into(),
            };
        }
        self.volume = volume.min(100);
        self.muted = false;
        self.sync_dsp();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    fn handle_generated_deck(
        &mut self,
        slug: String,
        layout_json: String,
        theme_json: Option<String>,
        widget_js: Option<String>,
    ) -> OrbisResponse {
        if let Some(ref js) = widget_js {
            let check = DeckSandbox::default().render_widget(js, r#"{"playing":false,"trackTitle":"Preview","peakL":0.1,"peakR":0.1}"#);
            if check.tripped {
                return OrbisResponse::Error {
                    code: "sandbox_rejected".into(),
                    message: check.error.unwrap_or_else(|| "widget failed sandbox".into()),
                };
            }
        }
        let layout = DeckLayout::from_json_or_safe(&layout_json);
        let theme = theme_json.as_deref().map(DeckTheme::from_json_or_default).unwrap_or_default();
        match self.decks.save_personal(&slug, layout, theme, widget_js.as_deref()) {
            Ok(id) => {
                self.active_deck = id.clone();
                self.emit(CoreEvent::DeckChanged { deck_id: id.clone() });
                OrbisResponse::Ok { message: format!("activated deck {id}") }
            }
            Err(e) => OrbisResponse::Error { code: "deck_save_error".into(), message: e.to_string() },
        }
    }

    fn sync_loaded_play_state(&mut self) {
        if self.playing
            && let Some(tr) = self.current_track().cloned()
            && self.loaded_track_id.as_deref() != Some(tr.id.as_str())
        {
            self.audio.load(tr.audio_path, 0.0, true);
            self.loaded_track_id = Some(tr.id);
            return;
        }
        self.audio.set_playing(self.playing);
    }

    fn step_queue(&mut self, delta: isize) -> OrbisResponse {
        if self.queue.is_empty() { return OrbisResponse::Snapshot(self.snapshot()); }
        let len = self.queue.len() as isize;
        self.slot = (self.slot as isize + delta).rem_euclid(len) as usize;
        if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, 0.0, self.playing);
            self.loaded_track_id = Some(tr.id);
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    fn handle_play_track(&mut self, track_id: String, policy: PlaybackPolicy) -> OrbisResponse {
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            let insert_at = (self.slot + 1).min(self.queue.len());
            self.queue.insert(insert_at, track_id);
            self.emit_state_and_ledger();
            return OrbisResponse::Snapshot(self.snapshot());
        }
        if let Some(pos) = self.queue.iter().position(|id| id == &track_id) {
            self.slot = pos;
        } else {
            self.queue.push(track_id);
            self.slot = self.queue.len() - 1;
        }
        self.playing = true;
        if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, 0.0, true);
            self.loaded_track_id = Some(tr.id);
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    fn handle_orbit(&mut self, seed: String, limit: usize, policy: PlaybackPolicy) -> OrbisResponse {
        let seed_id = if seed.is_empty() { self.queue.get(self.slot).cloned().unwrap_or_default() } else { seed };
        let rows = self.db.list_tracks_with_embeddings().unwrap_or_default();
        let idx = OrbitIndex::build(rows);
        let cap = if limit == 0 { 15 } else { limit.min(100) };
        let picks: Vec<String> = idx.nearest(&seed_id, cap).into_iter().map(|(id, _)| id).collect();
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            let mut at = (self.slot + 1).min(self.queue.len());
            for id in picks {
                self.queue.insert(at, id);
                at += 1;
            }
        } else if !picks.is_empty() {
            self.queue = picks;
            self.slot = 0;
            self.playing = true;
            if let Some(tr) = self.current_track().cloned() {
                self.audio.load(tr.audio_path, 0.0, true);
                self.loaded_track_id = Some(tr.id);
            }
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }
}
