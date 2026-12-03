use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use crate::toast::ToastKind;
use gpui::{Context, PathPromptOptions};
use orbis_types::{OrbisCommand, OrbisResponse};
use std::time::Duration;

/// How often a running import collects what the core's scan imported.
const SCAN_POLL: Duration = Duration::from_millis(250);

impl OrbisApp {
    /// Opens a folder picker, adds the chosen folders to the library, then rescans.
    pub fn add_library_folders(&mut self, cx: &mut Context<'_, Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some(t(self.session.locale, "settings.add_folder").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            if paths.is_empty() {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                let mut changed = false;
                for p in &paths {
                    if !app.session.library_folders.contains(p) {
                        app.session.library_folders.push(p.clone());
                        changed = true;
                    }
                }
                if changed {
                    app.library_folders_changed();
                }
                app.scan_folders(paths, true, cx);
                app.invalidate(crate::region_views::Dirty::Library, cx);
                app.invalidate_each(crate::region_views::Dirty::settings(), cx);
            });
        })
        .detach();
    }

    /// Stops watching a folder. Tracks already imported from it stay in the library.
    pub fn remove_library_folder(&mut self, idx: usize) {
        if idx < self.session.library_folders.len() {
            self.session.library_folders.remove(idx);
            self.library_folders_changed();
        }
    }

    fn library_folders_changed(&mut self) {
        self.persist();
        self.sync_library_watcher();
    }

    /// Points the core's file watcher at the session's folder list.
    pub fn sync_library_watcher(&mut self) {
        if self.remote_bridge.is_remote_client() {
            return;
        }
        let paths = self.session.library_folders.iter().map(|p| p.display().to_string()).collect();
        self.audio.dispatch(OrbisCommand::WatchFolders { paths });
    }

    pub fn import_library_folders(&mut self, cx: &mut Context<'_, Self>) {
        let folders = self.session.library_folders.clone();
        self.scan_folders(folders, false, cx);
    }

    fn scan_folders(&mut self, folders: Vec<std::path::PathBuf>, reimport: bool, cx: &mut Context<'_, Self>) {
        let loc = self.session.locale;
        if self.importing {
            self.toast_error(t(loc, "toast.scanning_music"));
            return;
        }
        if folders.is_empty() {
            self.toast_error(t(loc, "toast.music_dir_missing"));
            return;
        }
        self.importing = true;
        let queries = self.queries.clone();
        let prev_scan = self.session.last_library_scan_unix;
        // Normal scans skip untouched known files and removed tracks; explicit Add Folder reimports the chosen folders.
        let scan = OrbisCommand::ScanFolders {
            paths: folders.iter().map(|p| p.display().to_string()).collect(),
            // One hour of slack: NAS/SMB mtimes come from the server clock, which may run behind this Mac.
            unchanged_since: if reimport { 0 } else { prev_scan.saturating_sub(3600) },
            skip_ids: if reimport { Vec::new() } else { self.session.removed_tracks.clone() },
        };
        let core = self.audio.handle();
        let mut enrich = self.session.auto_enrich_on_scan.then(|| crate::metadata_actions::AutoEnrichSession::start(self, cx));
        let toast_id = self.toast_loading(t(loc, "toast.scanning_music"));
        cx.spawn(async move |this, cx| {
            // The library as shown before this scan (the display mirror takes the new tracks after it).
            let had_local = queries.ask(orbis_types::QueryRequest::LibraryFacets).await.is_some_and(|f| f.total > 0);
            let scan_started = std::time::SystemTime::now();
            let mut added = 0_usize;
            let mut restored_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
            let saved_ok = loop {
                match core.send(scan.clone()).await {
                    OrbisResponse::Scanned { tracks, done, saved } => {
                        added += tracks.len();
                        if enrich.is_some() && (!tracks.is_empty() || done) {
                            let _ = this.update(cx, |app, _cx| {
                                if let Some(session) = enrich.as_mut()
                                    && !tracks.is_empty()
                                {
                                    session.push_batch(app, &tracks);
                                }
                                if done && let Some(session) = enrich.take() {
                                    session.finish(app);
                                }
                            });
                        }
                        if reimport && !tracks.is_empty() {
                            restored_ids.extend(tracks.into_iter().map(|t| t.id));
                        }
                        if done {
                            break saved;
                        }
                    }
                    _ => {
                        if let Some(session) = enrich.take() {
                            let _ = this.update(cx, |app, _cx| session.finish(app));
                        }
                        break false;
                    }
                }
                cx.background_executor().timer(SCAN_POLL).await;
            };
            let _ = this.update(cx, |app, cx| {
                app.importing = false;
                // A separator change during the scan reset the time to force a full re-read; keep that reset.
                if !reimport && saved_ok && app.session.last_library_scan_unix == prev_scan {
                    app.session.last_library_scan_unix = scan_started.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    app.persist();
                }
                if reimport && !restored_ids.is_empty() && !app.session.removed_tracks.is_empty() {
                    let before = app.session.removed_tracks.len();
                    app.session.removed_tracks.retain(|id| !restored_ids.contains(id));
                    if app.session.removed_tracks.len() != before {
                        app.persist();
                    }
                }
                let loc = app.session.locale;
                if !saved_ok && added == 0 {
                    app.resolve_toast(toast_id, ToastKind::Error, t(loc, "toast.save_tracks_failed"));
                    // The scan button on the Settings page stops spinning.
                    app.invalidate(Dirty::Toast, cx);
                    app.invalidate_each(Dirty::settings(), cx);
                    return;
                }
                if added == 0 && !had_local {
                    app.resolve_toast(toast_id, ToastKind::Blank, t(loc, "toast.music_empty"));
                    // The scan button on the Settings page stops spinning.
                    app.invalidate(Dirty::Toast, cx);
                    app.invalidate_each(Dirty::settings(), cx);
                    return;
                }
                let had_current = app.queue.current.is_some();
                if added > 0 {
                    let queries = app.queries.clone();
                    app.audio.when(async move { queries.ask(orbis_types::QueryRequest::ClassicalGraph).await }, |app, g, cx| {
                        if let Some(g) = g {
                            app.classical_graph = g;
                            app.invalidate(Dirty::Library, cx);
                        }
                    });
                    app.engine_ui.ipc_cache.borrow_mut().clear();
                }
                // The core appended the new tracks as it found them; start at the first when nothing was current.
                app.queue_cmd(OrbisCommand::GetSnapshot, move |app| {
                    if !had_current && !app.queue.is_empty() {
                        app.queue_cmd(OrbisCommand::QueueJump { slot: 0, autoplay: false }, |app| app.load_current(false, 0.0));
                    } else {
                        app.persist();
                    }
                });
                // Batches saved before a failed one stay imported (and shown); the failure is still reported.
                if saved_ok {
                    let n = added.to_string();
                    app.resolve_toast(toast_id, ToastKind::Success, tf(loc, "toast.music_imported", &[("n", &n)]));
                } else {
                    app.resolve_toast(toast_id, ToastKind::Error, t(loc, "toast.save_tracks_failed"));
                }
                app.invalidate_each([Dirty::Library, Dirty::Local(ViewKey::PlayerMeta), Dirty::Toast], cx);
                app.invalidate_each(Dirty::settings(), cx);
            });
        })
        .detach();
    }
}
