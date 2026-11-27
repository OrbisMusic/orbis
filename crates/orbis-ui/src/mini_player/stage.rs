use super::state::MiniDrawer;
use super::widgets::{render_micro_spectrum, render_mini_volume, render_mini_waveform};
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::output_picker::device_icon;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Rgba, StatefulInteractiveElement, Styled, div, point, prelude::*, px, rgba,
};
use orbis_types::{MeterTapSnapshot, RepeatMode, Track, format_clock};

fn mini_icon_btn(
    id: &'static str,
    ico: &'static str,
    size_px: f32,
    ico_px: f32,
    active: bool,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .size(px(size_px)).rounded(px(999.0)).flex_shrink_0()
        .bg(if active { p.active_glass } else { rgba(0x00000000) })
        .flex().items_center().justify_center().cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, ico_px, if active { p.accent } else { p.subtle }))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_stage_body(
    app: &OrbisApp,
    cur: &Track,
    tier_badge: &'static str,
    snap: MeterTapSnapshot,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let is_live = app.audio.is_playing();
    let is_light = app.session.color_mode.is_light();
    let liked = app.session.liked.contains(&cur.id);
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    let remaining = (cur.duration - app.session.elapsed).max(0.0);
    let eff_vol = if app.session.muted { 0 } else { app.session.volume };
    let cur_id_like = cur.id.clone();
    let subtitle = if cur.album.is_empty() { cur.artist.clone() } else { format!("{} · {}", cur.artist, cur.album) };
    let rate_khz = format!("{:.1}k", f64::from(app.audio.device_rate) / 1000.0);
    let queue_open = app.mini_player.drawer == MiniDrawer::Queue;
    let out_open = app.mini_player.drawer == MiniDrawer::Output;
    let (sh_hi, sh_lo): (Hsla, Hsla) = if is_light {
        (Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.16 }.into(), Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.08 }.into())
    } else {
        (Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.46 }.into(), Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.24 }.into())
    };
    let play_shadow: Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: if is_light { 0.18 } else { 0.34 } }.into();

    div()
        .w_full().flex_1().min_h(px(0.0)).px(px(24.0)).pb(px(12.0))
        .flex().flex_col().items_center()
        // Hero Album Sleeve (268x268) with precision bezel, live fidelity badge & micro spectrum
        .child(
            div()
                .id("mini-stage-cover")
                .relative().size(px(268.0)).rounded(px(15.0)).bg(p.card)
                .border_1().border_color(p.hairline).overflow_hidden().cursor_pointer()
                .shadow(vec![
                    BoxShadow { color: sh_hi, offset: point(px(0.0), px(14.0)), blur_radius: px(28.0), spread_radius: px(-4.0) },
                    BoxShadow { color: sh_lo, offset: point(px(0.0), px(4.0)), blur_radius: px(10.0), spread_radius: px(0.0) },
                ])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_play();
                    cx.notify();
                }))
                .child(render_cover_fill(cur.cover_path.as_deref(), &cur.id, 66.0, 14.0))
                .child(corner_mask(14.0, p.card))
                .child(
                    div()
                        .absolute().top(px(10.0)).right(px(10.0))
                        .px(px(7.5)).py(px(3.0)).rounded(px(999.0))
                        .bg(rgba(0x0b0b11aa)).border_1().border_color(rgba(0xffffff24))
                        .flex().items_center().gap(px(4.5))
                        .child(icon_svg("audio-lines", 10.5, p.accent))
                        .child(div().text_size(px(9.2)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(0xf4f3f7ee)).child(tier_badge)),
                )
                .child(div().absolute().bottom(px(10.0)).left(px(10.0)).child(render_micro_spectrum(snap, is_live, p))),
        )
        // Track Title + Artist/Album + Heart & Queue buttons
        .child(
            div()
                .w_full().mt(px(12.0)).flex().items_center().justify_between().gap(px(8.0))
                .child(
                    div().flex_1().min_w(px(0.0)).flex().flex_col()
                        .child(div().text_size(px(15.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(cur.title.clone()))
                        .child(div().mt(px(1.5)).text_size(px(12.0)).text_color(p.muted).truncate().child(subtitle)),
                )
                .child(
                    div().flex_shrink_0().flex().items_center().gap(px(2.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .id("mini-like-btn")
                                .size(px(30.0)).rounded(px(999.0))
                                .flex().items_center().justify_center().cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.5, if liked { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_like(&cur_id_like);
                                    cx.notify();
                                })),
                        )
                        .child(mini_icon_btn("mini-queue-btn", "list-music", 30.0, 15.0, queue_open, p, |a| a.toggle_mini_drawer(MiniDrawer::Queue), cx)),
                ),
        )
        // Waveform Scrubber + Elapsed / Remaining Clocks
        .child(
            div().w_full().mt(px(9.0)).flex().flex_col().gap(px(3.0))
                .child(render_mini_waveform(cur.wave.clone(), progress, 64, 24.0, p, cx))
                .child(
                    div().w_full().flex().items_center().justify_between()
                        .child(div().text_size(px(10.2)).text_color(p.muted).child(format_clock(app.session.elapsed)))
                        .child(div().text_size(px(10.2)).text_color(p.muted).child(format!("-{}", format_clock(remaining)))),
                ),
        )
        // Tactile 5-Control Transport Deck
        .child(
            div().w_full().mt(px(6.0)).px(px(6.0)).flex().items_center().justify_between()
                .child(mini_icon_btn("mini-shuffle", "shuffle", 28.0, 14.0, app.session.shuffle, p, OrbisApp::toggle_shuffle, cx))
                .child(mini_icon_btn("mini-prev", "prev-fill", 34.0, 16.0, false, p, |a| a.move_track(-1, false), cx))
                .child(
                    div()
                        .id("mini-play-btn")
                        .size(px(44.0)).rounded(px(999.0)).bg(p.play_btn_bg)
                        .shadow(vec![BoxShadow { color: play_shadow, offset: point(px(0.0), px(4.0)), blur_radius: px(12.0), spread_radius: px(0.0) }])
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.accent))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(play_pause_icon("mini-play-morph", is_live, 20.5, p.play_btn_ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_play();
                            cx.notify();
                        })),
                )
                .child(mini_icon_btn("mini-next", "next-fill", 34.0, 16.0, false, p, |a| a.move_track(1, false), cx))
                .child(mini_icon_btn(
                    "mini-repeat",
                    if app.session.repeat == RepeatMode::One { "repeat-1" } else { "repeat" },
                    28.0,
                    14.0,
                    app.session.repeat != RepeatMode::Off,
                    p,
                    |a| {
                        a.session.repeat = a.session.repeat.next();
                        let lbl = a.session.repeat.label();
                        a.persist();
                        a.notify_toast(lbl);
                    },
                    cx,
                )),
        )
        // Utility Footer: Volume Slider + Live CoreAudio Output Switcher Pill
        .child(
            div().w_full().mt(px(8.0)).flex().items_center().gap(px(10.0))
                .child(render_mini_volume(eff_vol, p, cx))
                .child(
                    div()
                        .id("mini-output-pill")
                        .h(px(24.0)).px(px(8.0)).rounded(px(999.0)).flex_shrink_0()
                        .bg(if out_open { p.active_glass } else { p.card_glass })
                        .border_1().border_color(if out_open { p.accent } else { p.hairline })
                        .flex().items_center().gap(px(4.5)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.badge_border))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg(device_icon(&app.audio.device_name), 12.0, if out_open { p.accent } else { p.subtle }))
                        .child(div().text_size(px(10.0)).font_weight(FontWeight::MEDIUM).text_color(if out_open { p.accent } else { p.subtle }).child(rate_khz))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mini_drawer(MiniDrawer::Output);
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

pub fn render_compact_body(app: &OrbisApp, cur: &Track, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let is_live = app.audio.is_playing();
    let liked = app.session.liked.contains(&cur.id);
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    let eff_vol = if app.session.muted { 0 } else { app.session.volume };
    let cur_id_like = cur.id.clone();
    let queue_open = app.mini_player.drawer == MiniDrawer::Queue;
    let out_open = app.mini_player.drawer == MiniDrawer::Output;

    div()
        .w_full().flex_1().min_h(px(0.0)).px(px(14.0)).pb(px(10.0))
        .flex().flex_col().justify_between().gap(px(6.0))
        .child(
            div().w_full().flex().items_center().gap(px(11.0))
                .child(
                    div()
                        .id("mini-compact-cover")
                        .relative().size(px(58.0)).rounded(px(10.0)).bg(p.card)
                        .border_1().border_color(p.hairline).overflow_hidden().flex_shrink_0().cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_play();
                            cx.notify();
                        }))
                        .child(render_cover_fill(cur.cover_path.as_deref(), &cur.id, 26.0, 10.0))
                        .child(corner_mask(10.0, p.card)),
                )
                .child(
                    div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(4.0))
                        .child(
                            div().w_full().flex().items_center().justify_between().gap(px(6.0))
                                .child(
                                    div().flex_1().min_w(px(0.0)).flex().flex_col()
                                        .child(div().text_size(px(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(cur.title.clone()))
                                        .child(div().text_size(px(11.0)).text_color(p.muted).truncate().child(cur.artist.clone())),
                                )
                                .child(
                                    div()
                                        .id("mini-c-like")
                                        .size(px(24.0)).rounded(px(999.0)).flex_shrink_0()
                                        .flex().items_center().justify_center().cursor_pointer()
                                        .hover(|s| s.bg(p.active_glass))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 13.5, if liked { p.accent } else { p.subtle }))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_like(&cur_id_like);
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div().w_full().flex().items_center().justify_between()
                                .child(
                                    div().flex().items_center().gap(px(5.0))
                                        .child(mini_icon_btn("mini-c-prev", "prev-fill", 25.0, 13.0, false, p, |a| a.move_track(-1, false), cx))
                                        .child(
                                            div()
                                                .id("mini-c-play")
                                                .size(px(29.0)).rounded(px(999.0)).bg(p.play_btn_bg)
                                                .flex().items_center().justify_center().cursor_pointer()
                                                .hover(|s| s.bg(p.accent))
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                                .child(play_pause_icon("mini-c-morph", is_live, 14.5, p.play_btn_ink))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_play();
                                                    cx.notify();
                                                })),
                                        )
                                        .child(mini_icon_btn("mini-c-next", "next-fill", 25.0, 13.0, false, p, |a| a.move_track(1, false), cx)),
                                )
                                .child(
                                    div().flex().items_center().gap(px(3.0))
                                        .child(mini_icon_btn("mini-c-mute", if eff_vol == 0 { "volume-x" } else { "volume-2" }, 24.0, 13.0, eff_vol == 0, p, OrbisApp::toggle_mute, cx))
                                        .child(mini_icon_btn("mini-c-out", device_icon(&app.audio.device_name), 24.0, 13.0, out_open, p, |a| a.toggle_mini_drawer(MiniDrawer::Output), cx))
                                        .child(mini_icon_btn("mini-c-queue", "list-music", 24.0, 13.0, queue_open, p, |a| a.toggle_mini_drawer(MiniDrawer::Queue), cx)),
                                ),
                        ),
                ),
        )
        .child(
            div().w_full().flex().items_center().gap(px(8.0))
                .child(div().flex_shrink_0().text_size(px(9.8)).text_color(p.muted).child(format_clock(app.session.elapsed)))
                .child(render_mini_waveform(cur.wave.clone(), progress, 68, 18.0, p, cx))
                .child(div().flex_shrink_0().text_size(px(9.8)).text_color(p.muted).child(format_clock(cur.duration))),
        )
        .into_any_element()
}
