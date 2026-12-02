use crate::i18n::{localize_dsp_preset, t, tf};
use crate::region_views::Dirty;
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::OrbisApp;
use crate::toast::ToastKind;
use gpui::{Context, PathPromptOptions};
use orbis_control::enforce_safe_headroom;
use orbis_deck::{AppearanceMode, save_settings_atomic};
use orbis_types::{ColorMode, DeckThemeId, DspConfig, LayoutSlots, OrbisCommand, OrbisResponse};
use std::time::{Duration, Instant};

/// How often a running import collects what the core's scan imported.
const SCAN_POLL: Duration = Duration::from_millis(250);

impl OrbisApp {
    pub fn apply_dsp_silent(&mut self, mut cfg: DspConfig) -> bool {
        enforce_safe_headroom(&mut cfg);
        if !cfg.is_identity() && self.is_dop_locked() {
            self.toast_error(t(self.session.locale, "toast.dop_lock_dsp"));
            return false;
        }
        self.session.dsp = cfg.clone();
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::ApplyDsp { config: cfg });
        } else {
            self.audio.apply_dsp_only(cfg);
        }
        self.persist();
        true
    }

    /// One-tap fix for the CLIP badge: drop preamp by 3 dB (floor −24 dB).
    pub fn lower_headroom(&mut self) {
        let mut cfg = self.session.dsp.clone();
        cfg.preamp_db = (cfg.preamp_db - 3.0).max(-24.0);
        if cfg.preamp_db >= self.session.dsp.preamp_db {
            return;
        } // already at the floor
        let db = format!("{:.1}", cfg.preamp_db);
        if self.apply_dsp_silent(cfg) {
            self.toast_success(tf(self.session.locale, "toast.headroom_lowered", &[("db", &db)]));
        }
    }

    pub fn apply_dsp(&mut self, cfg: DspConfig) {
        let label = cfg.preset_name.clone();
        if self.apply_dsp_silent(cfg) {
            let shown = localize_dsp_preset(self.session.locale, &label);
            self.toast_success(format!("DSP: {shown}"));
        }
    }

    /// Single entry point for dark/light (topbar, menu, `/mode`, Settings).
    pub fn set_color_mode(&mut self, mode: ColorMode) {
        self.session.color_mode = mode;
        crate::theme::sync_native_appearance(mode);
        // The config-home theme is resolved from `shell.is_light` (plus `settings.appearance`), so it must be
        // re-resolved here or the palette never flips.
        let light = mode.is_light();
        self.shell.is_light = light;
        if let Some(home) = self.shell.home.clone()
            && !matches!(self.shell.settings.appearance, AppearanceMode::System)
        {
            // An explicit appearance in settings.json overrides `is_light`; keep it in step with the user's pick.
            let mut next = self.shell.settings.clone();
            next.appearance = if light { AppearanceMode::Light } else { AppearanceMode::Dark };
            if let Err(e) = save_settings_atomic(&home, &next) {
                self.toast_error(format!("settings.json: {e:#}"));
            }
        }
        let snap = self.cached_snapshot();
        self.shell.reload(&snap);
        self.persist();
    }

    pub fn toggle_color_mode(&mut self) {
        let next = self.session.color_mode.toggle();
        self.set_color_mode(next);
        let key = if next.is_light() { "modal.mode_light" } else { "modal.mode_dark" };
        self.notify_toast(t(self.session.locale, key));
    }

    pub fn reset_deck_safe(&mut self) {
        self.session.theme = DeckThemeId::ObsidianLavender;
        self.set_color_mode(ColorMode::Dark);
        self.session.slots = LayoutSlots::default();
        self.load_deck_bundle("studio-reference");
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::ResetDeckSafe);
        } else {
            self.audio.dispatch(OrbisCommand::ResetDeckSafe);
        }
        self.persist();
        self.toast_success(t(self.session.locale, "toast.deck_reset"));
    }

    pub fn sync_menubar(&mut self) {
        let playing = self.is_playing();
        // Field by field (not `current_track`), so the dock icon and the menu bar can be updated while it is borrowed.
        let (track, wake) = self.queue.current.as_deref().map_or((None, false), |id| self.pages.cache.lookup(id));
        if wake {
            let _ = self.wake_tx.try_send(());
        }
        self.dock_icon.sync(track.filter(|_| playing && self.session.slots.dock_cover_art).and_then(|t| t.cover_path.as_deref()));
        let track = track.map(|t| (t.title.as_str(), t.artist.as_str()));
        self.menubar.sync(self.session.slots.show_menubar_marquee, playing, track, self.desktop_widgets.count() > 0, Instant::now());
    }

    pub fn toggle_output_picker(&mut self) {
        let next = !self.output_picker.open;
        if next {
            self.close_avatar_menu();
            // Opens at once with the last list; the fresh one replaces it when the core answers.
            self.output_picker.set_open(true, None);
            self.audio.list_targets(|app, list, cx| {
                if app.output_picker.open {
                    app.output_picker.set_open(true, Some(list));
                    app.invalidate(Dirty::Layer(LayerKind::Menus), cx);
                }
            });
        } else {
            self.output_picker.set_open(false, None);
        }
    }

    /// Switches output to the device with this CoreAudio UID; `name` is only shown in toasts.
    pub fn select_output_device(&mut self, uid: &str, name: &str) {
        if self.audio.current_target().uid == uid {
            self.close_output_picker();
            return;
        }
        let loc = self.session.locale;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SwitchOutput { uid: uid.to_string() });
            self.toast_success(tf(loc, "toast.output_switched", &[("device", name)]));
            self.close_output_picker();
            return;
        }
        self.audio.switch_output(uid, move |app, res, cx| match res {
            Ok(snap_opt) => {
                // Sync UI state from the target DAC's restored profile without pushing old DAC DSP back to Core.
                if let Some(snap) = snap_opt {
                    app.exclusive_mode = snap.target.exclusive_hog;
                    app.resync_delay_ms = snap.target.resync_delay_ms;
                    app.session.elapsed = snap.elapsed;
                    app.session.volume = snap.volume;
                    app.session.volume_mode = snap.volume_mode;
                    app.session.muted = snap.muted;
                    app.session.dsp = snap.dsp;
                    app.persist();
                    // The target DAC's own volume and DSP profile.
                    app.invalidate_each([Dirty::Volume, Dirty::Fidelity], cx);
                }
                let dev = app.audio.device_name.clone();
                app.toast_success(tf(loc, "toast.output_switched", &[("device", &dev)]));
            }
            Err(_) => app.toast_error(t(loc, "toast.output_failed")),
        });
        self.close_output_picker();
    }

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
            let _ = this.update(cx, |app, cx| {
                let before = app.session.library_folders.len();
                for p in paths {
                    if !app.session.library_folders.contains(&p) {
                        app.session.library_folders.push(p);
                    }
                }
                if app.session.library_folders.len() == before {
                    return;
                }
                app.library_folders_changed();
                app.import_library_folders(cx);
                cx.notify();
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
        if self.importing {
            return;
        }
        let loc = self.session.locale;
        let folders = self.session.library_folders.clone();
        if folders.is_empty() {
            self.toast_error(t(loc, "toast.music_dir_missing"));
            return;
        }
        self.importing = true;
        let queries = self.queries.clone();
        let prev_scan = self.session.last_library_scan_unix;
        // The core scans on its own thread, saves and queues each batch, and skips the tracks the user removed.
        // Already-imported files untouched since the last scan are skipped; edited ones are re-read.
        let scan = OrbisCommand::ScanFolders {
            paths: folders.iter().map(|p| p.display().to_string()).collect(),
            // One hour of slack: NAS/SMB mtimes come from the server clock, which may run behind this Mac.
            unchanged_since: prev_scan.saturating_sub(3600),
            skip_ids: self.session.removed_tracks.clone(),
        };
        let core = self.audio.handle();
        let toast_id = self.toast_loading(t(loc, "toast.scanning_music"));
        cx.spawn(async move |this, cx| {
            // The library as shown before this scan (the display mirror takes the new tracks after it).
            let had_local = queries.ask(orbis_types::QueryRequest::LibraryFacets).await.is_some_and(|f| f.total > 0);
            let scan_started = std::time::SystemTime::now();
            let mut found = Vec::new();
            let saved_ok = loop {
                match core.send(scan.clone()).await {
                    OrbisResponse::Scanned { tracks, done, saved } => {
                        found.extend(tracks);
                        if done {
                            break saved;
                        }
                    }
                    _ => break false,
                }
                cx.background_executor().timer(SCAN_POLL).await;
            };
            let _ = this.update(cx, |app, cx| {
                app.importing = false;
                // A separator change during the scan reset the time to force a full re-read; keep that reset.
                if saved_ok && app.session.last_library_scan_unix == prev_scan {
                    app.session.last_library_scan_unix = scan_started.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    app.persist();
                }
                let loc = app.session.locale;
                if !saved_ok && found.is_empty() {
                    app.resolve_toast(toast_id, ToastKind::Error, t(loc, "toast.save_tracks_failed"));
                    // The scan button on the Settings page stops spinning.
                    app.invalidate(Dirty::Toast, cx);
                    app.invalidate_each(Dirty::settings(), cx);
                    return;
                }
                if found.is_empty() && !had_local {
                    app.resolve_toast(toast_id, ToastKind::Blank, t(loc, "toast.music_empty"));
                    // The scan button on the Settings page stops spinning.
                    app.invalidate(Dirty::Toast, cx);
                    app.invalidate_each(Dirty::settings(), cx);
                    return;
                }
                let had_current = app.queue.current.is_some();
                // The core saved every new or edited file it read; the display mirror shows them once its pass lands.
                let added = found.len();
                if added > 0 {
                    app.mirror_display();
                    app.classical_graph = app.store.load_classical_graph();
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
