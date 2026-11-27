use crate::core_bus::OrbisCore;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_library::apply_tag_patches;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse, PlaybackPolicy, VolumeMode};
use std::path::PathBuf;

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
                if muted && self.is_dop_locked() {
                    return Self::dop_locked_error("dop_volume_locked", "software mute");
                }
                self.muted = muted;
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::PlayTrack { track_id, policy } => self.handle_play_track(track_id, policy),
            OrbisCommand::SetQueue { queue_ids, slot, autoplay, start_sec } => {
                self.queue = queue_ids;
                self.slot = slot.min(self.queue.len().saturating_sub(1));
                self.playing = autoplay && !self.queue.is_empty();
                if let Some(tr) = self.current_track().cloned() {
                    self.audio.load(tr.audio_path, start_sec, self.playing);
                    self.loaded_track_id = Some(tr.id);
                    self.preload_next_slot();
                } else {
                    self.audio.set_playing(false);
                    self.loaded_track_id = None;
                }
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::EnqueueTrack { track_id } => {
                self.queue.push(track_id);
                self.preload_next_slot();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::IngestTracks { tracks } => self.handle_ingest_tracks(tracks),
            OrbisCommand::StartOrbitRadio { seed_track_id, limit, policy } => self.handle_orbit(seed_track_id, limit, policy),
            OrbisCommand::ApplyDsp { mut config } => {
                enforce_safe_headroom(&mut config);
                if !config.is_identity() && self.is_dop_locked() {
                    return Self::dop_locked_error("dop_dsp_locked", "DSP processing");
                }
                self.dsp = config;
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::LoadIr { path } => {
                match path {
                    Some(p) if !p.trim().is_empty() => {
                        if self.is_dop_locked() {
                            return Self::dop_locked_error("dop_dsp_locked", "convolution IR");
                        }
                        self.audio.load_ir(PathBuf::from(p.trim()));
                        OrbisResponse::Ok { message: "loaded impulse response".into() }
                    }
                    _ => {
                        self.audio.clear_ir();
                        OrbisResponse::Ok { message: "cleared impulse response".into() }
                    }
                }
            }
            OrbisCommand::ApplyGearProfile { profile_id } => {
                let Some(mut gp) = self.gear.get(&profile_id).cloned() else {
                    return OrbisResponse::Error { code: "not_found".into(), message: format!("unknown gear profile: {profile_id}") };
                };
                enforce_safe_headroom(&mut gp.dsp);
                if !gp.dsp.is_identity() && self.is_dop_locked() {
                    return Self::dop_locked_error("dop_dsp_locked", "gear profile DSP");
                }
                self.dsp = gp.dsp;
                if let Some(ref dev) = gp.output_device {
                    let _ = self.audio.switch_output(dev);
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
            OrbisCommand::ListEditions { cluster_key } => match self.db.list_album_editions() {
                Ok(mut eds) => {
                    if let Some(ref ck) = cluster_key {
                        eds.retain(|e| &e.cluster_key == ck);
                    }
                    OrbisResponse::Editions(eds)
                }
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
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
            OrbisCommand::ListDecks => OrbisResponse::Decks(self.decks.list_ids()),
            OrbisCommand::ResetDeckSafe => {
                self.active_deck = "studio-reference".into();
                self.emit(CoreEvent::DeckChanged { deck_id: self.active_deck.clone() });
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::ApplyGeneratedDeck { slug, layout_json, theme_json, widget_js } => {
                self.handle_generated_deck(slug, layout_json, theme_json, widget_js)
            }
            OrbisCommand::StageTagEdits { patches, dry_run } => match apply_tag_patches(&self.tracks, &patches, dry_run) {
                Ok(diffs) => {
                    if !dry_run && !diffs.is_empty() {
                        self.apply_tag_patches_in_memory(&patches);
                        self.emit_state_and_ledger();
                    }
                    OrbisResponse::TagPreview { applied: !dry_run, diffs }
                }
                Err(e) => OrbisResponse::Error { code: "tag_error".into(), message: e.to_string() },
            },
            OrbisCommand::SelectTarget { name, exclusive, resync_delay_ms } => {
                if !name.eq_ignore_ascii_case(&self.audio.device_name) {
                    let _ = self.audio.switch_output(&name);
                }
                let info = self.audio.select_target(&name, exclusive, resync_delay_ms);
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Targets(vec![info])
            }
            OrbisCommand::SwitchOutput { name } => match self.audio.switch_output(&name) {
                Ok(info) => {
                    self.sync_dsp();
                    self.emit_state_and_ledger();
                    OrbisResponse::Targets(vec![info])
                }
                Err(message) => OrbisResponse::Error { code: "output_switch_failed".into(), message },
            },
            OrbisCommand::ListTargets => OrbisResponse::Targets(self.audio.list_targets()),
            OrbisCommand::GetSnapshot => OrbisResponse::Snapshot(self.snapshot()),
            OrbisCommand::GetLedger => match self.current_track() {
                Some(t) => OrbisResponse::Ledger(self.audio.build_ledger(t, &self.dsp, self.volume_mode, self.volume)),
                None => OrbisResponse::Error { code: "no_track".into(), message: "no active track".into() },
            },
            OrbisCommand::GetMeter => OrbisResponse::Meter(self.audio.meter_snapshot()),
        }
    }

    fn is_dop_locked(&self) -> bool {
        self.current_track().is_some_and(|t| t.is_dsd)
            && matches!(self.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware)
    }

    fn dop_locked_error(code: &str, action: &str) -> OrbisResponse {
        OrbisResponse::Error {
            code: code.into(),
            message: format!("DoP v1.1 interlock: {action} is blocked on BitPerfectDoP; switch to Dsp64Bit"),
        }
    }

    fn handle_set_volume(&mut self, volume: u8) -> OrbisResponse {
        if self.is_dop_locked() {
            return Self::dop_locked_error("dop_volume_locked", "software volume");
        }
        self.volume = volume.min(100);
        self.muted = false;
        self.sync_dsp();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    fn sync_loaded_play_state(&mut self) {
        if self.playing
            && let Some(tr) = self.current_track().cloned()
            && self.loaded_track_id.as_deref() != Some(tr.id.as_str())
        {
            self.audio.load(tr.audio_path, 0.0, true);
            self.loaded_track_id = Some(tr.id);
            self.preload_next_slot();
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
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    fn handle_play_track(&mut self, track_id: String, policy: PlaybackPolicy) -> OrbisResponse {
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            let insert_at = (self.slot + 1).min(self.queue.len());
            self.queue.insert(insert_at, track_id);
            self.preload_next_slot();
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
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }
}
