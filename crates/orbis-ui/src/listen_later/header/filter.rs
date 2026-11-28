use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};

/// Inline filter box when active, otherwise a compact Filter button.
pub(super) fn render_filter_el(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let st = &app.listen_later_view;
    let filter_w = (app.layout.content_w - 220.0).clamp(140.0, 210.0);
    if st.filter_active || !st.filter.is_empty() {
        div()
            .id("later-filter-box")
            .w(p.px(filter_w))
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(if st.filter_active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .child(icon_svg(
                "search",
                13.0 * z,
                if st.filter_active { p.accent } else { p.muted },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(p.text(12.2))
                            .text_color(if st.filter.is_empty() { p.muted } else { p.ink })
                            .truncate()
                            .child(if st.filter.is_empty() {
                                t(loc, "later.filter_placeholder").to_string()
                            } else {
                                st.filter.clone()
                            }),
                    )
                    .when(st.filter_active, |el| {
                        el.child(
                            div()
                                .ml(p.px(1.0))
                                .w(p.px(1.5))
                                .h(p.px(13.0))
                                .bg(p.accent)
                                .flex_shrink_0(),
                        )
                    }),
            )
            .child(
                div()
                    .id("later-filter-clear")
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * z, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.listen_later_view.clear_filter();
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.listen_later_view.close_menus();
                this.listen_later_view.filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    } else {
        div()
            .id("later-filter-btn")
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .text_size(p.text(12.6))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5 * z, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.listen_later_view.close_menus();
                this.listen_later_view.filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    }
}
