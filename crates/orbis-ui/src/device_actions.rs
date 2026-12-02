use crate::i18n::{localize_dsp_preset, t, tf};
use crate::state::OrbisApp;
use crate::toast::ToastKind;
use gpui::{Context, PathPromptOptions};
use orbis_control::enforce_safe_headroom;
use orbis_db::scanner::{MAX_SCAN_FILES, scan_music_folder};
use orbis_deck::{AppearanceMode, save_settings_atomic};
use orbis_types::{ColorMode, DeckThemeId, DspConfig, LayoutSlots, OrbisCommand};
use std::collections::HashSet;
use std::time::Instant;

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
            let _ = self.audio.send(OrbisCommand::ResetDeckSafe);
        }
        self.persist();
        self.toast_success(t(self.session.locale, "toast.deck_reset"));
    }

    pub fn sync_menubar(&mut self) {
        let playing = self.is_playing();
        let track = self.queue.current.as_deref().and_then(|id| self.track_index.get(id)).and_then(|&i| self.tracks.get(i));
        self.dock_icon.sync(track.filter(|_| playing && self.session.slots.dock_cover_art).and_then(|t| t.cover_path.as_deref()));
        let track = track.map(|t| (t.title.as_str(), t.artist.as_str()));
        self.menubar.sync(self.session.slots.show_menubar_marquee, playing, track, self.desktop_widgets.count() > 0, Instant::now());
    }

    pub fn toggle_output_picker(&mut self) {
        let next = !self.output_picker.open;
        if next {
            self.close_avatar_menu();
            let list = self.audio.list_targets();
            self.output_picker.set_open(true, Some(list));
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
        match self.audio.switch_output(uid) {
            Ok(snap_opt) => {
                // Sync UI state from the target DAC's restored profile without pushing old DAC DSP back to Core.
                if let Some(snap) = snap_opt {
                    self.exclusive_mode = snap.target.exclusive_hog;
                    self.resync_delay_ms = snap.target.resync_delay_ms;
                    self.session.elapsed = snap.elapsed;
                    self.session.volume = snap.volume;
                    self.session.volume_mode = snap.volume_mode;
                    self.session.muted = snap.muted;
                    self.session.dsp = snap.dsp;
                    self.persist();
                }
                let dev = self.audio.device_name.clone();
                self.toast_success(tf(loc, "toast.output_switched", &[("device", &dev)]));
            }
            Err(_) => self.toast_error(t(loc, "toast.output_failed")),
        }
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
        let _ = self.audio.send(OrbisCommand::WatchFolders { paths });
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
        // Already-imported files untouched since the last scan are skipped; edited ones are re-read.
        let seen: HashSet<String> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let removed: HashSet<String> = self.session.removed_tracks.iter().cloned().collect();
        let had_local = seen.iter().any(|id| id.starts_with("local-"));
        // One hour of slack: NAS/SMB mtimes come from the server clock, which may run behind this Mac.
        let prev_scan = self.session.last_library_scan_unix;
        let unchanged_since = std::time::UNIX_EPOCH + std::time::Duration::from_secs(prev_scan.saturating_sub(3600));
        let toast_id = self.toast_loading(t(loc, "toast.scanning_music"));
        let writes = self.writes.clone();
        cx.spawn(async move |this, cx| {
            let (found, saved_ok, scan_started) = cx
                .background_executor()
                .spawn(async move {
                    let scan_started = std::time::SystemTime::now();
                    let mut list = Vec::new();
                    // `seen` tells the scanner which files exist already; `picked` only dedupes overlapping folders,
                    // so re-read (retagged) known tracks still reach the core.
                    // Pre-filled with tracks the user removed from the library so they stay out.
                    let mut picked = removed;
                    for dir in &folders {
                        let left = MAX_SCAN_FILES.saturating_sub(list.len());
                        if left == 0 {
                            break;
                        }
                        let found = scan_music_folder(dir, left, &seen, unchanged_since);
                        // Nested or overlapping folders would otherwise import the same file twice.
                        list.extend(found.into_iter().filter(|t| picked.insert(t.id.clone())));
                    }
                    if list.len() >= MAX_SCAN_FILES {
                        eprintln!("orbis: music scan stopped at {MAX_SCAN_FILES} files; library truncated");
                    }
                    let ok = if list.is_empty() { true } else { writes.write(orbis_types::StoreWrite::UserTracks(list.clone())).is_ok() };
                    (list, ok, scan_started)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.importing = false;
                // A separator change during the scan reset the time to force a full re-read; keep that reset.
                if saved_ok && app.session.last_library_scan_unix == prev_scan {
                    app.session.last_library_scan_unix = scan_started.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    app.persist();
                }
                let loc = app.session.locale;
                if found.is_empty() && !had_local {
                    app.resolve_toast(toast_id, ToastKind::Blank, t(loc, "toast.music_empty"));
                    cx.notify();
                    return;
                }
                if !saved_ok {
                    app.resolve_toast(toast_id, ToastKind::Error, t(loc, "toast.save_tracks_failed"));
                    cx.notify();
                    return;
                }
                if !found.is_empty() {
                    let _ = app.audio.send(OrbisCommand::IngestTracks { tracks: found.clone(), append_to_queue: true });
                }
                let had_current = app.current_track().is_some();
                let mut added = 0_usize;
                for tr in found {
                    if !app.track_index.contains_key(&tr.id) {
                        app.track_index.insert(tr.id.clone(), app.tracks.len());
                        std::sync::Arc::make_mut(&mut app.tracks).push(tr);
                        added += 1;
                    }
                }
                if added > 0 {
                    app.tracks_rev = app.tracks_rev.wrapping_add(1);
                    app.classical_graph = app.store.load_classical_graph();
                    app.engine_ui.ipc_cache.borrow_mut().clear();
                }
                // The core appended the new tracks (IngestTracks); start at the first when nothing was current.
                app.queue_cmd(OrbisCommand::GetSnapshot);
                if !had_current && !app.queue.is_empty() {
                    app.queue_cmd(OrbisCommand::QueueJump { slot: 0, autoplay: false });
                    app.load_current(false, 0.0);
                } else {
                    app.persist();
                }
                let n = added.to_string();
                app.resolve_toast(toast_id, ToastKind::Success, tf(loc, "toast.music_imported", &[("n", &n)]));
                cx.notify();
            });
        })
        .detach();
    }
}
