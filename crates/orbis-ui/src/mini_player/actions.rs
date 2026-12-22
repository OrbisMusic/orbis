use super::state::Look;
use super::window_ctl::{self, SavedWindowState};
use crate::i18n::t;
use crate::shell_logic::settings_as_modal;
use crate::state::{ActiveNav, OrbisApp};
use gpui::{Context, Pixels, ScrollWheelEvent, px};
use orbis_types::format_clock;
use std::time::Instant;

impl OrbisApp {
    /// Gives the window the mini player's size while the layout is one of the small players, and its own back after.
    pub(crate) fn mini_sync(&mut self) {
        let want = Look::of(&self.shell.workspace.layout, self.shell.zoom).filter(|_| !self.wizard.active);
        if want == self.mini_player.active.then_some(self.mini_player.look) {
            let page = self.mini_player.active && self.nav == ActiveNav::Settings && settings_as_modal(&self.shell.workspace.layout);
            if page != std::mem::replace(&mut self.mini_player.page, page) {
                self.shell.traffic_lights = None;
            }
            // The page came or went, or its zoom changed.
            if self.mini_player.active && self.mini_player.fitted != self.mini_player.window_size(self.shell.zoom) {
                self.fit_mini_window(false);
            }
            return;
        }
        self.shell.traffic_lights = None; // the window's frame can come or go, and its buttons with it
        match want {
            Some(look) => self.enter_mini_player(look),
            None => self.exit_mini_player(),
        }
    }

    /// Switches to the mini player layout (Steel Amp), or from it to the one before.
    pub(crate) fn toggle_mini_player(&mut self, cx: &mut Context<'_, Self>) {
        let id = if self.mini_player.active {
            // shortcut: the layout before is not saved, so after a restart this is Default; save it with the settings if that is missed.
            self.mini_player.back.clone().unwrap_or_else(|| "studio-reference".into())
        } else {
            "steel-amp".into()
        };
        self.run_ws_command("theme.switch", serde_json::json!({ "id": id }), cx);
    }

    fn enter_mini_player(&mut self, look: Look) {
        self.close_modal();
        self.close_avatar_menu();
        self.close_output_picker();
        self.queue_ui.close_menus();
        self.tracks_view.close_popovers();
        self.visualizer.open = false;
        self.visualizer.fullscreen = false;
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        {
            self.visualizer.stage = None;
        }
        self.karaoke_open = false;
        self.spectro_drawer.set_open(false);
        let was_active = std::mem::replace(&mut self.mini_player.active, true);
        // The page the layout was picked on stays with the layout before; from one small player to another it stays open.
        if !was_active && self.nav == ActiveNav::Settings {
            self.go_home();
        }
        self.mini_player.look = look;
        self.mini_player.grab = None;
        self.mini_player.knob_vis = if self.session.muted { 0.0 } else { f32::from(self.session.volume) };
        let before = self.fit_mini_window(false);
        // From one small player to another, the window to go back to stays the full one.
        if !was_active {
            self.mini_player.saved_window = before;
        }
    }

    /// Gives the window the size and frame of what the player shows now; answers what it was before.
    /// It keeps its top left corner, or its middle when `centred`.
    pub(super) fn fit_mini_window(&mut self, centred: bool) -> Option<SavedWindowState> {
        let (w, h) = self.mini_player.window_size(self.shell.zoom);
        self.mini_player.fitted = (w, h);
        window_ctl::enter_mini_window(w, h, self.mini_player.sticky, self.mini_player.is_shaped(), centred)
    }

    fn exit_mini_player(&mut self) {
        self.mini_player.active = false;
        self.mini_player.page = false;
        self.mini_player.hud_text = None;
        self.mini_player.hud_until = None;
        self.wave_dragging = false;
        self.mini_player.knob_drag = None;
        self.mini_player.grab = None;
        let saved = self.mini_player.saved_window.take();
        window_ctl::exit_mini_window(saved);
    }

    pub fn toggle_mini_sticky(&mut self) {
        self.mini_player.sticky = !self.mini_player.sticky;
        if self.mini_player.active {
            window_ctl::set_window_sticky(self.mini_player.sticky, self.mini_player.saved_behavior());
        }
        let loc = self.session.locale;
        let msg = t(loc, if self.mini_player.sticky { "mini.toast_pinned" } else { "mini.toast_unpinned" });
        self.mini_player.show_hud(msg, Instant::now());
    }

    pub fn adjust_mini_volume(&mut self, delta: i16) {
        self.mini_player.dim_restore = None;
        self.nudge_volume(delta);
        self.mini_player.flash_knob_value(Instant::now());
    }

    pub fn toggle_mini_mute(&mut self) {
        self.toggle_mute();
        self.mini_player.flash_knob_value(Instant::now());
    }

    /// DIM drops the level to ~30% and restores it on the next press (any manual volume change cancels it).
    pub fn toggle_mini_dim(&mut self) {
        let next = match self.mini_player.dim_restore.take() {
            Some(prev) => prev,
            None => {
                let cur = self.session.volume;
                self.mini_player.dim_restore = Some(cur);
                (u16::from(cur) * 3 / 10) as u8
            }
        };
        self.set_volume(next);
        self.mini_player.flash_knob_value(Instant::now());
    }

    /// Grabs the knob: remembers the pointer angle so turning is relative, like a real knob (no jump on press).
    pub fn begin_mini_knob(&mut self, x: f32, y: f32) {
        let Some((cx0, cy0)) = self.mini_player.knob_center else { return };
        let cur = if self.session.muted { 0.0 } else { f32::from(self.session.volume) };
        self.mini_player.knob_fling_vel = 0.0; // grabbing a spinning knob stops it
        self.mini_player.knob_moved_at = None;
        self.mini_player.knob_drag = Some((pointer_deg(x - cx0, y - cy0), cur));
    }

    /// Turns the knob by however far the pointer has swept around its centre since the last move.
    pub fn drag_mini_knob(&mut self, x: f32, y: f32) {
        let (Some((cx0, cy0)), Some((last, acc))) = (self.mini_player.knob_center, self.mini_player.knob_drag) else { return };
        let (dx, dy) = (x - cx0, y - cy0);
        if dx.hypot(dy) < 6.0 {
            return;
        } // angle is meaningless right at the centre
        self.mini_player.flash_knob_value(Instant::now());
        let (deg, next) = knob_turn(last, acc, pointer_deg(dx, dy));
        self.mini_player.knob_drag = Some((deg, next));
        let now = Instant::now();
        if let Some(t0) = self.mini_player.knob_moved_at {
            let dt = now.duration_since(t0).as_secs_f32().max(1e-3);
            let inst = ((next - acc) / dt).clamp(-600.0, 600.0);
            let mp = &mut self.mini_player;
            mp.knob_fling_vel = mp.knob_fling_vel * 0.5 + inst * 0.5;
        }
        self.mini_player.knob_moved_at = Some(now);
        self.mini_player.dim_restore = None;
        let vol = next.round() as u8;
        if vol != self.session.volume || self.session.muted {
            self.set_volume(vol);
            self.mini_player.flash_knob_value(Instant::now());
        }
    }

    /// Mouse released: keep spinning only if the hand was still moving.
    pub fn release_mini_knob(&mut self) {
        let mp = &mut self.mini_player;
        if mp.knob_drag.take().is_none() {
            return;
        }
        let fresh = mp.knob_moved_at.is_some_and(|t| t.elapsed().as_millis() < 80);
        if !fresh || mp.knob_fling_vel.abs() < 25.0 {
            mp.knob_fling_vel = 0.0;
        }
        mp.knob_fling_acc = if self.session.muted { 0.0 } else { f32::from(self.session.volume) };
    }

    /// One physics step per frame: fling with friction, then a slightly under-damped spring draws the knob.
    /// Returns true while anything is still moving (keeps frames coming).
    pub fn step_mini_knob(&mut self, now: Instant) -> bool {
        if !self.mini_player.is_native() {
            self.mini_player.knob_step_at = None;
            return false;
        }
        let dt = self.mini_player.knob_step_at.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.mini_player.knob_step_at = Some(now);
        if self.mini_player.knob_drag.is_none() && self.mini_player.knob_fling_vel != 0.0 {
            let mp = &mut self.mini_player;
            mp.knob_fling_acc = (mp.knob_fling_acc + mp.knob_fling_vel * dt).clamp(0.0, 100.0);
            mp.knob_fling_vel *= (-KNOB_FRICTION * dt).exp();
            let at_stop = mp.knob_fling_acc <= 0.0 || mp.knob_fling_acc >= 100.0;
            if at_stop || mp.knob_fling_vel.abs() < 3.0 {
                mp.knob_fling_vel = 0.0;
            }
            let v = mp.knob_fling_acc.round() as u8;
            if v != self.session.volume || self.session.muted {
                self.set_volume(v);
                if self.session.volume != v {
                    self.mini_player.knob_fling_vel = 0.0;
                } // volume locked (DoP)
                self.mini_player.flash_knob_value(now);
            }
        }
        let target = if self.session.muted { 0.0 } else { f32::from(self.session.volume) };
        let mp = &mut self.mini_player;
        let (x, v) = spring_step(mp.knob_vis, mp.knob_vis_vel, target, dt);
        mp.knob_vis = x;
        mp.knob_vis_vel = v;
        // Readout keeps frames coming through its fade, plus one frame after it ends to clear it.
        let readout = mp.knob_label_until.is_some_and(|t| now < t + std::time::Duration::from_millis(50));
        mp.knob_drag.is_some() || mp.knob_fling_vel != 0.0 || (target - x).abs() > 0.05 || v.abs() > 0.5 || readout
    }

    /// Restarts the title marquee on track change; true while it needs frames.
    pub fn tick_mini_marquee(&mut self, now: Instant) -> bool {
        if !self.mini_player.active || !self.is_playing() {
            return false;
        }
        let id = self.current_track().map(|t| t.id.clone()).unwrap_or_default();
        let mp = &mut self.mini_player;
        if mp.marquee_key != id {
            mp.marquee_key = id;
            mp.marquee_t0 = Some(now);
            mp.title_w = 0.0;
        }
        mp.title_w > mp.title_view_w + 0.5 && mp.title_view_w > 0.0
    }

    pub fn handle_mini_scroll(&mut self, ev: &ScrollWheelEvent) {
        let step = crate::volume_actions::wheel_steps(ev.delta, &mut self.mini_player.scroll_accum);
        if step != 0 {
            self.adjust_mini_volume(step);
        }
    }

    pub fn scrub_waveform_at(&mut self, cursor_x: Pixels) {
        if let Some(b) = self.wave_bounds
            && b.size.width > px(0.0)
        {
            let ratio = (cursor_x - b.origin.x) / b.size.width;
            if ratio.is_finite() {
                let dur = self.current_track().map(|t| t.duration).unwrap_or(0.0);
                let sec = f64::from(ratio.clamp(0.0, 1.0)) * dur;
                self.seek_to(sec);
                self.mini_player.show_hud(format!("{} / {}", format_clock(sec), format_clock(dur)), Instant::now());
            }
        }
    }
}

/// Fling decay rate (1/s): a flick coasts for roughly half a second.
const KNOB_FRICTION: f32 = 5.0;

/// Slightly under-damped spring (k=420, ζ≈0.72): the drawn knob catches up with a tiny settle, like a weighted dial.
pub(crate) fn spring_step(x: f32, v: f32, target: f32, dt: f32) -> (f32, f32) {
    const K: f32 = 420.0;
    const C: f32 = 29.5;
    let mut x = x;
    let mut v = v;
    let steps = (dt / 0.004).ceil().max(1.0) as usize; // sub-steps keep it stable at low frame rates
    let h = dt / steps as f32;
    for _ in 0..steps {
        v += (K * (target - x) - C * v) * h;
        x += v * h;
    }
    (x, v)
}

/// Pointer angle around the knob in degrees, 0 = 12 o'clock, clockwise positive.
pub(crate) fn pointer_deg(dx: f32, dy: f32) -> f32 {
    dx.atan2(-dy).to_degrees()
}

/// Knob sweep is 270° for 0..100%. Returns (new last angle, new volume) after the pointer moved to `deg`.
pub(crate) fn knob_turn(last: f32, acc: f32, deg: f32) -> (f32, f32) {
    let delta = (deg - last + 540.0).rem_euclid(360.0) - 180.0; // shortest way round, so ±180° wrap never jumps
    (deg, (acc + delta * 100.0 / 270.0).clamp(0.0, 100.0))
}
