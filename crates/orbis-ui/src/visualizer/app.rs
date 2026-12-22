use super::*;
use crate::region_views::Dirty;

impl OrbisApp {
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    fn viz_stage(&self) -> Option<&mac::Stage> {
        self.visualizer.stage.as_deref()
    }

    /// The preset on screen, as `Group/name.milk`.
    pub fn viz_current(&self) -> Option<String> {
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        {
            self.viz_stage().and_then(|s| s.current())
        }
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        {
            None
        }
    }

    /// Next/previous preset; stepping away from a locked preset unlocks it.
    pub(crate) fn viz_step(&mut self, forward: bool) {
        if self.session.visualizer_locked.take().is_some() {
            self.persist();
        }
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        if let Some(s) = self.viz_stage() {
            s.set_prefs(self.session.visualizer_favorites_only, &self.session.visualizer_favorites, None);
            if forward { s.next() } else { s.prev() }
        }
        self.visualizer.announce = true;
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        let _ = forward;
    }

    /// Feedback for a key pressed while the visualizer is open: the native pill on top of it, plus the
    /// regular toast (it lands in the notification history and shows once the visualizer closes).
    fn viz_flash(&mut self, text: String, success: bool) {
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        if let Some(s) = self.viz_stage() {
            s.flash(&text);
        }
        if success { self.toast_success(text) } else { self.notify_toast(text) }
    }

    pub(crate) fn viz_toggle_fullscreen(&mut self) {
        self.visualizer.fullscreen = !self.visualizer.fullscreen;
    }

    /// Full screen: touching the bottom edge reveals the player bar; leaving its area hides it again.
    pub(crate) fn viz_pointer(&mut self, y: f32, viewport_h: f32) -> bool {
        if !self.visualizer.fullscreen {
            return false;
        }
        let bar_h = self.layout.player_h * self.engine_ui.theme_metrics.zoom;
        let want = if self.visualizer.bar_want { y >= viewport_h - bar_h - 12.0 } else { y >= viewport_h - 15.0 };
        want != std::mem::replace(&mut self.visualizer.bar_want, want)
    }

    /// Eases the player-bar reveal; `true` while it moves (frames keep coming at display rate).
    pub(crate) fn step_viz_bar(&mut self, now: std::time::Instant) -> bool {
        let v = &mut self.visualizer;
        let target = if v.fullscreen && v.bar_want { 1.0 } else { 0.0 };
        if (v.bar_t - target).abs() < 0.001 {
            v.bar_t = target;
            v.bar_at = None;
            return false;
        }
        let dt = v.bar_at.map_or(1.0 / 120.0, |t| now.duration_since(t).as_secs_f32()).min(1.0 / 30.0);
        v.bar_at = Some(now);
        v.bar_t += (target - v.bar_t) * (1.0 - (-14.0 * dt).exp());
        true
    }

    pub(crate) fn viz_toggle_lock(&mut self) {
        self.session.visualizer_locked = match self.session.visualizer_locked.take() {
            Some(_) => None,
            None => self.viz_current(),
        };
        self.persist();
        let loc = self.session.locale;
        let msg = match &self.session.visualizer_locked {
            Some(rel) => format!("\u{1F512} {} · {}", crate::i18n::t(loc, "viz.locked_toast"), preset_label(rel)),
            None => crate::i18n::t(loc, "viz.unlocked_toast").to_string(),
        };
        self.viz_flash(msg, false);
    }

    /// `H`: stars or unstars the preset on screen, with a toast either way.
    pub(crate) fn viz_favorite_current(&mut self) {
        let loc = self.session.locale;
        let Some(rel) = self.viz_current() else {
            self.viz_flash(crate::i18n::t(loc, "viz.fav_none").to_string(), false);
            return;
        };
        let added = !self.session.visualizer_favorites.contains(&rel);
        self.viz_toggle_favorite(&rel);
        let key = if added { "viz.fav_added" } else { "viz.fav_removed" };
        self.viz_flash(format!("{} {} · {}", if added { "\u{2665}" } else { "\u{2661}" }, crate::i18n::t(loc, key), preset_label(&rel)), added);
    }

    /// Opens the visualizer on `rel` and keeps it there.
    pub(crate) fn viz_play(&mut self, rel: String) {
        self.session.visualizer_locked = Some(rel);
        self.persist();
        if !self.visualizer.open {
            self.toggle_visualizer();
        }
    }

    pub(crate) fn viz_toggle_favorite(&mut self, rel: &str) {
        let favs = &mut self.session.visualizer_favorites;
        match favs.iter().position(|f| f == rel) {
            Some(i) => {
                favs.remove(i);
            }
            None => favs.push(rel.to_string()),
        }
        if self.visualizer.browse == Some(VisualizerState::FAVORITES) {
            self.visualizer.browse_list = self.session.visualizer_favorites.clone();
        }
        self.persist();
    }

    /// `true` when the preset on screen changed since the last call (the titlebar label must repaint).
    pub(crate) fn viz_poll(&mut self) -> bool {
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        {
            let Some(s) = self.viz_stage() else { return false };
            s.tick_hud();
            let changed = s.take_changed();
            // After `]` / `[`, name the preset that actually landed (the render thread picks it).
            if changed
                && std::mem::take(&mut self.visualizer.announce)
                && let Some(rel) = self.viz_current()
                && let Some(s) = self.viz_stage()
            {
                let group = rel.split('/').next().unwrap_or_default().to_uppercase();
                s.flash(&format!("{group} · {}", preset_label(&rel)));
            }
            changed
        }
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        {
            false
        }
    }

    /// Shows a group's presets (or the starred ones) in the Settings browser; the same name again closes it.
    pub(crate) fn viz_browse(&mut self, group: &'static str, cx: &mut gpui::Context<'_, Self>) {
        self.visualizer.clear_filter();
        if self.visualizer.browse == Some(group) {
            self.visualizer.browse = None;
            self.visualizer.browse_list = Vec::new();
            return;
        }
        self.visualizer.browse = Some(group);
        self.visualizer.browse_list = Vec::new();
        if group == VisualizerState::FAVORITES {
            self.visualizer.browse_list = self.session.visualizer_favorites.clone();
            return;
        }
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        cx.spawn(async move |this, cx| {
            // ~1-2k file names: listed off the UI thread.
            let list = cx.background_executor().spawn(async move { presets::group_presets(group) }).await;
            let _ = this.update(cx, |app, cx| {
                if app.visualizer.browse == Some(group) {
                    app.visualizer.browse_list = list;
                    app.invalidate_each(Dirty::settings(), cx);
                }
            });
        })
        .detach();
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        let _ = cx;
    }

    pub(crate) fn toggle_visualizer(&mut self) {
        // A small player has no room for it: `sync_visualizer` draws nothing there.
        if !self.visualizer.open && (!self.session.visualizer_enabled || self.mini_player.active) {
            return;
        }
        self.visualizer.open = !self.visualizer.open;
        if self.visualizer.open {
            self.karaoke_open = false;
        }
    }

    /// Starts the GPU stage when the overlay opens, drops it (and its layer) when it closes, and hides the
    /// layer while a popover or modal would otherwise sit underneath it.
    pub(crate) fn sync_visualizer(&mut self, window: &Window) {
        if !self.session.visualizer_enabled {
            self.visualizer.open = false;
        }
        if !self.visualizer.open {
            self.visualizer.fullscreen = false;
        }
        if !self.visualizer.fullscreen {
            self.visualizer.bar_want = false;
        }
        if self.visualizer.fullscreen != self.visualizer.native_fs {
            // Only undo a full screen we entered; one the user chose before opening stays.
            if !self.visualizer.fullscreen {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
                self.visualizer.native_fs = false;
            } else if !window.is_fullscreen() {
                window.toggle_fullscreen();
                self.visualizer.native_fs = true;
            }
        }
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        {
            if !self.visualizer.open || self.mini_player.active || self.audio.is_remote() {
                self.visualizer.stage = None;
                return;
            }
            if self.visualizer.stage.is_none() {
                self.visualizer.stage = mac::Stage::new(window, self.audio.handle(), self.audio.device_rate).map(std::rc::Rc::new);
            }
            let covered = self.modal.is_some()
                || self.output_picker.open
                || self.avatar_menu_open
                || self.notif_open
                || self.spectro_drawer.open
                || self.compact_sidebar_open
                || self.ai_ui.model_menu.open.is_some()
                || !self.shell.overlays.is_empty()
                || self.has_popover_menu();
            if let Some(s) = &self.visualizer.stage {
                s.set_preset_secs(self.session.visualizer_secs);
                s.set_prefs(self.session.visualizer_favorites_only, &self.session.visualizer_favorites, self.session.visualizer_locked.as_ref());
                s.set_hidden(covered);
            }
        }
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        let _ = window;
    }
}
