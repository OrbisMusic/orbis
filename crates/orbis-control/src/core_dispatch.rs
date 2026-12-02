use crate::core_bus::OrbisCore;
use crate::core_ops::ingested_by_id;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse};
use std::path::PathBuf;

impl OrbisCore {
    pub fn handle_command(&mut self, cmd: OrbisCommand) -> OrbisResponse {
        match cmd {
            OrbisCommand::Play => {
                self.clear_preview_state();
                self.playing = self.queue.len() > 0;
                self.sync_loaded_play_state();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::Pause => {
                if self.preview_path.is_some() {
                    return self.handle_stop_preview();
                }
                self.playing = false;
                self.audio.set_playing(false);
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::TogglePlay => {
                self.clear_preview_state();
                self.playing = !self.playing && self.queue.len() > 0;
                self.sync_loaded_play_state();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::Next => {
                self.clear_preview_state();
                self.resume_elapsed = None;
                self.step_queue(1)
            }
            OrbisCommand::Prev => {
                self.clear_preview_state();
                self.resume_elapsed = None;
                self.step_queue(-1)
            }
            OrbisCommand::Seek { seconds } => self.handle_seek(seconds),
            OrbisCommand::SetVolume { volume } => self.handle_set_volume(volume, false),
            OrbisCommand::AiSetVolume { volume } => self.handle_set_volume(volume, true),
            OrbisCommand::SetVolumeMode { mode } => {
                if self.muted
                    && self.current_track().is_some_and(|t| t.is_dsd)
                    && matches!(mode, orbis_types::VolumeMode::Fixed | orbis_types::VolumeMode::DeviceHardware)
                {
                    return Self::dop_locked_error("dop_volume_locked", "Fixed/Hardware mode while muted");
                }
                let changed = self.volume_mode != mode;
                self.volume_mode = mode;
                self.sync_dsp();
                if changed {
                    self.save_active_device_profile();
                    self.emit_state_and_ledger();
                }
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
            OrbisCommand::PlayTrack { track_id, policy } => {
                self.clear_preview_state();
                self.resume_elapsed = None;
                self.handle_play_track(track_id, policy)
            }
            OrbisCommand::FlushQueue => self.flush_queue(),
            OrbisCommand::ReplaceQueue { fill, autoplay, start_sec } => self.handle_replace_queue(fill, autoplay, start_sec),
            OrbisCommand::QueueEdit { edit } => self.handle_queue_edit(edit),
            OrbisCommand::QueueJump { slot, autoplay } => self.handle_queue_jump(slot, autoplay),
            OrbisCommand::QueueIdsFrom { start } => {
                let rows: Vec<i64> = (start..self.queue.len()).filter_map(|i| self.queue.row_at(i)).collect();
                OrbisResponse::QueueWindow { start, ids: self.db.ids_for_rows(&rows).unwrap_or_default() }
            }
            OrbisCommand::QueueWindow { start, limit } => OrbisResponse::QueueWindow { start, ids: self.queue_ids(self.queue.window(start, limit)) },
            OrbisCommand::EnqueueTrack { track_id } => {
                let (entries, rejected) = match self.queue_entries(&[track_id]) {
                    Ok(found) => found,
                    Err(e) => return crate::queue_ops::queue_read_failed(&e),
                };
                self.queue.append(entries);
                self.preload_next_slot();
                self.emit_state_and_ledger();
                crate::queue_ops::with_rejected(OrbisResponse::Snapshot(self.snapshot()), rejected)
            }
            OrbisCommand::IngestTracks { tracks, append_to_queue } => {
                let known = ingested_by_id(&self.db, &tracks);
                self.handle_ingest_tracks(tracks, known, append_to_queue, true)
            }
            OrbisCommand::ScanFolders { paths, unchanged_since, skip_ids } => self.handle_scan_folders(paths, unchanged_since, skip_ids),
            OrbisCommand::RemoveTracks { track_ids } => self.handle_remove_tracks(track_ids),
            OrbisCommand::WatchFolders { paths } => {
                let roots: Vec<PathBuf> = paths.into_iter().map(Into::into).collect();
                match orbis_library::MacLibraryWatcher::start(&roots, 800) {
                    Ok(w) => {
                        self.watcher = Some(w);
                        OrbisResponse::Ok { message: format!("watching {} folders", roots.len()) }
                    }
                    Err(e) => OrbisResponse::Error { code: "watch_failed".into(), message: e.to_string() },
                }
            }
            OrbisCommand::PreviewFile { path } => self.handle_preview_file(path),
            OrbisCommand::StopPreview => self.handle_stop_preview(),
            OrbisCommand::StartOrbitRadio { seed_track_id, limit, policy } => self.handle_orbit(seed_track_id, limit, policy),
            OrbisCommand::ApplyDsp { mut config } => {
                enforce_safe_headroom(&mut config);
                if !config.is_identity() && self.is_dop_locked() {
                    return Self::dop_locked_error("dop_dsp_locked", "DSP processing");
                }
                if self.dsp == config {
                    return OrbisResponse::Snapshot(self.snapshot());
                }
                let rate_changed = self.dsp.upsample_mode != config.upsample_mode || self.dsp.dsd_modulator != config.dsd_modulator;
                self.dsp = config;
                self.sync_dsp();
                if rate_changed {
                    self.reload_active_audio();
                }
                self.save_active_device_profile();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::LoadIr { path } => self.handle_load_ir(path),
            cmd @ (OrbisCommand::ListAuPlugins | OrbisCommand::SetAuChain { .. } | OrbisCommand::CaptureAuChain { .. } | OrbisCommand::OpenAuEditor { .. }) => {
                self.handle_au_command(cmd)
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
                self.sync_dsp();
                self.save_active_device_profile();
                self.emit_state_and_ledger();
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::SwitchEdition { cluster_key, edition_label } => match self.db.set_preferred_edition(&cluster_key, &edition_label) {
                Ok(()) => {
                    self.emit_state_and_ledger();
                    OrbisResponse::Ok { message: format!("switched {cluster_key} to {edition_label}") }
                }
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            OrbisCommand::ListEditions { cluster_key } => match self.db.list_album_editions() {
                Ok(mut eds) => {
                    if let Some(ref ck) = cluster_key {
                        eds.retain(|e| &e.cluster_key == ck);
                    }
                    OrbisResponse::Editions(eds)
                }
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            OrbisCommand::GetAlbumGraph { track_ids } => match self.db.album_graph(&track_ids) {
                Ok(details) => OrbisResponse::AlbumGraph(details),
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            OrbisCommand::SaveTrackCredits { credits } => self.handle_save_track_credits(credits),
            OrbisCommand::SetCuration { track_id, state } => match self.db.set_curation(&track_id, state) {
                Ok(()) => {
                    self.orbit_cache = None;
                    OrbisResponse::Ok { message: format!("{track_id} marked {}", state.as_str()) }
                }
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            OrbisCommand::QueryLens { criteria } => match self.lens_with_index(&criteria) {
                Ok(res) => OrbisResponse::Lens(res),
                Err(e) => OrbisResponse::Error { code: "lens_error".into(), message: e.to_string() },
            },
            OrbisCommand::SaveLensBookmark { name, criteria } => self.handle_save_lens_bookmark(name, criteria),
            OrbisCommand::DeleteLensBookmark { id } => self.handle_delete_lens_bookmark(id),
            OrbisCommand::ListLensBookmarks => self.handle_list_lens_bookmarks(),
            OrbisCommand::SetTrackTag { track_id, tag, attached } => self.handle_set_track_tag(track_id, tag, attached),
            OrbisCommand::ListTrackTags { track_id } => self.handle_list_track_tags(track_id),
            OrbisCommand::ListUserTags => self.handle_list_user_tags(),
            OrbisCommand::GetTracks { track_ids } => OrbisResponse::Tracks(self.db.tracks(&track_ids).unwrap_or_default()),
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
            OrbisCommand::StageTagEdits { patches, dry_run } => self.handle_stage_tag_edits(&patches, dry_run),
            OrbisCommand::SelectTarget { uid, exclusive, resync_delay_ms } => {
                let mut was_playing = self.playing;
                if uid != self.audio.current_target().uid {
                    was_playing = self.prepare_device_switch(&uid);
                    if let Err(message) = self.audio.switch_output(&uid) {
                        // Still on the old device: never retarget the HAL or save its volume under the new UID.
                        self.resume_after_switch(was_playing);
                        return OrbisResponse::Error { code: "output_switch_failed".into(), message };
                    }
                }
                self.output_pinned = true;
                let info = self.audio.select_target(&uid, exclusive, resync_delay_ms);
                self.save_active_device_profile();
                self.resume_after_switch(was_playing);
                self.reload_active_audio();
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Targets(vec![info])
            }
            OrbisCommand::SwitchOutput { uid } => {
                let was_playing = self.prepare_device_switch(&uid);
                let switched = self.audio.switch_output(&uid);
                self.resume_after_switch(was_playing);
                match switched {
                    Ok(mut info) => {
                        self.output_pinned = true;
                        if self.restore_device_profile() {
                            info = self.audio.current_target();
                            self.emit(CoreEvent::Toast { message: format!("Restored audio profile for {}", info.name) });
                        }
                        self.reload_active_audio();
                        self.sync_dsp();
                        self.emit_state_and_ledger();
                        OrbisResponse::Targets(vec![info])
                    }
                    Err(message) => OrbisResponse::Error { code: "output_switch_failed".into(), message },
                }
            }
            OrbisCommand::ListTargets => OrbisResponse::Targets(self.audio.list_targets()),
            OrbisCommand::GetSnapshot => OrbisResponse::Snapshot(self.snapshot()),
            OrbisCommand::GetLedger => match self.current_track() {
                Some(t) => OrbisResponse::Ledger(self.audio.build_ledger(&t, &self.dsp, self.volume_mode, self.volume)),
                None => OrbisResponse::Error { code: "no_track".into(), message: "no active track".into() },
            },
            OrbisCommand::GetMeter => OrbisResponse::Meter(self.audio.meter_snapshot()),
            // Only a handle without the writer gets here (`CoreHandle` sends `Store` to it directly): queued, never awaited.
            OrbisCommand::Store(write) => {
                self.db.store_then(write, |done| {
                    if let Err(e) = done {
                        eprintln!("orbis: store write failed: {e}");
                    }
                });
                OrbisResponse::Ok { message: "queued".into() }
            }
        }
    }

    /// Lens text query goes through the tantivy index; falls back to the SQL `LIKE` scan if the index fails.
    fn lens_with_index(&self, criteria: &orbis_types::LensCriteria) -> crate::Result<orbis_types::LensResult> {
        if let Some(q) = criteria.query.as_deref().filter(|q| !q.trim().is_empty()) {
            let _ = self.search.sync_from_db(&self.db);
            match self.search.track_ids_matching(q) {
                Ok(Some(ids)) => return Ok(self.db.query_lens_in(criteria, &ids)?),
                Ok(None) => {}
                Err(e) => eprintln!("orbis: lens search index failed, using SQL scan: {e}"),
            }
        }
        Ok(self.db.query_lens(criteria)?)
    }

    fn handle_load_ir(&mut self, path: Option<String>) -> OrbisResponse {
        match path {
            Some(p) if !p.trim().is_empty() => {
                if self.is_dop_locked() {
                    return Self::dop_locked_error("dop_dsp_locked", "convolution IR");
                }
                let candidate = PathBuf::from(p.trim());
                let valid_ext =
                    candidate.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "wav" | "flac" | "aif" | "aiff"));
                let valid_file = std::fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_file() && m.len() <= 32 * 1024 * 1024);
                if !valid_ext || !valid_file {
                    return OrbisResponse::Error {
                        code: "invalid_ir_path".into(),
                        message: "IR path must be an existing regular WAV/FLAC/AIFF file <= 32 MiB".into(),
                    };
                }
                self.audio.load_ir(candidate);
                OrbisResponse::Ok { message: "loaded impulse response".into() }
            }
            _ => {
                self.audio.clear_ir();
                OrbisResponse::Ok { message: "cleared impulse response".into() }
            }
        }
    }
}
