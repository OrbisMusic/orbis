use super::state;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};

pub(super) fn render_empty_state(
    filtered: bool,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    if filtered {
        return div()
            .w_full()
            .py(p.px(64.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(12.0))
            .child(icon_svg("clock-check", 28.0 * z, p.muted))
            .child(
                div()
                    .text_size(p.text(14.0))
                    .text_color(p.subtle)
                    .child(t(loc, "later.empty_filtered")),
            )
            .child(
                div()
                    .id("later-clear-filter-cta")
                    .h(p.px(34.0))
                    .px(p.px(16.0))
                    .rounded(p.r(999.0))
                    .bg(p.active_glass)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .text_size(p.text(12.6))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child(t(loc, "albums.clear_filters"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.listen_later_view.kind_filter = state::ListenLaterFilterKind::All;
                        this.listen_later_view.clear_filter();
                        cx.notify();
                    })),
            )
            .into_any_element();
    }

    div()
        .w_full()
        .py(p.px(76.0))
        .px(p.px(20.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .text_size(p.text(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(t(loc, "later.empty_title")),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(p.px(6.0))
                .child(
                    div()
                        .text_size(p.text(13.5))
                        .text_color(p.subtle)
                        .child(t(loc, "later.empty_prefix")),
                )
                .child(
                    div()
                        .size(p.px(22.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_svg("clock-check", 13.0 * z, p.accent)),
                )
                .child(
                    div()
                        .text_size(p.text(13.5))
                        .text_color(p.subtle)
                        .child(t(loc, "later.empty_suffix")),
                ),
        )
        .child(
            div()
                .mt(p.px(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("later-go-albums")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("disc-3", 14.0 * z, p.subtle))
                        .child(
                            div()
                                .text_size(p.text(12.6))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(t(loc, "nav.albums")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_albums();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("later-go-tracks")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("music-2", 14.0 * z, p.subtle))
                        .child(
                            div()
                                .text_size(p.text(12.6))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(t(loc, "nav.tracks")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_tracks();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
