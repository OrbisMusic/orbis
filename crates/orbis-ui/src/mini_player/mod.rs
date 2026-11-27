mod state;
mod widgets;
mod window_ctl;

pub use state::MiniPlayerState;

use crate::assets::icon_svg;
use crate::cover::{corner_mask, cover_palette, render_cover_fill};
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Rgba, ScrollDelta, ScrollWheelEvent, StatefulInteractiveElement, Styled,
    div, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba,
};
use orbis_types::{Track, format_clock};
use state::{MINI_HEIGHT, MINI_WIDTH};
use std::time::Instant;
use widgets::{render_cover_pulse, render_mini_titlebar, render_progress_filament};

impl OrbisApp {
    pub fn enter_mini_player(&mut self) {
        if self.mini_player.active { return; }
        self.close_modal();
        self.close_avatar_menu();
        self.close_output_picker();
        self.queue_ui.close_menus();
        self.tracks_view.close_popovers();
        self.mini_player.active = true;
        self.mini_player.saved_window = window_ctl::enter_mini_window(MINI_WIDTH, MINI_HEIGHT, self.mini_player.sticky);
    }

    pub fn exit_mini_player(&mut self) {
        if !self.mini_player.active { return; }
        self.mini_player.active = false;
        self.mini_player.hud_text = None;
        self.mini_player.hud_until = None;
        self.wave_dragging = false;
        let saved = self.mini_player.saved_window.take();
        window_ctl::exit_mini_window(saved);
    }

    pub fn toggle_mini_player(&mut self) {
        if self.mini_player.active { self.exit_mini_player(); } else { self.enter_mini_player(); }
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
        let base = if self.session.muted { 0 } else { i16::from(self.session.volume) };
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
                if n != 0 { self.mini_player.scroll_accum -= f32::from(n) * 6.0; }
                n
            }
            ScrollDelta::Lines(pt) => (pt.y * 3.0).round() as i16,
        };
        if step != 0 { self.adjust_mini_volume(step); }
    }

    pub fn scrub_waveform_at(&mut self, cursor_x: Pixels) {
        if let Some(b) = self.wave_bounds && b.size.width > px(0.0) {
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

pub fn render_mini_player(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<OrbisApp>) -> AnyElement {
    let cur = app.current_track().cloned();
    let is_light = app.session.color_mode.is_light();
    let hud_label = if app.wave_dragging {
        cur.as_ref().map(|tr| format!("{} / {}", format_clock(app.session.elapsed), format_clock(tr.duration)))
    } else {
        app.mini_player.active_hud(now).map(str::to_string)
    };
    let aura_col = cur.as_ref().map(|tr| {
        let (c1, _, _) = cover_palette(&tr.id);
        Rgba { a: if is_light { 0.14 } else { 0.26 }, ..rgb(c1) }
    });
    let progress = cur.as_ref().map(|tr| (app.session.elapsed / tr.duration.max(0.1)).clamp(0.0, 1.0) as f32).unwrap_or(0.0);
    let top_rim = if is_light { rgba(0xffffffb0) } else { rgba(0xffffff18) };

    div()
        .id("orbis-mini-shell")
        .relative().size_full().bg(p.rail_glass).text_color(p.ink)
        .flex().flex_col().overflow_hidden()
        .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| { this.handle_mini_scroll(ev); cx.notify(); }))
        .when_some(aura_col, |el, glow| {
            el.child(
                div().absolute().top_0().bottom_0().left_0().w(px(220.0))
                    .bg(linear_gradient(105.0, linear_color_stop(glow, 0.0), linear_color_stop(Rgba { a: 0.0, ..glow }, 1.0))),
            )
        })
        .child(div().absolute().top_0().left_0().right_0().h(px(1.0)).bg(top_rim))
        .child(render_mini_titlebar(app, hud_label, p, cx))
        .child(match cur.as_ref() {
            Some(tr) => render_mini_cockpit(app, tr, p, cx),
            None => render_empty_mini(app, p, cx),
        })
        .when(cur.is_some(), |el| el.child(render_progress_filament(progress, app.wave_dragging, is_light, p, cx)))
        .into_any_element()
}

fn render_mini_cockpit(app: &OrbisApp, cur: &Track, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let is_live = app.is_playing();
    let is_light = app.session.color_mode.is_light();
    let liked = app.session.liked.contains(&cur.id);
    let cur_id_like = cur.id.clone();
    let snap = app.audio.meter_snapshot();
    let cover_shadow: Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: if is_light { 0.16 } else { 0.42 } }.into();
    let play_shadow: Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: if is_light { 0.16 } else { 0.30 } }.into();

    let ctrl_btn = |id: &'static str, ico: &'static str, sz: f32, ico_sz: f32, col: Rgba, on_press: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
        div()
            .id(id).size(px(sz)).rounded(px(999.0)).flex_shrink_0()
            .flex().items_center().justify_center().cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, ico_sz, col))
            .on_click(cx.listener(move |this, _, _, cx| { on_press(this); cx.notify(); }))
    };

    div()
        .w_full().flex_1().min_h(px(0.0)).px(px(12.0)).pb(px(4.0))
        .flex().items_center().gap(px(11.0))
        .child(
            div()
                .id("mini-cute-cover")
                .relative().size(px(50.0)).rounded(px(11.0)).bg(p.card)
                .border_1().border_color(p.hairline).overflow_hidden().flex_shrink_0().cursor_pointer()
                .shadow(vec![BoxShadow { color: cover_shadow, offset: point(px(0.0), px(4.0)), blur_radius: px(12.0), spread_radius: px(-2.0) }])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| { this.toggle_play(); cx.notify(); }))
                .child(render_cover_fill(cur.cover_path.as_deref(), &cur.id, 22.0, 11.0))
                .child(corner_mask(11.0, p.card))
                .when(is_live, |el| el.child(div().absolute().bottom(px(3.5)).right(px(3.5)).child(render_cover_pulse(snap, p)))),
        )
        .child(
            div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(1.5))
                .child(div().text_size(px(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(cur.title.clone()))
                .child(div().text_size(px(11.4)).text_color(p.subtle).truncate().child(cur.artist.clone())),
        )
        .child(
            div().flex_shrink_0().flex().items_center().gap(px(3.0))
                .child(ctrl_btn("mini-prev", "prev-fill", 26.0, 12.5, p.subtle, |a| a.move_track(-1, false), cx))
                .child(
                    div()
                        .id("mini-play-btn").size(px(34.0)).rounded(px(999.0)).bg(p.play_btn_bg)
                        .shadow(vec![BoxShadow { color: play_shadow, offset: point(px(0.0), px(3.0)), blur_radius: px(10.0), spread_radius: px(0.0) }])
                        .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.accent))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(play_pause_icon("mini-play-morph", is_live, 15.5, p.play_btn_ink))
                        .on_click(cx.listener(|this, _, _, cx| { this.toggle_play(); cx.notify(); })),
                )
                .child(ctrl_btn("mini-next", "next-fill", 26.0, 12.5, p.subtle, |a| a.move_track(1, false), cx))
                .child(
                    div()
                        .id("mini-like-btn").ml(px(2.0)).size(px(24.0)).rounded(px(999.0)).flex_shrink_0()
                        .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 13.0, if liked { p.accent } else { p.muted }))
                        .on_click(cx.listener(move |this, _, _, cx| { this.toggle_like(&cur_id_like); cx.notify(); })),
                ),
        )
        .into_any_element()
}

fn render_empty_mini(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let has_tracks = !app.tracks.is_empty();
    div()
        .w_full().flex_1().px(px(14.0)).pb(px(4.0))
        .flex().items_center().justify_between().gap(px(10.0))
        .child(
            div().flex().items_center().gap(px(10.0))
                .child(div().size(px(38.0)).rounded(px(10.0)).bg(p.active_glass).border_1().border_color(p.badge_border).flex().items_center().justify_center().child(icon_svg("orbit", 20.0, p.accent)))
                .child(div().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "mini.nothing_playing"))),
        )
        .child(
            div()
                .id("mini-empty-cta")
                .h(px(28.0)).px(px(12.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().gap(px(5.0)).cursor_pointer().hover(|s| s.opacity(0.92))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg(if has_tracks { "play-fill" } else { "maximize-2" }, 11.5, p.primary_ink))
                .child(div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).child(t(loc, if has_tracks { "queue.play_library" } else { "mini.return_full" })))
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
