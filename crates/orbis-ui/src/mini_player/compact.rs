use super::stage::mini_icon_btn;
use super::state::MiniDrawer;
use super::widgets::render_mini_waveform;
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::output_picker::device_icon;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use orbis_types::{Track, format_clock};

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
