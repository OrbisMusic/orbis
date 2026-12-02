mod backup;
mod library_scan;

pub use backup::BackupUiState;

use crate::i18n::{localize_dsp_preset, t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use orbis_control::enforce_safe_headroom;
use orbis_deck::{AppearanceMode, save_settings_atomic};
use orbis_types::{ColorMode, DeckThemeId, DspConfig, LayoutSlots, OrbisCommand};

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
        // Field by field (not `current_track`), so the dock icon can be updated while it is borrowed.
        let (track, wake) = self.queue.current.as_deref().map_or((None, false), |id| self.pages.cache.lookup(id));
        if wake {
            let _ = self.wake_tx.try_send(());
        }
        self.dock_icon.sync(track.filter(|_| playing && self.session.slots.dock_cover_art).and_then(|t| t.cover_path.as_deref()));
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
}
