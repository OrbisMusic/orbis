//! Right cluster of the player bar: queue shortcut, karaoke toggle and fidelity pill.
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

pub fn render_player_bar_right(
    app: &OrbisApp,
    has_lyrics: bool,
    clipped: bool,
    tier_label: &'static str,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let hide_badge_text = app.layout.player_hide_badge_text();
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_end()
        .gap(p.px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(2.0))
                .child(
                    div()
                        .id("btn-player-queue")
                        .icon_tip(t(app.session.locale, "nav.queue"), p)
                        .size(p.px(31.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(if app.nav == ActiveNav::Queue { p.active_glass } else { gpui::rgba(0x00000000) })
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("list-music", 15.5 * p.m.zoom, if app.nav == ActiveNav::Queue { p.accent } else { p.subtle }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.nav == ActiveNav::Queue {
                                this.go_home();
                            } else {
                                this.open_queue();
                            }
                            cx.notify();
                        })),
                )
                .when(has_lyrics, |el| {
                    let kar_on = app.karaoke_open;
                    el.child(
                        div()
                            .id("btn-player-karaoke")
                            .icon_tip(t(app.session.locale, "tip.karaoke"), p)
                            .size(p.px(31.0))
                            .rounded(p.r(999.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if kar_on { p.active_glass } else { gpui::rgba(0x00000000) })
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("mic-vocal", 15.5 * p.m.zoom, if kar_on { p.accent } else { p.subtle }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_karaoke(cx);
                                cx.notify();
                            })),
                    )
                })
                .when(crate::visualizer::VisualizerState::AVAILABLE && app.session.visualizer_enabled && !app.audio.is_remote(), |el| {
                    let on = app.visualizer.open;
                    el.child(
                        div()
                            .id("btn-player-visualizer")
                            .icon_tip(
                                match app.shortcut_chord("app.visualizer") {
                                    Some(c) => format!("{} {}", t(app.session.locale, "tip.visualizer"), crate::shortcuts::display(&c)),
                                    None => t(app.session.locale, "tip.visualizer").to_string(),
                                },
                                p,
                            )
                            .size(p.px(31.0))
                            .rounded(p.r(999.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if on { p.active_glass } else { gpui::rgba(0x00000000) })
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("aperture", 15.5 * p.m.zoom, if on { p.accent } else { p.subtle }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_visualizer();
                                cx.notify();
                            })),
                    )
                })
                .when(app.session.slots.player_spectrogram, |el| {
                    let cur_id = app.current_track().map(|t| t.id.clone());
                    let on = app.spectro_drawer.open && cur_id.is_some() && app.spectro_drawer.track_id == cur_id;
                    el.child(
                        div()
                            .id("btn-player-spectrogram")
                            .icon_tip(t(app.session.locale, "tip.spectrogram"), p)
                            .size(p.px(31.0))
                            .rounded(p.r(999.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if on { p.active_glass } else { gpui::rgba(0x00000000) })
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("activity", 15.5 * p.m.zoom, if on { p.accent } else { p.subtle }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(id) = &cur_id {
                                    this.open_spectrogram(id);
                                }
                                cx.notify();
                            })),
                    )
                }),
        )
        .child({
            let (p_bg, p_bd, p_fg) =
                if clipped { (gpui::rgba(0xef444424), gpui::rgba(0xef4444cc), gpui::rgba(0xf87171ff)) } else { (p.badge_bg, p.badge_border, p.accent) };
            div()
                .id("btn-fidelity-pill")
                .px(p.px(if hide_badge_text { 8.0 } else { 9.0 }))
                .py(p.px(4.5))
                .rounded(p.r(999.0))
                .bg(p_bg)
                .border(p.bw())
                .border_color(p_bd)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p_fg))
                .when(clipped, |el| el.child(div().size(p.px(6.0)).rounded(p.r(999.0)).bg(gpui::rgba(0xef4444ff))))
                .child(icon_svg("audio-lines", 12.5 * p.m.zoom, p_fg))
                .when(!hide_badge_text, |el| {
                    el.child(div().text_size(p.text(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(p_fg).child(if clipped { "CLIP" } else { tier_label }))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.modal = Some(ModalKind::FidelityLedger);
                    cx.notify();
                }))
        })
        .when(clipped, |el| {
            el.child(
                div()
                    .id("btn-clip-headroom")
                    .px(p.px(8.0))
                    .py(p.px(4.5))
                    .rounded(p.r(999.0))
                    .bg(gpui::rgba(0xef444424))
                    .border(p.bw())
                    .border_color(gpui::rgba(0xef4444cc))
                    .cursor_pointer()
                    .hover(|s| s.bg(gpui::rgba(0xef444444)))
                    .text_size(p.text(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgba(0xf87171ff))
                    .child("−3 dB")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.lower_headroom();
                        cx.notify();
                    })),
            )
        })
        .into_any_element()
}
