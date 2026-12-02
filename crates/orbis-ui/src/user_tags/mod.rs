mod cards;
mod detail;
mod new_modal;
mod ops;
#[cfg(test)]
mod oracle_tests;
pub mod state;

pub use new_modal::render_new_tag_body;
pub use state::UserTagsViewState;

use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use cards::{render_tag_card, render_tags_vault};
use detail::render_tag_detail;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use state::filter_and_sort_tags;

pub fn render_tags_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if let Some(sel_id) = app.user_tags_view.selected_tag_id.as_deref()
        && let Some(tag) = app.user_tags_view.tags.iter().find(|t| t.id == sel_id)
    {
        return render_tag_detail(app, tag, p, cx);
    }
    render_tags_grid(app, p, cx)
}

fn render_tags_grid(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.user_tags_view;
    let visible = filter_and_sort_tags(&st.tags, st.sort, &st.filter);
    let cols = app.layout.album_cols().clamp(2, 4);

    let body = if st.tags.is_empty() {
        div()
            .w_full()
            .py(p.px(72.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(p.px(280.0))
                    .p(p.px(28.0))
                    .rounded(p.r(14.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(p.px(14.0))
                    .child(icon_svg("tag-fill", 24.0 * p.m.zoom, p.ink))
                    .child(div().text_size(p.text(13.6)).text_color(p.subtle).child(t(loc, "mytags.empty_title")))
                    .child(
                        div()
                            .id("tag-empty-new")
                            .h(p.px(36.0))
                            .px(p.px(18.0))
                            .rounded(p.r(999.0))
                            .bg(p.primary_btn)
                            .text_color(p.primary_ink)
                            .flex()
                            .items_center()
                            .gap(p.px(6.0))
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.92))
                            .child(icon_svg("plus", 13.5 * p.m.zoom, p.primary_ink))
                            .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "mytags.new_tag")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_new_tag_modal();
                                this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                            })),
                    ),
            )
            .into_any_element()
    } else if visible.is_empty() {
        div()
            .w_full()
            .py(p.px(56.0))
            .flex()
            .justify_center()
            .child(div().text_size(p.text(13.5)).text_color(p.muted).child(t(loc, "mytags.empty_filtered")))
            .into_any_element()
    } else {
        let mut rows = Vec::new();
        for (r_idx, chunk) in visible.chunks(cols).enumerate() {
            let mut cards = Vec::with_capacity(cols);
            for (c_idx, tag) in chunk.iter().enumerate() {
                cards.push(render_tag_card(app, tag, r_idx, c_idx, p, cx));
            }
            for _ in chunk.len()..cols {
                cards.push(div().flex_1().min_w(p.px(0.0)).into_any_element());
            }
            rows.push(div().w_full().flex().gap(p.px(16.0)).children(cards).into_any_element());
        }
        div().w_full().flex().flex_col().gap(p.px(16.0)).children(rows).into_any_element()
    };

    let vault = render_tags_vault(app, p);
    let count_n = st.tags.len().to_string();
    div()
        .id("my-tags-page")
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(16.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .line_height(p.px(36.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "mytags.title")),
                        )
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                        .when(!st.tags.is_empty(), |el| {
                            el.child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(tf(
                                loc,
                                "mytags.count",
                                &[("n", &count_n)],
                            )))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap(p.px(8.0))
                        .child(render_filter_control(
                            app,
                            FilterControlSpec {
                                id_prefix: "tag",
                                placeholder_key: "tracks.filter_placeholder",
                                active: st.filter_active,
                                query: &st.filter,
                                on_activate: |a| a.user_tags_view.filter_active = true,
                                on_clear: |a| a.user_tags_view.clear_filter(),
                            },
                            p,
                            cx,
                        ))
                        .child(crate::view_controls::render_sort_select(
                            "tag-sort",
                            st.sort,
                            crate::user_tags::state::UserTagSort::toggle,
                            crate::user_tags::state::UserTagSort::label_key,
                            |a, v| a.user_tags_view.sort = v,
                            36.0,
                            app,
                            p,
                            cx,
                        ))
                        .child(
                            div()
                                .id("tag-new-btn")
                                .h(p.px(36.0))
                                .px(p.px(16.0))
                                .rounded(p.r(999.0))
                                .bg(p.primary_btn)
                                .text_color(p.primary_ink)
                                .flex()
                                .items_center()
                                .gap(p.px(6.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .child(icon_svg("plus", 14.0 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "mytags.new_tag")))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_new_tag_modal();
                                    this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                                })),
                        ),
                ),
        )
        .when_some(vault, |el, v| el.child(v))
        .child(body)
        .into_any_element()
}
