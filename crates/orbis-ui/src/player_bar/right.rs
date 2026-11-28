use crate::assets::icon_svg;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::*,
};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_right_cluster(
    app: &OrbisApp,
    p: Palette,
    has_lyrics: bool,
    hide_badge_text: bool,
    z: f32,
    mono: gpui::SharedString,
    tier_label: &'static str,
    cx: &mut Context<OrbisApp>,
) -> gpui::Div {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_end()
        .gap(p.px(8.0))
        .when(has_lyrics, |el| {
            let kar_on = app.karaoke_open;
            el.child(
                div()
                    .id("btn-player-karaoke")
                    .h(p.px(30.0))
                    .px(p.px(if hide_badge_text { 8.0 } else { 10.0 }))
                    .rounded(p.r(999.0))
                    .bg(if kar_on { p.active_glass } else { p.badge_bg })
                    .border(p.bw())
                    .border_color(if kar_on { p.accent } else { p.badge_border })
                    .flex()
                    .items_center()
                    .gap(p.px(5.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("mic-vocal", 13.5 * z, p.accent))
                    .when(!hide_badge_text, |el| {
                        el.child(
                            div()
                                .text_size(p.text(10.6))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child("KARAOKE"),
                        )
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_karaoke(cx);
                        cx.notify();
                    })),
            )
        })
        .child(
            div()
                .id("btn-player-queue")
                .size(p.px(31.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(if app.nav == ActiveNav::Queue {
                    p.active_glass
                } else {
                    gpui::rgba(0x00000000)
                })
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(
                    "list-music",
                    15.5 * z,
                    if app.nav == ActiveNav::Queue {
                        p.accent
                    } else {
                        p.subtle
                    },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.nav == ActiveNav::Queue {
                        this.go_home();
                    } else {
                        this.open_queue();
                    }
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("btn-fidelity-pill")
                .px(p.px(if hide_badge_text { 8.0 } else { 9.0 }))
                .py(p.px(4.5))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg("audio-lines", 12.5 * z, p.accent))
                .when(!hide_badge_text, |el| {
                    el.child(
                        div()
                            .font_family(mono)
                            .text_size(p.text(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child(tier_label),
                    )
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.modal = Some(ModalKind::FidelityLedger);
                    cx.notify();
                })),
        )
}
