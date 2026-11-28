use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Rgba, StatefulInteractiveElement, Styled, div, point,
};

use super::row::{render_anchor_row, render_device_row};
use super::*;

pub fn render_output_picker(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let (t_anim, open) = (app.output_picker.progress, app.output_picker.open);
    let expanded = t_anim > 0.002;
    let rest_bg = if app.session.slots.sidebar_blur {
        p.card_glass
    } else {
        p.card
    };
    let card_w = (app.layout.sidebar_w - 28.0).max(160.0);
    let devices = &app.output_picker.devices;
    let visible = devices.len().clamp(1, MAX_VISIBLE_ROWS);
    let tray_h = HEADER_H
        + visible as f32 * ROW_H
        + visible.saturating_sub(1) as f32 * ROW_GAP
        + TRAY_PAD_Y
        + 1.0;
    let content_alpha = ((t_anim - 0.14) / 0.86).clamp(0.0, 1.0);

    let anchor_row = render_anchor_row(app, p, cx, expanded, content_alpha);

    let mut card = div()
        .id("output-morph-card")
        .absolute()
        .left(p.px(14.0))
        .bottom(p.px(app.layout.player_h + 14.0))
        .w(p.px(card_w))
        .rounded(p.r(12.0 + 2.0 * t_anim))
        .overflow_hidden()
        .bg(lerp_rgba(rest_bg, p.modal, t_anim))
        .border(p.bw())
        .border_color(lerp_rgba(p.edge, p.badge_border, t_anim))
        .flex()
        .flex_col()
        .when(!expanded, |el| {
            el.hover(|s| s.bg(p.active_glass).border_color(p.accent))
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    if expanded {
        let rows: Vec<_> = devices
            .iter()
            .enumerate()
            .map(|(i, d)| {
                render_device_row(
                    i,
                    d,
                    d.name.eq_ignore_ascii_case(&app.audio.device_name),
                    p,
                    cx,
                )
            })
            .collect();
        let tray = div()
            .w_full()
            .h(p.px(tray_h * t_anim))
            .overflow_hidden()
            .flex()
            .flex_col()
            .justify_end()
            .child(
                div()
                    .w_full()
                    .h(p.px(tray_h))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .opacity(content_alpha)
                    .pt(p.px((1.0 - t_anim) * 8.0))
                    .child(
                        div()
                            .h(p.px(HEADER_H))
                            .px(p.px(12.0))
                            .pt(p.px(4.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(p.text(10.2))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.muted)
                                    .child(t(loc, "nav.audio_output").to_uppercase()),
                            )
                            .child(
                                div()
                                    .px(p.px(5.5))
                                    .py(p.px(1.0))
                                    .rounded(p.r(999.0))
                                    .bg(p.badge_bg)
                                    .text_size(p.text(9.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .child(devices.len().to_string()),
                            ),
                    )
                    .child(
                        div()
                            .id("output-device-list")
                            .flex_1()
                            .min_h(p.px(0.0))
                            .overflow_y_scroll()
                            .px(p.px(7.0))
                            .py(p.px(5.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(ROW_GAP))
                            .children(rows),
                    )
                    .child(div().mx(p.px(11.0)).h(p.px(1.0)).bg(p.row_border)),
            );
        let shadow_hi: Hsla = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.34 * t_anim,
        }
        .into();
        let shadow_lo: Hsla = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.16 * t_anim,
        }
        .into();
        card = card
            .shadow(vec![
                BoxShadow {
                    color: shadow_hi,
                    offset: point(p.px(0.0), p.px(-8.0 * t_anim)),
                    blur_radius: p.px(24.0 * t_anim),
                    spread_radius: p.px(-2.0),
                },
                BoxShadow {
                    color: shadow_lo,
                    offset: point(p.px(0.0), p.px(2.0)),
                    blur_radius: p.px(8.0 * t_anim),
                    spread_radius: p.px(0.0),
                },
            ])
            .child(tray);
    }
    card = card.child(anchor_row);

    if open {
        div()
            .id("output-picker-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_output_picker();
                    cx.notify();
                }),
            )
            .child(card)
            .into_any_element()
    } else {
        card.into_any_element()
    }
}
