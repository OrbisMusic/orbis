use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};

pub(super) fn render_empty_vault(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    div()
        .w_full()
        .mt(p.px(12.0))
        .py(p.px(56.0))
        .px(p.px(24.0))
        .rounded(p.r(16.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(p.px(12.0))
        .child(
            div()
                .size(p.px(58.0))
                .rounded(p.r(16.0))
                .bg(p.active_glass)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("heart", 26.0 * z, p.accent)),
        )
        .child(
            div()
                .text_size(p.text(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(t(loc, "favs.empty_title")),
        )
        .child(
            div()
                .max_w(p.px(420.0))
                .text_size(p.text(13.2))
                .text_color(p.muted)
                .child(t(loc, "modal.favorites_empty")),
        )
        .child(
            div()
                .mt(p.px(6.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("favs-empty-tracks")
                        .h(p.px(36.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .child(icon_svg("music-2", 14.0 * z, p.primary_ink))
                        .child(
                            div()
                                .text_size(p.text(12.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(loc, "favs.browse_tracks")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_tracks();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("favs-empty-albums")
                        .h(p.px(36.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .child(icon_svg("disc-3", 14.0 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(12.8))
                                .text_color(p.ink)
                                .child(t(loc, "favs.browse_albums")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_albums();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

pub(super) fn render_empty_filtered(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full()
        .py(p.px(44.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(p.px(10.0))
        .child(
            div()
                .text_size(p.text(14.0))
                .text_color(p.muted)
                .child(t(loc, "favs.empty_filtered")),
        )
        .child(
            div()
                .id("favs-empty-clear")
                .h(p.px(30.0))
                .px(p.px(12.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(p.text(12.2))
                .text_color(p.ink)
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(t(loc, "albums.clear_filters"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.favorites_view.clear_filter();
                    cx.notify();
                })),
        )
        .into_any_element()
}

pub(super) fn render_empty_tab(
    app: &OrbisApp,
    key: &'static str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full()
        .py(p.px(44.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(p.px(10.0))
        .child(
            div()
                .text_size(p.text(13.8))
                .text_color(p.muted)
                .child(t(loc, key)),
        )
        .child(
            div()
                .id("favs-tab-explore")
                .h(p.px(30.0))
                .px(p.px(12.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(p.text(12.2))
                .text_color(p.ink)
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(t(loc, "favs.explore_home"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go_home();
                    cx.notify();
                })),
        )
        .into_any_element()
}
