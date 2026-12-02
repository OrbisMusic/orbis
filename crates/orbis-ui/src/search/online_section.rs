use super::release_drawer::render_release_drawer;
use super::row::render_online_row;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgb,
};
use orbis_catalog::{OnlineItem, ProviderStatus};

pub fn render_online_section(app: &OrbisApp, items: &[&OnlineItem], secs: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.search_view;
    let count_s = items.len().to_string();

    let failed_chips: Vec<AnyElement> = st
        .provider_statuses
        .iter()
        .filter_map(|(src, status)| match status {
            ProviderStatus::Error(_) => Some(
                div()
                    .px(p.px(8.0))
                    .py(p.px(2.5))
                    .rounded(p.r(999.0))
                    .bg(Rgba { r: 0.94, g: 0.45, b: 0.25, a: 0.14 })
                    .border(p.bw())
                    .border_color(rgb(0xf59e0b))
                    .flex()
                    .items_center()
                    .gap(p.px(4.0))
                    .child(icon_svg("wifi-off", 11.0 * p.m.zoom, rgb(0xf59e0b)))
                    .child(div().text_size(p.text(10.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(0xf59e0b)).child(tf(
                        loc,
                        "search.provider_unavailable",
                        &[("src", src.badge())],
                    )))
                    .into_any_element(),
            ),
            _ => None,
        })
        .collect();

    let hdr = div()
        .mb(p.px(12.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(icon_svg("cloud", 14.5 * p.m.zoom, p.accent))
                .child(
                    div().text_size(p.text(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "search.section_online").to_uppercase()),
                )
                .child(
                    div()
                        .px(p.px(7.0))
                        .py(p.px(1.5))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .text_size(p.text(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(count_s),
                ),
        )
        .when(!failed_chips.is_empty(), |el| el.child(div().flex().flex_wrap().gap(p.px(6.0)).children(failed_chips)));

    if st.online_loading && items.is_empty() {
        let skeletons: Vec<AnyElement> = (0..4)
            .map(|i| {
                div()
                    .id(SharedString::from(format!("on-skel-{i}")))
                    .w_full()
                    .h(p.px(74.0))
                    .px(p.px(14.0))
                    .rounded(p.r(12.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(12.0))
                    .child(div().size(p.px(50.0)).rounded(p.r(9.0)).bg(p.edge).opacity(0.45))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(p.px(8.0))
                            .child(div().w(p.px(220.0)).h(p.px(11.0)).rounded(p.r(6.0)).bg(p.edge).opacity(0.55))
                            .child(div().w(p.px(150.0)).h(p.px(9.0)).rounded(p.r(5.0)).bg(p.edge).opacity(0.35)),
                    )
                    .into_any_element()
            })
            .collect();
        return div().w_full().mb(p.px(32.0)).flex().flex_col().child(hdr).child(div().flex().flex_col().gap(p.px(8.0)).children(skeletons)).into_any_element();
    }

    if items.is_empty() {
        return div()
            .w_full()
            .mb(p.px(32.0))
            .flex()
            .flex_col()
            .child(hdr)
            .child(
                div()
                    .w_full()
                    .px(p.px(16.0))
                    .py(p.px(22.0))
                    .rounded(p.r(12.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(p.px(10.0))
                    .child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "search.online_empty")))
                    .when(st.lossless_only, |el| {
                        el.child(
                            div()
                                .id("search-clear-lossless")
                                .h(p.px(28.0))
                                .px(p.px(12.0))
                                .rounded(p.r(999.0))
                                .bg(p.badge_bg)
                                .border(p.bw())
                                .border_color(p.badge_border)
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| s.border_color(p.accent))
                                .text_size(p.text(11.6))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.accent)
                                .child(t(loc, "search.show_all_formats"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.search_view.lossless_only = false;
                                    this.on_search_query_changed(true, cx);
                                    this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                                })),
                        )
                    }),
            )
            .into_any_element();
    }

    let mut rows: Vec<AnyElement> = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let mut group = div().w_full().flex().flex_col().child(render_online_row(app, idx, item, secs, p, cx));
        if let Some(ia_id) = item.ia_identifier.as_deref()
            && let Some(exp_state) = st.expanded_releases.get(ia_id)
        {
            group = group.child(render_release_drawer(app, idx, item, ia_id, exp_state, secs, p, cx));
        }
        rows.push(group.into_any_element());
    }

    div().w_full().mb(p.px(36.0)).flex().flex_col().child(hdr).child(div().w_full().flex().flex_col().gap(p.px(8.0)).children(rows)).into_any_element()
}
