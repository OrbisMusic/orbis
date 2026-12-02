mod detail;
mod ops;
pub mod state;

pub use state::UserTagsViewState;

use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use detail::render_tag_detail;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};
use state::{TAG_SWATCHES, filter_and_sort_tags};
use std::collections::HashSet;

pub fn render_tags_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    if let Some(sel_id) = app.user_tags_view.selected_tag_id.as_deref()
        && let Some(tag) = app.user_tags_view.tags.iter().find(|t| t.id == sel_id)
    {
        return render_tag_detail(app, tag, p, cx);
    }
    render_tags_grid(app, p, cx)
}

fn render_tags_grid(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.user_tags_view;
    let visible = filter_and_sort_tags(&st.tags, st.sort, &st.filter);
    let cols = app.layout.album_cols().clamp(2, 4);
    // First distinct covers among a tag's tracks; drives both the vault mosaic and each card's strip.
    let covers_of = |ids: &mut dyn Iterator<Item = &String>, max: usize| {
        let mut seen = HashSet::new();
        ids.filter_map(|id| app.track_by_id(id))
            .filter(|tr| seen.insert(tr.cover_path.as_ref().map(|c| c.to_string_lossy().into_owned()).unwrap_or_else(|| tr.id.clone())))
            .take(max)
            .collect::<Vec<_>>()
    };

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
                                cx.notify();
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
                let (tid_open, tid_play) = (tag.id.clone(), tag.id.clone());
                let tr_n = tag.track_ids.len().to_string();
                let color = rgb(tag.color_hex);
                let covers = covers_of(&mut tag.track_ids.iter(), 4);
                let art = if covers.is_empty() {
                    div()
                        .size_full()
                        .bg(linear_gradient(135.0, linear_color_stop(Rgba { a: 0.30, ..color }, 0.0), linear_color_stop(Rgba { a: 0.08, ..color }, 1.0)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_svg("tag-fill", 40.0 * p.m.zoom, Rgba { a: 0.55, ..color }))
                } else {
                    div().size_full().flex().children(covers.iter().map(|tr| div().flex_1().h_full().child(render_track_cover(tr, p.r(0.0)))))
                };
                cards.push(
                    div()
                        .id(SharedString::from(format!("utag-card-{r_idx}-{c_idx}")))
                        .group("utag-card")
                        .flex_1()
                        .min_w(p.px(0.0))
                        .rounded(p.r(12.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .flex_col()
                        .cursor_pointer()
                        .hover(|s| s.border_color(color).shadow_md())
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(p.px(118.0))
                                .overflow_hidden()
                                .child(art)
                                // Tag colour washes up from the bottom so every card reads as its tag at a glance.
                                .child(div().absolute().inset_0().bg(linear_gradient(
                                    180.0,
                                    linear_color_stop(Rgba { a: 0.0, ..color }, 0.35),
                                    linear_color_stop(Rgba { a: 0.75, ..color }, 1.0),
                                )))
                                .child(div().absolute().left_0().right_0().bottom_0().h(p.px(4.0)).bg(color))
                                .when(!tag.track_ids.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .id(SharedString::from(format!("utag-cplay-{r_idx}-{c_idx}")))
                                            .icon_tip(t(loc, "hero.play"), p)
                                            .absolute()
                                            .right(p.px(10.0))
                                            .bottom(p.px(12.0))
                                            .size(p.px(36.0))
                                            .rounded(p.r(999.0))
                                            .bg(p.accent)
                                            .shadow_md()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .opacity(0.0)
                                            .group_hover("utag-card", |s| s.opacity(1.0))
                                            .hover(|s| s.opacity(0.9))
                                            .child(icon_svg("play-fill", 13.0 * p.m.zoom, p.primary_ink))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.play_user_tag(&tid_play, false);
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .px(p.px(14.0))
                                .py(p.px(12.0))
                                .flex()
                                .items_center()
                                .gap(p.px(10.0))
                                .child(
                                    div().size(p.px(30.0)).rounded(p.r(8.0)).bg(color).flex_shrink_0().flex().items_center().justify_center().child(icon_svg(
                                        "tag-fill",
                                        14.0 * p.m.zoom,
                                        rgba(0xffffffea),
                                    )),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(p.px(0.0))
                                        .flex()
                                        .flex_col()
                                        .gap(p.px(1.0))
                                        .child(
                                            div()
                                                .text_size(p.text(14.2))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.ink)
                                                .truncate()
                                                .child(tag.name.clone()),
                                        )
                                        .child(div().text_size(p.text(11.8)).text_color(p.muted).child(tf(loc, "modal.tracks_count", &[("n", &tr_n)]))),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.user_tags_view.selected_tag_id = Some(tid_open.clone());
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
            for _ in chunk.len()..cols {
                cards.push(div().flex_1().min_w(p.px(0.0)).into_any_element());
            }
            rows.push(div().w_full().flex().gap(p.px(16.0)).children(cards).into_any_element());
        }
        div().w_full().flex().flex_col().gap(p.px(16.0)).children(rows).into_any_element()
    };

    // Vault card, same shape as the Favorites / Listen Later summary.
    let vault = (!st.tags.is_empty()).then(|| {
        let tagged = st.tags.iter().map(|t| t.track_ids.len()).sum::<usize>().to_string();
        let covers = covers_of(&mut st.tags.iter().flat_map(|t| t.track_ids.iter()), 4);
        let mosaic = if covers.len() >= 4 {
            let cell =
                |tr: &orbis_types::Track| div().size(p.px(39.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas).child(render_track_cover(tr, p.r(6.0)));
            div()
                .size(p.px(82.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .child(div().flex().gap(p.px(4.0)).child(cell(covers[0])).child(cell(covers[1])))
                .child(div().flex().gap(p.px(4.0)).child(cell(covers[2])).child(cell(covers[3])))
        } else if let Some(first) = covers.first() {
            div().size(p.px(82.0)).rounded(p.r(11.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_track_cover(first, p.r(11.0)))
        } else {
            div()
                .size(p.px(82.0))
                .rounded(p.r(11.0))
                .bg(p.active_glass)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("tag-fill", 30.0 * p.m.zoom, p.accent))
        };
        let chips = st.tags.iter().take(6).map(|tag| {
            div()
                .px(p.px(8.0))
                .py(p.px(2.5))
                .rounded(p.r(999.0))
                .bg(Rgba { a: 0.14, ..rgb(tag.color_hex) })
                .border(p.bw())
                .border_color(Rgba { a: 0.35, ..rgb(tag.color_hex) })
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .child(div().size(p.px(7.0)).rounded(p.r(999.0)).bg(rgb(tag.color_hex)))
                .child(div().text_size(p.text(10.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(tag.name.clone()))
        });
        div()
            .w_full()
            .mb(p.px(18.0))
            .p(p.px(16.0))
            .rounded(p.r(14.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(16.0))
            .child(mosaic)
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t(loc, "mytags.vault_title")))
                    .child(div().text_size(p.text(12.6)).text_color(p.subtle).truncate().child(tf(loc, "mytags.vault_sub", &[("n", &tagged)])))
                    .child(div().flex().flex_wrap().items_center().gap(p.px(6.0)).children(chips)),
            )
    });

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
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .when_some(vault, |el, v| el.child(v))
        .child(body)
        .into_any_element()
}

pub fn render_new_tag_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let st = &app.user_tags_view;
    let mut swatches = Vec::with_capacity(TAG_SWATCHES.len());
    for (idx, &hex) in TAG_SWATCHES.iter().enumerate() {
        let active = st.draft_color_idx % TAG_SWATCHES.len() == idx;
        swatches.push(
            div()
                .id(SharedString::from(format!("tag-swatch-{idx}")))
                .size(p.px(24.0))
                .rounded(p.r(999.0))
                .bg(rgb(hex))
                .cursor_pointer()
                .border_2()
                .border_color(if active { p.ink } else { rgba(0x00000000) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.user_tags_view.draft_color_idx = idx;
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .w_full()
                .px(p.px(12.0))
                .py(p.px(10.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.accent)
                .text_size(p.text(14.0))
                .flex()
                .child(crate::text_field::field_text(&st.draft_name, t(loc, "mytags.name_placeholder"), true, 16.0, p)),
        )
        .child(div().flex().items_center().gap(p.px(8.0)).children(swatches))
        .child(
            div()
                .id("tag-create-ok")
                .w(p.px(156.0))
                .h(p.px(38.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(p.text(13.2))
                .child(t(loc, "mytags.create_btn"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.create_user_tag_from_draft();
                    cx.notify();
                })),
        )
        .into_any_element();
    (t(loc, "mytags.new_tag").into(), body)
}
