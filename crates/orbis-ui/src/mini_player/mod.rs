mod compact;
mod drawer;
mod stage;
mod state;
mod titlebar;
mod widgets;
mod window_ctl;

pub use state::{MiniDrawer, MiniLayout, MiniPlayerState};

use crate::assets::icon_svg;
use crate::cover::cover_palette;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::toast::render_toaster;
use compact::render_compact_body;
use drawer::render_mini_drawer;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Rgba, StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgb,
};
use stage::render_stage_body;
use std::time::Instant;
use titlebar::render_mini_titlebar;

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
        self.mini_player.drawer = MiniDrawer::None;
        let (w, h) = self.mini_player.target_size();
        self.mini_player.saved_window = window_ctl::enter_mini_window(w, h, self.mini_player.sticky);
    }

    pub fn exit_mini_player(&mut self) {
        if !self.mini_player.active {
            return;
        }
        self.mini_player.active = false;
        self.mini_player.drawer = MiniDrawer::None;
        self.wave_dragging = false;
        self.vol_dragging = false;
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
            window_ctl::set_window_sticky(self.mini_player.sticky, self.mini_player.saved_behavior());
        }
        let loc = self.session.locale;
        if self.mini_player.sticky {
            self.toast_success(t(loc, "mini.toast_pinned"));
        } else {
            self.notify_toast(t(loc, "mini.toast_unpinned"));
        }
    }

    pub fn toggle_mini_layout(&mut self) {
        self.mini_player.layout = self.mini_player.layout.toggle();
        if self.mini_player.active {
            let (w, h) = self.mini_player.target_size();
            window_ctl::resize_mini_window(w, h);
        }
    }

    pub fn toggle_mini_drawer(&mut self, target: MiniDrawer) {
        let next = self.mini_player.toggle_drawer(target);
        if next == MiniDrawer::Output {
            self.mini_player.output_devices = self.audio.list_targets();
        }
        if self.mini_player.active {
            let (w, h) = self.mini_player.target_size();
            window_ctl::resize_mini_window(w, h);
        }
    }

    pub fn open_mini_drawer_tab(&mut self, target: MiniDrawer) {
        if self.mini_player.drawer == target {
            return;
        }
        self.mini_player.drawer = target;
        if target == MiniDrawer::Output {
            self.mini_player.output_devices = self.audio.list_targets();
        }
        if self.mini_player.active {
            let (w, h) = self.mini_player.target_size();
            window_ctl::resize_mini_window(w, h);
        }
    }

    pub fn close_mini_drawer(&mut self) {
        if self.mini_player.close_drawer() && self.mini_player.active {
            let (w, h) = self.mini_player.target_size();
            window_ctl::resize_mini_window(w, h);
        }
    }

    pub fn scrub_waveform_at(&mut self, cursor_x: Pixels) {
        if let Some(b) = self.wave_bounds
            && b.size.width > px(0.0)
        {
            let ratio = (cursor_x - b.origin.x) / b.size.width;
            if ratio.is_finite() {
                let dur = self.current_track().map(|t| t.duration).unwrap_or(0.0);
                self.seek_to(f64::from(ratio.clamp(0.0, 1.0)) * dur);
            }
        }
    }

    pub fn scrub_volume_at(&mut self, cursor_x: Pixels) {
        if let Some(b) = self.vol_bounds
            && b.size.width > px(0.0)
        {
            let ratio = (cursor_x - b.origin.x) / b.size.width;
            if ratio.is_finite() {
                let pct = (ratio.clamp(0.0, 1.0) * 100.0).round() as u8;
                self.set_volume(pct);
            }
        }
    }
}

pub fn render_mini_player(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<OrbisApp>) -> AnyElement {
    let cur = app.current_track().cloned();
    let is_light = app.session.color_mode.is_light();
    let tier_badge = cur.as_ref().map(|tr| {
        app.audio
            .build_ledger(tr, &app.session.dsp, app.session.volume_mode, app.session.volume)
            .derive_tier()
            .badge()
    });
    let aura_top = cur.as_ref().map(|tr| {
        let (c1, _, _) = cover_palette(&tr.id);
        Rgba { a: if is_light { 0.11 } else { 0.22 }, ..rgb(c1) }
    });
    let snap = app.audio.meter_snapshot();

    let body = match cur.as_ref() {
        Some(tr) if app.mini_player.layout == MiniLayout::Compact => render_compact_body(app, tr, p, cx),
        Some(tr) => render_stage_body(app, tr, tier_badge.unwrap_or("LOSSLESS"), snap, p, cx),
        None => render_empty_mini(app, p, cx),
    };

    let compact_no_drawer = app.mini_player.layout == MiniLayout::Compact && app.mini_player.drawer == MiniDrawer::None;
    let compact_toast = if compact_no_drawer {
        app.toasts.items.last().map(|t| t.message.clone())
    } else {
        None
    };

    div()
        .id("orbis-mini-shell")
        .relative().size_full().bg(p.rail_glass).text_color(p.ink)
        .flex().flex_col().overflow_hidden()
        .when_some(aura_top, |el, glow| {
            el.child(
                div()
                    .absolute().top_0().left_0().right_0().h(px(230.0))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(glow, 0.0),
                        linear_color_stop(Rgba { a: 0.0, ..glow }, 1.0),
                    )),
            )
        })
        .child(render_mini_titlebar(app, tier_badge, p, cx))
        .child(body)
        .when(app.mini_player.drawer != MiniDrawer::None, |el| el.child(render_mini_drawer(app, p, cx)))
        .when(!compact_no_drawer && !app.toasts.is_empty(), |el| el.child(render_toaster(app, p, now, cx)))
        .when_some(compact_toast, |el, msg| {
            el.child(
                div()
                    .absolute().bottom(px(6.0)).right(px(12.0))
                    .px(px(9.0)).py(px(3.5)).rounded(px(999.0))
                    .bg(p.toast_bg).border_1().border_color(p.toast_border)
                    .text_size(px(10.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink)
                    .child(msg),
            )
        })
        .into_any_element()
}

fn render_empty_mini(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let has_tracks = !app.tracks.is_empty();
    div()
        .flex_1().px(px(24.0)).pb(px(16.0))
        .flex().flex_col().items_center().justify_center().gap(px(12.0))
        .child(
            div()
                .size(px(58.0)).rounded(px(16.0)).bg(p.active_glass)
                .border_1().border_color(p.badge_border)
                .flex().items_center().justify_center()
                .child(icon_svg("orbit", 30.0, p.accent)),
        )
        .child(div().text_size(px(14.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "mini.nothing_playing")))
        .child(
            div()
                .id("mini-empty-cta")
                .h(px(32.0)).px(px(14.0)).rounded(px(999.0))
                .bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().gap(px(6.0)).cursor_pointer()
                .hover(|s| s.opacity(0.92))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg(if has_tracks { "play-fill" } else { "maximize-2" }, 12.5, p.primary_ink))
                .child(div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, if has_tracks { "queue.play_library" } else { "mini.return_full" })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_tracks {
                        let all: Vec<String> = this.tracks.iter().map(|tr| tr.id.clone()).collect();
                        this.start_queue(all, 0, "Your Shelf", None);
                    } else {
                        this.exit_mini_player();
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}
