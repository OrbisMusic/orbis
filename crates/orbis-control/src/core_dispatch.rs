mod audio_device;

use crate::core_bus::OrbisCore;
use crate::core_ops::ingested_by_id;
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
            OrbisCommand::SetVolumeMode { mode } => self.handle_set_volume_mode(mode),
            OrbisCommand::SetMute { muted } => self.handle_set_mute(muted),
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
                // Chunks keep each read bounded at 1M rows; a failed read is an error, never an empty list a playlist would save.
                let rows: Vec<i64> = (start..self.queue.len()).filter_map(|i| self.queue.row_at(i)).collect();
                let mut ids = Vec::with_capacity(rows.len());
                for chunk in rows.chunks(10_000) {
                    match self.db.ids_for_rows(chunk) {
                        Ok(part) => ids.extend(part),
                        Err(e) => return crate::queue_ops::queue_read_failed(&e),
                    }
                }
                OrbisResponse::QueueWindow { start, ids }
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
            OrbisCommand::ApplyDsp { config } => self.handle_apply_dsp(config),
            OrbisCommand::LoadIr { path } => self.handle_load_ir(path),
            cmd @ (OrbisCommand::ListAuPlugins | OrbisCommand::SetAuChain { .. } | OrbisCommand::CaptureAuChain { .. } | OrbisCommand::OpenAuEditor { .. }) => {
                self.handle_au_command(cmd)
            }
            OrbisCommand::ApplyGearProfile { profile_id } => self.handle_apply_gear_profile(profile_id),
            OrbisCommand::SwitchEdition { cluster_key, edition_label } => match self.db.set_preferred_edition(&cluster_key, &edition_label) {
                Ok(()) => {
                    self.emit_state_and_ledger();
                    OrbisResponse::Ok { message: format!("switched {cluster_key} to {edition_label}") }
                }
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            OrbisCommand::ListEditions { cluster_key } => match self.db.list_album_editions(cluster_key.as_deref()) {
                Ok(eds) => OrbisResponse::Editions(eds),
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            OrbisCommand::GetAlbumGraph { track_ids } => match self.db.album_graph(&track_ids) {
                Ok(details) => OrbisResponse::AlbumGraph(details),
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            OrbisCommand::SaveTrackCredits { credits } => self.handle_save_track_credits(credits),
            OrbisCommand::SetCuration { track_id, state } => match self.db.set_curation(&track_id, state) {
                Ok(()) => OrbisResponse::Ok { message: format!("{track_id} marked {}", state.as_str()) },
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
            OrbisCommand::PreviewTagPlan { target, plan } => self.handle_preview_tag_plan(&target, &plan),
            OrbisCommand::StartTagJob { target, plan, label } => self.handle_start_tag_job(target, plan, label),
            OrbisCommand::CancelTagJob { job_id } => self.handle_cancel_tag_job(job_id),
            OrbisCommand::UndoTagTransaction { tx_id } => self.handle_undo_tag_transaction(tx_id),
            OrbisCommand::SelectTarget { uid, exclusive, resync_delay_ms } => self.handle_select_target(uid, exclusive, resync_delay_ms),
            OrbisCommand::SwitchOutput { uid } => self.handle_switch_output(uid),
            OrbisCommand::ListTargets => OrbisResponse::Targets(self.audio.list_targets()),
            OrbisCommand::GetSnapshot => OrbisResponse::Snapshot(self.snapshot()),
            OrbisCommand::GetLedger => match self.current_track() {
                Some(t) => OrbisResponse::Ledger(self.audio.build_ledger(&t, &self.dsp, self.volume_mode, self.volume)),
                None => OrbisResponse::Error { code: "no_track".into(), message: "no active track".into() },
            },
            OrbisCommand::GetMeter => OrbisResponse::Meter(self.audio.meter_snapshot()),
            OrbisCommand::SetExtraSeparators { separators } => {
                orbis_db::separators::set_extra_separators(&separators);
                OrbisResponse::Ok { message: "separators set".into() }
            }
            OrbisCommand::ReindexSearch => match self.search.reset_for_restore().and_then(|()| self.search.sync_from_db(&self.db)) {
                Ok(_) => {
                    self.search.catch_up(&self.db);
                    // Posted after a catalog restore: the restored database holds the queue now, and the saver must not write the old one over it.
                    self.close_queue_saver();
                    (self.queue, self.slot, self.queue_saver) = crate::queue_ops::restore_queue(&self.db, &[]);
                    self.emit_state_and_ledger();
                    OrbisResponse::Ok { message: "search reindexed".into() }
                }
                Err(e) => OrbisResponse::Error { code: "search_error".into(), message: e.to_string() },
            },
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
}
