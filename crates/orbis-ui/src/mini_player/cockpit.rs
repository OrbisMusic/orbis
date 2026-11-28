use super::widgets::render_cover_pulse;
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Rgba, StatefulInteractiveElement, Styled, div, point, prelude::*, px,
};
use orbis_types::Track;

pub(super) fn render_mini_cockpit(
    app: &OrbisApp,
    cur: &Track,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let is_live = app.is_playing();
    let is_light = app.session.color_mode.is_light();
    let liked = app.session.liked.contains(&cur.id);
    let cur_id_like = cur.id.clone();
    let snap = app.audio.meter_snapshot();
    let cover_shadow: Hsla = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: if is_light { 0.16 } else { 0.42 },
    }
    .into();
    let play_shadow: Hsla = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: if is_light { 0.16 } else { 0.30 },
    }
    .into();

    let ctrl_btn = |id: &'static str,
                    ico: &'static str,
                    sz: f32,
                    ico_sz: f32,
                    col: Rgba,
                    on_press: fn(&mut OrbisApp),
                    cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .size(p.px(sz))
            .rounded(p.r(999.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, ico_sz * z, col))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
    };

    div()
        .w_full()
        .flex_1()
        .min_h(px(0.0))
        .px(p.px(12.0))
        .pb(p.px(4.0))
        .flex()
        .items_center()
        .gap(p.px(11.0))
        .child(
            div()
                .id("mini-cute-cover")
                .relative()
                .size(p.px(50.0))
                .rounded(p.r(11.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.hairline)
                .overflow_hidden()
                .flex_shrink_0()
                .cursor_pointer()
                .shadow(vec![BoxShadow {
                    color: cover_shadow,
                    offset: point(px(0.0), p.px(4.0)),
                    blur_radius: p.px(12.0),
                    spread_radius: p.px(-2.0),
                }])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_play();
                    cx.notify();
                }))
                .child(render_cover_fill(
                    cur.cover_path.as_deref(),
                    &cur.id,
                    22.0 * z,
                    f32::from(p.r(11.0)),
                ))
                .child(corner_mask(f32::from(p.r(11.0)), p.card))
                .when(is_live, |el| {
                    el.child(
                        div()
                            .absolute()
                            .bottom(p.px(3.5))
                            .right(p.px(3.5))
                            .child(render_cover_pulse(snap, p)),
                    )
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(1.5))
                .child(
                    div()
                        .text_size(p.text(13.4))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(cur.title.clone()),
                )
                .child(
                    div()
                        .text_size(p.text(11.4))
                        .text_color(p.subtle)
                        .truncate()
                        .child(cur.artist.clone()),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(p.px(3.0))
                .child(ctrl_btn(
                    "mini-prev",
                    "prev-fill",
                    26.0,
                    12.5,
                    p.subtle,
                    |a| a.move_track(-1, false),
                    cx,
                ))
                .child(
                    div()
                        .id("mini-play-btn")
                        .size(p.px(34.0))
                        .rounded(p.r(999.0))
                        .bg(p.play_btn_bg)
                        .shadow(vec![BoxShadow {
                            color: play_shadow,
                            offset: point(px(0.0), p.px(3.0)),
                            blur_radius: p.px(10.0),
                            spread_radius: px(0.0),
                        }])
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.accent))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(play_pause_icon(
                            "mini-play-morph",
                            is_live,
                            15.5 * z,
                            p.play_btn_ink,
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_play();
                            cx.notify();
                        })),
                )
                .child(ctrl_btn(
                    "mini-next",
                    "next-fill",
                    26.0,
                    12.5,
                    p.subtle,
                    |a| a.move_track(1, false),
                    cx,
                ))
                .child(
                    div()
                        .id("mini-like-btn")
                        .ml(p.px(2.0))
                        .size(p.px(24.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg(
                            if liked { "heart-fill" } else { "heart" },
                            13.0 * z,
                            if liked { p.accent } else { p.muted },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_like(&cur_id_like);
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
