use super::window_ctl;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use gpui::{Pixels, ScrollDelta, ScrollWheelEvent, px};
use orbis_types::format_clock;
use std::time::Instant;

impl OrbisApp {
    pub fn enter_mini_player(&mut self) {
        if self.mini_player.active {
            return;
        }
        self.close_modal();
        self.close_avatar_menu();
        self.close_output_picker();
        self.queue_ui.close_menus();
        self.tracks_view.close_popovers();
        self.mini_player.active = true;
        self.shell.mini_fallback = false;
        let (w, h) = self.mini_view().window_size();
        self.mini_player.saved_window =
            window_ctl::enter_mini_window(w, h, self.mini_player.sticky);
    }

    pub fn exit_mini_player(&mut self) {
        if !self.mini_player.active {
            return;
        }
        self.mini_player.active = false;
        self.mini_player.hud_text = None;
        self.mini_player.hud_until = None;
        self.wave_dragging = false;
        let saved = self.mini_player.saved_window.take();
        window_ctl::exit_mini_window(saved);
    }

    pub fn toggle_mini_player(&mut self) {
        if self.mini_player.active {
            self.exit_mini_player();
        } else {
            self.enter_mini_player();
        }
    }

    pub fn toggle_mini_sticky(&mut self) {
        self.mini_player.sticky = !self.mini_player.sticky;
        if self.mini_player.active {
            window_ctl::set_window_sticky(
                self.mini_player.sticky,
                self.mini_player.saved_behavior(),
            );
        }
        let loc = self.session.locale;
        let msg = t(
            loc,
            if self.mini_player.sticky {
                "mini.toast_pinned"
            } else {
                "mini.toast_unpinned"
            },
        );
        self.mini_player.show_hud(msg, Instant::now());
    }

    pub fn adjust_mini_volume(&mut self, delta: i16) {
        let base = if self.session.muted {
            0
        } else {
            i16::from(self.session.volume)
        };
        let next = (base + delta).clamp(0, 100) as u8;
        self.set_volume(next);
        let n = next.to_string();
        let msg = tf(self.session.locale, "mini.vol_pct", &[("n", &n)]);
        self.mini_player.show_hud(msg, Instant::now());
    }

    pub fn toggle_mini_mute(&mut self) {
        self.toggle_mute();
        let loc = self.session.locale;
        let msg = if self.session.muted || self.session.volume == 0 {
            t(loc, "mini.muted").to_string()
        } else {
            let n = self.session.volume.to_string();
            tf(loc, "mini.vol_pct", &[("n", &n)])
        };
        self.mini_player.show_hud(msg, Instant::now());
    }

    pub fn handle_mini_scroll(&mut self, ev: &ScrollWheelEvent) {
        let step = match ev.delta {
            ScrollDelta::Pixels(pt) => {
                self.mini_player.scroll_accum += f32::from(pt.y);
                let n = (self.mini_player.scroll_accum / 6.0).trunc() as i16;
                if n != 0 {
                    self.mini_player.scroll_accum -= f32::from(n) * 6.0;
                }
                n
            }
            ScrollDelta::Lines(pt) => (pt.y * 3.0).round() as i16,
        };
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
                self.mini_player.show_hud(
                    format!("{} / {}", format_clock(sec), format_clock(dur)),
                    Instant::now(),
                );
            }
        }
    }
}
