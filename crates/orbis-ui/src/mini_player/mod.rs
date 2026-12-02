mod mod_override;
mod state;
mod widgets;
mod window_ctl;

pub use mod_override::{MiniView, resolve_mini_view};
pub use state::{MINI_HEIGHT, MINI_WIDTH, MiniPlayerState};
pub use window_ctl::{resize_main_window, set_traffic_lights_visible};

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Rgba, ScrollWheelEvent, StatefulInteractiveElement,
    Styled, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative, rgb, rgba,
};
use orbis_types::{DspConfig, RepeatMode, Track, format_clock};
use std::time::Instant;
use widgets::{render_lcd_wave, render_mini_titlebar, render_volume_knob};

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
        self.mini_player.knob_vis = if self.session.muted { 0.0 } else { f32::from(self.session.volume) };
        self.shell.mini_fallback = false;
        let (w, h) = self.mini_view().window_size();
        self.mini_player.saved_window = window_ctl::enter_mini_window(w, h, self.mini_player.sticky);
    }

    pub fn exit_mini_player(&mut self) {
        if !self.mini_player.active {
            return;
        }
        self.mini_player.active = false;
        self.mini_player.hud_text = None;
        self.mini_player.hud_until = None;
        self.wave_dragging = false;
        self.mini_player.knob_drag = None;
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
        if !self.mini_player.active {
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
        if !self.mini_player.active {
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

pub fn render_mini_player(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<OrbisApp>) -> AnyElement {
    if let Some(custom) = mod_override::render_mini_override(app, p, cx) {
        return custom;
    }
    let cur = app.current_track().cloned();
    let hud_label = if app.wave_dragging {
        cur.as_ref().map(|tr| format!("{} / {}", format_clock(app.session.elapsed), format_clock(tr.duration)))
    } else {
        app.mini_player.active_hud(now).map(str::to_string)
    };
    let ink = lcd_ink(p.accent);

    div()
        .id("orbis-mini-shell")
        .relative()
        .size_full()
        .bg(rgb(0x000000))
        .text_color(ink)
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
            this.handle_mini_scroll(ev);
            cx.notify();
        }))
        .child(render_mini_titlebar(app, hud_label, p, cx))
        .child(
            div()
                .w_full()
                .h(p.px(DISPLAY_H))
                .flex_shrink_0()
                .flex()
                .bg(linear_gradient(180.0, linear_color_stop(rgb(0x05070a), 0.0), linear_color_stop(rgb(0x000000), 1.0)))
                .child(div().flex_1().min_w(p.px(0.0)).pl(p.px(14.0)).pr(p.px(8.0)).py(p.px(6.0)).child(match cur.as_ref() {
                    Some(tr) => render_lcd(app, tr, p, cx),
                    None => render_empty_mini(app, p, cx),
                }))
                .child(div().w(p.px(KNOB_GAP_W)).flex_shrink_0())
                .child(render_info_column(cur.as_ref(), &app.mini_player.size_label, p)),
        )
        .child(render_transport_row(app, p, cx))
        .child(render_fx_row(app, p, cx))
        .child(render_base_strip(p))
        .child(render_volume_knob(app, p, cx))
        .into_any_element()
}

/// Screen colour at the title's height, for the marquee's soft edges.
const LCD_EDGE: Rgba = Rgba { r: 0.016, g: 0.022, b: 0.03, a: 1.0 };
pub(crate) const TITLE_H: f32 = 24.0;
const DISPLAY_H: f32 = 78.0;
const ROW_H: f32 = 25.0;
const INFO_W: f32 = 100.0;
const KNOB_GAP_W: f32 = 128.0;

/// LCD text/wave colour: the theme accent lifted toward white so it reads on the black screen.
pub(super) fn lcd_ink(a: Rgba) -> Rgba {
    Rgba { r: a.r + (1.0 - a.r) * 0.35, g: a.g + (1.0 - a.g) * 0.35, b: a.b + (1.0 - a.b) * 0.35, a: 1.0 }
}

fn render_lcd(app: &OrbisApp, cur: &Track, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let ink = lcd_ink(p.accent);
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    div()
        .size_full()
        .flex()
        .flex_col()
        .justify_center()
        .gap(p.px(8.0))
        .child(render_title_marquee(app, cur, ink, p, cx))
        .child(render_lcd_wave(app.current_wave().to_vec(), progress, ink, p, cx))
        .into_any_element()
}

const MARQUEE_GAP: f32 = 48.0;
const MARQUEE_PAUSE_SECS: f32 = 1.6;
const MARQUEE_PT_PER_SEC: f32 = 28.0;

/// Scroll offset for a title `text_w` wide in a `view_w` viewport: rest at the start, then glide one full
/// cycle (text + gap) so the trailing copy lands exactly where the first began, and repeat.
pub(crate) fn marquee_offset(secs: f32, text_w: f32, view_w: f32) -> f32 {
    if text_w <= view_w + 0.5 || !secs.is_finite() {
        return 0.0;
    }
    let cycle = text_w + MARQUEE_GAP;
    let t = secs % (MARQUEE_PAUSE_SECS + cycle / MARQUEE_PT_PER_SEC);
    if t < MARQUEE_PAUSE_SECS { 0.0 } else { ((t - MARQUEE_PAUSE_SECS) * MARQUEE_PT_PER_SEC).min(cycle) }
}

/// "Artist • Title" that marquees when it doesn't fit. Widths are measured on paint and used next frame.
fn render_title_marquee(app: &OrbisApp, cur: &Track, ink: Rgba, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let mp = &app.mini_player;
    let scrolling = mp.title_w > mp.title_view_w + 0.5 && mp.title_view_w > 0.0;
    let secs = mp.marquee_t0.map_or(0.0, |t| t.elapsed().as_secs_f32());
    let offset = marquee_offset(secs, mp.title_w, mp.title_view_w);
    let line = |measure: bool, cx: &mut Context<OrbisApp>| {
        let entity = cx.entity().downgrade();
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .items_baseline()
            .gap(p.px(6.0))
            .whitespace_nowrap()
            .child(div().font_weight(FontWeight::BOLD).child(cur.artist.clone()))
            .child(div().child("•"))
            .child(div().child(cur.title.clone()))
            .when(measure, |el| {
                el.child(
                    canvas(
                        move |b, _, cx| {
                            let w = f32::from(b.size.width);
                            let _ = entity.update(cx, |app, _| app.mini_player.title_w = w);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
    };
    let view_entity = cx.entity().downgrade();
    let fade = |angle: f32| linear_gradient(angle, linear_color_stop(LCD_EDGE, 0.0), linear_color_stop(Rgba { a: 0.0, ..LCD_EDGE }, 1.0));
    div()
        .relative()
        .w_full()
        .h(p.px(22.0))
        .flex_shrink_0()
        .overflow_hidden()
        .text_size(p.text(17.0))
        .text_color(ink)
        .child(
            canvas(
                move |b, _, cx| {
                    let w = f32::from(b.size.width);
                    let _ = view_entity.update(cx, |app, _| app.mini_player.title_view_w = w);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(p.px(-offset))
                .flex()
                .items_center()
                .gap(p.px(MARQUEE_GAP))
                .child(line(true, cx))
                .when(scrolling, |el| el.child(line(false, cx))),
        )
        .when(scrolling && offset > 0.0, |el| el.child(div().absolute().top_0().bottom_0().left_0().w(p.px(14.0)).bg(fade(90.0))))
        .when(scrolling, |el| el.child(div().absolute().top_0().bottom_0().right_0().w(p.px(14.0)).bg(fade(270.0))))
        .into_any_element()
}

fn file_size_label(tr: &Track, cache: &std::cell::RefCell<(String, String)>) -> String {
    let mut c = cache.borrow_mut();
    if c.0 != tr.id {
        let label = match std::fs::metadata(&tr.audio_path) {
            Ok(m) => format!("{:.1} MB", m.len() as f64 / 1_048_576.0),
            Err(_) => "—".into(),
        };
        *c = (tr.id.clone(), label);
    }
    c.1.clone()
}

fn render_info_column(cur: Option<&Track>, size_cache: &std::cell::RefCell<(String, String)>, p: Palette) -> AnyElement {
    let rows: [String; 3] = match cur {
        Some(tr) => [format_clock(tr.duration), tr.format.to_uppercase(), file_size_label(tr, size_cache)],
        None => ["--:--".into(), "—".into(), "—".into()],
    };
    let mut col = div().w(p.px(INFO_W)).h_full().flex_shrink_0().pl(p.px(6.0)).pr(p.px(10.0)).py(p.px(6.0)).flex().flex_col();
    for (i, text) in rows.into_iter().enumerate() {
        col = col.child(
            div()
                .w_full()
                .flex_1()
                .flex()
                .items_center()
                .justify_end()
                .text_size(p.text(14.0))
                .text_color(lcd_ink(p.accent))
                .truncate()
                .when(i < 2, |el| el.border_b(p.bw()).border_color(rgb(0x3a3f48)))
                .child(text),
        );
    }
    col.into_any_element()
}

// Fixed metal faceplate (deliberately not themed).
const ENGRAVE: u32 = 0x232427;

/// One continuous brushed-metal sheen across the whole button strip: the light peaks over Play and
/// falls off to warm grey at both ends. Buttons are just engraved cells on top of it.
const STRIP_SHEEN: &[(f32, u32)] = &[
    (0.00, 0x7c746c),
    (0.14, 0x91887f),
    (0.30, 0xb7b3ae),
    (0.38, 0xcfcfcf),
    (0.47, 0xdadada),
    (0.53, 0xefefef),
    (0.59, 0xd2d2d2),
    (0.67, 0xc3c3c3),
    (0.76, 0xa6a6a6),
    (0.86, 0x8e8984),
    (1.00, 0x837b73),
];
/// Dim gunmetal rail under the effect row, lit just left of centre.
const RAIL_SHEEN: &[(f32, u32)] = &[(0.00, 0x17181a), (0.30, 0x222326), (0.50, 0x2e2f32), (0.62, 0x2b2c2f), (0.85, 0x1f2023), (1.00, 0x141517)];
/// Thin lit edge where the effect row meets the base.
const EDGE_SHEEN: &[(f32, u32)] = &[(0.00, 0x232427), (0.50, 0x3d3e42), (1.00, 0x1e1f22)];
/// Bright lip under the rail.
const LIP_SHEEN: &[(f32, u32)] = &[(0.00, 0x2a2b2e), (0.30, 0x3e3f43), (0.52, 0x5a5b60), (0.75, 0x404145), (1.00, 0x232427)];

/// Absolute horizontal-gradient slices that together make a multi-stop sheen (gpui gradients have two stops).
fn sheen(stops: &'static [(f32, u32)]) -> impl Iterator<Item = gpui::Div> {
    stops.windows(2).map(|w| {
        let ((x0, c0), (x1, c1)) = (w[0], w[1]);
        div().absolute().top_0().bottom_0().left(relative(x0)).w(relative(x1 - x0 + 0.002)).bg(linear_gradient(
            90.0,
            linear_color_stop(rgb(c0), 0.0),
            linear_color_stop(rgb(c1), 1.0),
        ))
    })
}

/// Vertical light falloff laid over a sheen: lit top edge, shaded bottom.
fn falloff(top: u32, bottom: u32) -> gpui::Div {
    div().absolute().top_0().bottom_0().left_0().right_0().bg(linear_gradient(180.0, linear_color_stop(rgba(top), 0.0), linear_color_stop(rgba(bottom), 1.0)))
}

fn render_transport_row(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let s = &app.session;
    let repeat_icon = if s.repeat == RepeatMode::One { "mini-repeat-one" } else { "mini-repeat" };
    let muted = s.muted || s.volume == 0;
    let dimmed = app.mini_player.dim_restore.is_some();
    div()
        .relative()
        .w_full()
        .h(p.px(ROW_H))
        .flex_shrink_0()
        .flex()
        .border_t(p.bw())
        .border_b(p.bw())
        .border_color(rgb(0x141414))
        .children(sheen(STRIP_SHEEN))
        .child(falloff(0xffffff40, 0x00000038))
        .child(seg_btn("mini-shuffle", Glyph::Icon("mini-shuffle"), s.shuffle, 50.0, p, cx, |a| a.toggle_shuffle()).icon_tip(t(s.locale, "genres.shuffle"), p))
        .child(
            seg_btn("mini-repeat", Glyph::Icon(repeat_icon), s.repeat != RepeatMode::Off, 50.0, p, cx, |a| {
                a.session.repeat = a.session.repeat.next();
                a.mark_persist_dirty();
                a.notify_toast(crate::i18n::repeat_toast(a.session.locale, a.session.repeat));
            })
            .icon_tip(t(s.locale, "tip.repeat"), p),
        )
        .child(seg_btn("mini-prev", Glyph::Icon("mini-prev"), false, 58.0, p, cx, |a| a.move_track(-1, false)).icon_tip(t(s.locale, "tip.previous"), p))
        .child(
            seg_btn("mini-play", Glyph::Play(app.is_playing()), false, 58.0, p, cx, |a| a.toggle_play())
                .icon_tip(t(s.locale, if app.is_playing() { "hero.pause" } else { "track.play" }), p),
        )
        .child(seg_btn("mini-next", Glyph::Icon("mini-next"), false, 58.0, p, cx, |a| a.move_track(1, false)).icon_tip(t(s.locale, "tip.next"), p))
        .child(div().flex_1().h_full().border_l(p.bw()).border_color(rgba(0xffffff40)))
        .child(seg_btn("mini-dim", Glyph::Text("DIM"), dimmed, 50.0, p, cx, |a| a.toggle_mini_dim()))
        .child(seg_btn("mini-mute", Glyph::Text("MUTE"), muted, 50.0, p, cx, |a| a.toggle_mini_mute()))
        .into_any_element()
}

enum Glyph {
    Icon(&'static str),
    Play(bool),
    Text(&'static str),
}

/// 2:1 engraved glyph (assets/mini/*.svg, 36×18 viewBox).
fn wide_icon(name: &'static str, col: Rgba, p: Palette) -> AnyElement {
    gpui::svg().path(format!("icons/{name}.svg")).w(p.px(32.0)).h(p.px(16.0)).flex_shrink_0().text_color(col).into_any_element()
}

/// Engraved cell on the shared metal: dark groove on the right, lit edge on the left; latched = pressed in.
fn seg_btn(
    id: &'static str,
    glyph: Glyph,
    latched: bool,
    w: f32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
    on_press: fn(&mut OrbisApp),
) -> gpui::Stateful<gpui::Div> {
    let col = rgb(if latched { 0x0c0d0f } else { ENGRAVE });
    let content: AnyElement = match glyph {
        Glyph::Icon(ico) => wide_icon(ico, col, p),
        Glyph::Play(live) => wide_icon(if live { "mini-pause" } else { "mini-play" }, col, p),
        Glyph::Text(label) => div().text_size(p.text(14.0)).font_weight(FontWeight::EXTRA_BOLD).text_color(col).child(label).into_any_element(),
    };
    div()
        .id(id)
        .w(p.px(w))
        .h_full()
        .flex_shrink_0()
        .border_l(p.bw())
        .border_r(p.bw())
        .border_color(rgba(0x0000008c))
        .when(latched, |el| el.bg(linear_gradient(180.0, linear_color_stop(rgba(0x00000040), 0.0), linear_color_stop(rgba(0x00000014), 1.0))))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0xffffff1c)))
        .active(|s| s.bg(rgba(0x00000030)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(content)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
}

/// Effect strip: real DSP switches (crossfeed, 24-bit dither) and the EQ preset.
fn render_fx_row(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let dsp = &app.session.dsp;
    let on_ink = rgb(0xe8edf3);
    let off_ink = rgb(0x5a6068);
    // Crossfeed and Dither hug their labels; EQ takes the rest.
    let slot = |id: &'static str| {
        div()
            .id(id)
            .flex_none()
            .h_full()
            .px(p.px(10.0))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .overflow_hidden()
            .border_r(p.bw())
            .border_color(rgb(0x2a2f38))
            .text_size(p.text(13.0))
            .font_weight(FontWeight::BOLD)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    };
    let fx = |id: &'static str, label: String, on: bool, toggle: fn(&mut DspConfig), cx: &mut Context<OrbisApp>| {
        let ink = if on { on_ink } else { off_ink };
        slot(id)
            .cursor_pointer()
            .text_color(ink)
            .child(icon_svg("power", 13.0 * p.m.zoom, ink))
            .child(div().whitespace_nowrap().child(label))
            .child(div().text_size(p.text(11.0)).child("▼"))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut cfg = this.session.dsp.clone();
                toggle(&mut cfg);
                this.apply_dsp_silent(cfg);
                cx.notify();
            }))
    };
    let eq_on = dsp.bands.iter().any(|b| b.gain_db.abs() > 0.01);
    let eq_label =
        if dsp.preset_name.is_empty() { "EQ".to_string() } else { format!("EQ: {}", crate::i18n::localize_dsp_preset(app.session.locale, &dsp.preset_name)) };
    div()
        .w_full()
        .h(p.px(26.0))
        .flex_shrink_0()
        .flex()
        .bg(linear_gradient(180.0, linear_color_stop(rgb(0x0e1117), 0.0), linear_color_stop(rgb(0x07090c), 1.0)))
        .child(fx(
            "mini-fx-crossfeed",
            crate::i18n::t(app.session.locale, "mini.crossfeed").into(),
            dsp.crossfeed_enabled,
            |c| c.crossfeed_enabled = !c.crossfeed_enabled,
            cx,
        ))
        .child(fx("mini-fx-dither", "Pro Dither".into(), dsp.dither_24bit, |c| c.dither_24bit = !c.dither_24bit, cx))
        .child(
            slot("mini-fx-eq")
                .flex_1()
                .min_w(p.px(0.0))
                .border_r_0()
                .text_color(if eq_on { on_ink } else { off_ink })
                .child(icon_svg("power", 13.0 * p.m.zoom, if eq_on { on_ink } else { off_ink }))
                .child(div().flex_1().min_w(p.px(0.0)).truncate().child(eq_label))
                .child(div().text_size(p.text(11.0)).child("▼")),
        )
        .into_any_element()
}

/// Bottom of the case, top to bottom: lit top edge, black seam, gunmetal rail, bright lip, dark seam, black foot.
/// Every metal layer peaks a little right of centre, like the strip above it.
fn render_base_strip(p: Palette) -> AnyElement {
    let band = |h: f32, stops: &'static [(f32, u32)], top: u32, bottom: u32| {
        div().relative().w_full().h(p.px(h)).flex_shrink_0().children(sheen(stops)).child(falloff(top, bottom))
    };
    div()
        .w_full()
        .flex_1()
        .flex()
        .flex_col()
        .child(band(1.0, EDGE_SHEEN, 0x00000000, 0x00000000))
        .child(div().w_full().h(p.px(1.5)).flex_shrink_0().bg(rgb(0x020202)))
        .child(band(8.0, RAIL_SHEEN, 0x00000040, 0xffffff0a))
        .child(band(1.0, LIP_SHEEN, 0x00000000, 0x00000000))
        .child(div().w_full().h(p.px(1.5)).flex_shrink_0().bg(rgb(0x0b0b0c)))
        .child(div().w_full().flex_1().bg(linear_gradient(180.0, linear_color_stop(rgb(0x0e0e0f), 0.0), linear_color_stop(rgb(0x000000), 1.0))))
        .into_any_element()
}

fn render_empty_mini(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let has_tracks = !app.tracks.is_empty();
    let ink = lcd_ink(p.accent);
    div()
        .id("mini-empty-cta")
        .size_full()
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg(if has_tracks { "play-fill" } else { "orbit" }, 18.0 * p.m.zoom, ink))
        .child(
            div()
                .text_size(p.text(17.0))
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
                .child(t(loc, if has_tracks { "queue.play_library" } else { "mini.nothing_playing" })),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if has_tracks {
                let all: Vec<String> = this.tracks.iter().map(|tr| tr.id.clone()).collect();
                this.start_queue(all, 0, "Your Shelf", None);
            } else {
                this.exit_mini_player();
            }
            cx.notify();
        }))
        .into_any_element()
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

#[cfg(test)]
mod knob_tests {
    use super::{knob_turn, pointer_deg};

    #[test]
    fn knob_turns_relative_and_wraps() {
        assert_eq!(pointer_deg(0.0, -10.0), 0.0);
        assert!((pointer_deg(10.0, 0.0) - 90.0).abs() < 1e-4);
        let (_, v) = knob_turn(0.0, 50.0, 27.0); // +27° = +10%
        assert!((v - 60.0).abs() < 1e-3);
        let (_, v) = knob_turn(170.0, 50.0, -170.0); // crossing 6 o'clock is +20°, not -340°
        assert!((v - 50.0 - 20.0 * 100.0 / 270.0).abs() < 1e-3);
        assert_eq!(knob_turn(0.0, 99.0, 90.0).1, 100.0); // clamps
        assert_eq!(knob_turn(0.0, 1.0, -90.0).1, 0.0);
    }

    #[test]
    fn marquee_rests_then_glides_one_cycle() {
        use super::{MARQUEE_GAP, MARQUEE_PAUSE_SECS, MARQUEE_PT_PER_SEC, marquee_offset};
        assert_eq!(marquee_offset(5.0, 100.0, 200.0), 0.0); // fits: never moves
        assert_eq!(marquee_offset(1.0, 300.0, 200.0), 0.0); // still resting
        let x = marquee_offset(MARQUEE_PAUSE_SECS + 1.0, 300.0, 200.0);
        assert!((x - MARQUEE_PT_PER_SEC).abs() < 1e-3);
        let cycle_secs = MARQUEE_PAUSE_SECS + (300.0 + MARQUEE_GAP) / MARQUEE_PT_PER_SEC;
        assert!(marquee_offset(cycle_secs + 0.5, 300.0, 200.0) < 1e-3); // looped back to rest
    }

    #[test]
    fn spring_settles_on_target() {
        let (mut x, mut v) = (0.0, 0.0);
        for _ in 0..120 {
            (x, v) = super::spring_step(x, v, 80.0, 1.0 / 60.0);
        }
        assert!((x - 80.0).abs() < 0.1 && v.abs() < 1.0, "x={x} v={v}");
    }
}
