mod detail;
mod ops;
pub mod state;

pub use state::UserTagsViewState;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use detail::render_tag_detail;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgb, rgba,
};
use state::{TAG_SWATCHES, filter_and_sort_tags};

pub fn render_tags_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    if let Some(sel_id) = app.user_tags_view.selected_tag_id.as_deref()
        && let Some(tag) = app.session.user_tags.iter().find(|t| t.id == sel_id)
    {
        return render_tag_detail(app, tag, p, cx);
    }
    render_tags_grid(app, p, cx)
}

fn render_tags_grid(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.user_tags_view;
    let visible = filter_and_sort_tags(&app.session.user_tags, st.sort, &st.filter);
    let cols = app.layout.album_cols().clamp(2, 4);

    let creator = st.creating.then(|| {
        let mut swatches = Vec::with_capacity(TAG_SWATCHES.len());
        for (idx, &hex) in TAG_SWATCHES.iter().enumerate() {
            let active = st.draft_color_idx % TAG_SWATCHES.len() == idx;
            swatches.push(
                div()
                    .id(SharedString::from(format!("tag-swatch-{idx}")))
                    .size(px(22.0)).rounded(px(999.0)).bg(rgb(hex)).cursor_pointer()
                    .border_2().border_color(if active { p.ink } else { rgba(0x00000000) })
                    .on_click(cx.listener(move |this, _, _, cx| { this.user_tags_view.draft_color_idx = idx; cx.notify(); }))
                    .into_any_element(),
            );
        }
        div()
            .w_full().mb(px(16.0)).p(px(16.0)).rounded(px(12.0)).bg(p.card).border_1().border_color(p.edge)
            .flex().flex_wrap().items_center().gap(px(12.0))
            .child(
                div().flex_1().min_w(px(200.0)).h(px(34.0)).px(px(11.0)).rounded(px(8.0))
                    .bg(p.canvas).border_1().border_color(p.accent).flex().items_center().overflow_hidden()
                    .child(div().text_size(px(12.8)).text_color(if st.draft_name.is_empty() { p.muted } else { p.ink }).truncate().child(if st.draft_name.is_empty() { t(loc, "mytags.name_placeholder").to_string() } else { st.draft_name.clone() }))
                    .child(div().ml(px(1.5)).w(px(1.5)).h(px(14.0)).bg(p.accent).flex_shrink_0()),
            )
            .child(div().flex().items_center().gap(px(6.0)).children(swatches))
            .child(
                div().id("tag-create-ok").h(px(32.0)).px(px(15.0)).rounded(px(999.0))
                    .bg(p.primary_btn).text_color(p.primary_ink).flex().items_center().cursor_pointer()
                    .text_size(px(12.4)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "mytags.create_btn"))
                    .on_click(cx.listener(|this, _, _, cx| { this.create_user_tag_from_draft(); cx.notify(); })),
            )
            .child(
                div().id("tag-create-cancel").h(px(32.0)).px(px(12.0)).rounded(px(999.0))
                    .border_1().border_color(p.edge).flex().items_center().cursor_pointer()
                    .text_size(px(12.4)).text_color(p.subtle).child(t(loc, "common.cancel"))
                    .on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.close_creator(); cx.notify(); })),
            )
    });

    let body = if app.session.user_tags.is_empty() {
        div()
            .w_full().py(px(72.0)).flex().justify_center()
            .child(
                div().w(px(280.0)).p(px(28.0)).rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge)
                    .flex().flex_col().items_center().gap(px(14.0))
                    .child(icon_svg("tag-fill", 24.0, p.ink))
                    .child(div().text_size(px(13.6)).text_color(p.subtle).child(t(loc, "mytags.empty_title")))
                    .child(
                        div().id("tag-empty-new").h(px(36.0)).px(px(18.0)).rounded(px(999.0))
                            .bg(p.primary_btn).text_color(p.primary_ink).flex().items_center().gap(px(6.0))
                            .cursor_pointer().hover(|s| s.opacity(0.92))
                            .child(icon_svg("plus", 13.5, p.primary_ink))
                            .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "mytags.new_tag")))
                            .on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.filter_active = false; this.user_tags_view.creating = true; cx.notify(); })),
                    ),
            )
            .into_any_element()
    } else if visible.is_empty() {
        div().w_full().py(px(56.0)).flex().justify_center()
            .child(div().text_size(px(13.5)).text_color(p.muted).child(t(loc, "mytags.empty_filtered")))
            .into_any_element()
    } else {
        let mut rows = Vec::new();
        for (r_idx, chunk) in visible.chunks(cols).enumerate() {
            let mut cards = Vec::with_capacity(cols);
            for (c_idx, tag) in chunk.iter().enumerate() {
                let (tid_open, tid_play) = (tag.id.clone(), tag.id.clone());
                let tr_n = tag.track_ids.len().to_string();
                cards.push(
                    div()
                        .id(SharedString::from(format!("utag-card-{r_idx}-{c_idx}")))
                        .flex_1().min_w(px(0.0)).p(px(16.0)).rounded(px(12.0))
                        .bg(p.card).border_1().border_color(p.edge)
                        .flex().items_center().gap(px(12.0)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(
                            div().size(px(44.0)).rounded(px(10.0)).bg(rgb(tag.color_hex)).flex_shrink_0()
                                .flex().items_center().justify_center()
                                .child(icon_svg("tag-fill", 19.0, rgba(0xffffffea))),
                        )
                        .child(
                            div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0))
                                .child(div().text_size(px(14.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tag.name.clone()))
                                .child(div().text_size(px(12.0)).text_color(p.muted).child(tf(loc, "modal.tracks_count", &[("n", &tr_n)]))),
                        )
                        .when(!tag.track_ids.is_empty(), |el| {
                            el.child(
                                div().id(SharedString::from(format!("utag-cplay-{r_idx}-{c_idx}")))
                                    .size(px(30.0)).rounded(px(999.0)).bg(p.active_glass)
                                    .flex().items_center().justify_center().cursor_pointer().hover(|s| s.opacity(0.85))
                                    .child(icon_svg("play-fill", 11.5, p.accent))
                                    .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.play_user_tag(&tid_play, false); cx.notify(); })),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| { this.user_tags_view.selected_tag_id = Some(tid_open.clone()); cx.notify(); }))
                        .into_any_element(),
                );
            }
            for _ in chunk.len()..cols {
                cards.push(div().flex_1().min_w(px(0.0)).into_any_element());
            }
            rows.push(div().w_full().flex().gap(px(14.0)).children(cards).into_any_element());
        }
        div().w_full().flex().flex_col().gap(px(14.0)).children(rows).into_any_element()
    };

    div()
        .id("my-tags-page").w_full().pb(px(40.0)).flex().flex_col()
        .child(
            div().mt(px(42.0)).pt(px(8.0)).mb(px(18.0)).flex().flex_col().gap(px(12.0))
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "mytags.title")))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(
                    div().flex().flex_wrap().items_center().justify_between().gap(px(12.0))
                        .child(
                            div().flex().items_center().gap(px(10.0))
                                .child(div().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "mytags.title")))
                                .child(
                                    div().id("tag-new-btn").h(px(30.0)).px(px(11.0)).rounded(px(8.0))
                                        .flex().items_center().gap(px(6.0)).cursor_pointer()
                                        .text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                                        .hover(|s| s.bg(p.active_glass))
                                        .child(icon_svg("plus", 13.5, p.accent))
                                        .child(t(loc, "mytags.new_tag"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.user_tags_view.filter_active = false;
                                            this.user_tags_view.creating = !this.user_tags_view.creating;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div().flex().items_center().gap(px(8.0))
                                .child(
                                    div().id("tag-sort-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(5.0))
                                        .cursor_pointer().text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(t(loc, st.sort.label_key())).child(icon_svg("chevron-down", 13.0, p.muted))
                                        .on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.sort = this.user_tags_view.sort.toggle(); cx.notify(); })),
                                )
                                .child(render_filter_box(app, p, cx)),
                        ),
                ),
        )
        .when_some(creator, |el, c| el.child(c))
        .child(body)
        .into_any_element()
}

fn render_filter_box(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.user_tags_view;
    if st.filter_active || !st.filter.is_empty() {
        div().id("tag-filter-box").w(px(196.0)).h(px(30.0)).px(px(10.0)).rounded(px(999.0))
            .bg(p.card).border_1().border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0, if st.filter_active { p.accent } else { p.muted }))
            .child(div().flex_1().min_w(px(0.0)).flex().items_center().overflow_hidden().child(div().text_size(px(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate().child(if st.filter.is_empty() { t(loc, "tracks.filter_placeholder").to_string() } else { st.filter.clone() })).when(st.filter_active, |el| el.child(div().ml(px(1.0)).w(px(1.5)).h(px(13.0)).bg(p.accent).flex_shrink_0())))
            .child(div().id("tag-filter-clear").size(px(18.0)).rounded(px(999.0)).flex().items_center().justify_center().cursor_pointer().child(icon_svg("x", 11.5, p.muted)).on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.user_tags_view.clear_filter(); cx.notify(); })))
            .on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.creating = false; this.user_tags_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    } else {
        div().id("tag-filter-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(6.0)).cursor_pointer()
            .text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5, p.muted)).child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.creating = false; this.user_tags_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    }
}
