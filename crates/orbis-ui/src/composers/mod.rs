mod detail;
pub mod logic;

pub use logic::ComposersViewState;

use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use detail::render_composer_detail;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use logic::{ComposerGroup, group_composers};

pub fn render_composers_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let groups = group_composers(&app.tracks, &app.session.liked, &app.composers_view);
    if let Some(sel) = app.composers_view.selected.as_deref()
        && let Some(group) = groups.iter().find(|g| g.name.eq_ignore_ascii_case(sel))
    {
        return render_composer_detail(app, group, p, cx);
    }
    render_composers_grid(app, &groups, p, cx)
}

fn render_composers_grid(
    app: &OrbisApp,
    groups: &[ComposerGroup<'_>],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.composers_view;
    let all_ids: Vec<String> = groups.iter().flat_map(|g| g.tracks.iter().map(|t| t.id.clone())).collect();
    let all_ids_shuf = all_ids.clone();
    let can_play = !all_ids.is_empty();
    let count_n = groups.len().to_string();
    let title_key = if st.classical_only { "composers.title_classical" } else { "composers.title_all" };
    let toggle_key = if st.classical_only { "composers.show_all" } else { "composers.show_classical" };
    let cols = app.layout.album_cols().clamp(2, 5);

    let mut rows: Vec<AnyElement> = Vec::new();
    for (r_idx, chunk) in groups.chunks(cols).enumerate() {
        let mut cards: Vec<AnyElement> = Vec::with_capacity(cols);
        for (c_idx, g) in chunk.iter().enumerate() {
            let name = g.name.clone();
            let tr_n = g.tracks.len().to_string();
            cards.push(
                div()
                    .id(SharedString::from(format!("comp-card-{r_idx}-{c_idx}")))
                    .flex_1().min_w(px(0.0)).p(px(14.0)).rounded(px(12.0))
                    .bg(p.card).border_1().border_color(p.edge)
                    .flex().flex_col().items_center().gap(px(10.0)).cursor_pointer()
                    .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                    .child(
                        div().relative().size(px(104.0)).rounded(px(999.0)).overflow_hidden().bg(p.canvas)
                            .child(render_cover_fill(g.lead.cover_path.as_deref(), &g.name, 42.0, 52.0))
                            .child(corner_mask(52.0, p.card))
                            .child(div().absolute().inset_0().rounded(px(999.0)).border_1().border_color(rgba(0xffffff20))),
                    )
                    .child(div().w_full().flex().justify_center().child(div().text_size(px(13.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(name.clone())))
                    .child(div().text_size(px(11.8)).text_color(p.muted).child(tf(loc, "modal.tracks_count", &[("n", &tr_n)])))
                    .on_click(cx.listener(move |this, _, _, cx| { this.composers_view.selected = Some(name.clone()); cx.notify(); }))
                    .into_any_element(),
            );
        }
        for _ in chunk.len()..cols {
            cards.push(div().flex_1().min_w(px(0.0)).into_any_element());
        }
        rows.push(div().w_full().flex().gap(px(14.0)).children(cards).into_any_element());
    }

    let focus_chip = |id: &'static str, label: &'static str, active: bool, on_toggle: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
        div()
            .id(id).h(px(26.0)).px(px(10.0)).rounded(px(999.0)).border_1()
            .bg(if active { p.badge_bg } else { p.card })
            .border_color(if active { p.accent } else { p.edge })
            .flex().items_center().cursor_pointer()
            .text_size(px(11.6)).font_weight(FontWeight::MEDIUM).text_color(if active { p.accent } else { p.subtle })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| { on_toggle(this); cx.notify(); }))
    };

    let body = if groups.is_empty() {
        div()
            .w_full().py(px(64.0)).flex().justify_center()
            .child(
                div().w(px(330.0)).p(px(28.0)).rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge)
                    .flex().flex_col().items_center().gap(px(14.0))
                    .child(icon_svg("composer", 28.0, p.subtle))
                    .child(div().text_size(px(13.4)).text_color(p.subtle).child(t(loc, "composers.empty_title")))
                    .child(
                        div().id("comp-add-music").h(px(38.0)).px(px(20.0)).rounded(px(999.0))
                            .bg(p.primary_btn).text_color(p.primary_ink)
                            .flex().items_center().cursor_pointer().hover(|s| s.opacity(0.92))
                            .text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "composers.add_music"))
                            .on_click(cx.listener(|this, _, _, cx| { this.import_default_music_folder(cx); })),
                    ),
            )
            .into_any_element()
    } else {
        div().w_full().flex().flex_col().gap(px(14.0)).children(rows).into_any_element()
    };

    div()
        .id("composers-page").w_full().pb(px(40.0)).flex().flex_col()
        .child(
            div().mt(px(42.0)).pt(px(8.0)).mb(px(18.0)).flex().flex_col().gap(px(12.0))
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, title_key)))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(
                    div().flex().items_center().gap(px(14.0))
                        .child(div().text_size(px(12.8)).text_color(p.muted).child(tf(loc, "composers.count", &[("n", &count_n)])))
                        .child(
                            div().id("comp-scope-link").cursor_pointer().text_size(px(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                                .hover(|s| s.opacity(0.82)).child(t(loc, toggle_key))
                                .on_click(cx.listener(|this, _, _, cx| { this.composers_view.classical_only = !this.composers_view.classical_only; cx.notify(); })),
                        ),
                )
                .child(
                    div().flex().items_center().gap(px(10.0))
                        .child(
                            div().id("comp-play-all").h(px(38.0)).px(px(18.0)).rounded(px(999.0))
                                .bg(p.primary_btn).text_color(p.primary_ink).opacity(if can_play { 1.0 } else { 0.45 })
                                .flex().items_center().gap(px(8.0)).cursor_pointer()
                                .child(icon_svg("play-fill", 13.5, p.primary_ink))
                                .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play")))
                                .on_click(cx.listener(move |this, _, _, cx| { if !all_ids.is_empty() { this.start_queue(all_ids.clone(), 0, t(this.session.locale, "nav.composers"), None); cx.notify(); } })),
                        )
                        .child(
                            div().id("comp-shuf-all").h(px(38.0)).px(px(14.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                                .opacity(if can_play { 1.0 } else { 0.45 })
                                .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("shuffle", 13.5, p.ink))
                                .child(div().text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.shuffle")))
                                .on_click(cx.listener(move |this, _, _, cx| { if !all_ids_shuf.is_empty() { this.start_shuffled_queue(all_ids_shuf.clone(), t(this.session.locale, "nav.composers"), None); cx.notify(); } })),
                        ),
                )
                .child(
                    div().pt(px(6.0)).flex().flex_wrap().items_center().justify_between().gap(px(10.0))
                        .child(
                            div().flex().flex_wrap().items_center().gap(px(8.0))
                                .child(
                                    div().id("comp-focus-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0))
                                        .flex().items_center().gap(px(5.0)).cursor_pointer()
                                        .bg(if st.focus_open { p.active_glass } else { rgba(0x00000000) })
                                        .text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(if st.focus_open { p.ink } else { p.subtle })
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(icon_svg(if st.focus_open { "chevron-down" } else { "chevron-right" }, 13.0, p.muted))
                                        .child(t(loc, "albums.focus"))
                                        .on_click(cx.listener(|this, _, _, cx| { this.composers_view.focus_open = !this.composers_view.focus_open; cx.notify(); })),
                                )
                                .child(
                                    div().id("comp-fav-btn").size(px(30.0)).rounded(px(999.0)).border_1()
                                        .bg(if st.fav_only { p.active_glass } else { rgba(0x00000000) })
                                        .border_color(if st.fav_only { p.accent } else { p.edge })
                                        .flex().items_center().justify_center().cursor_pointer()
                                        .hover(|s| s.border_color(p.accent))
                                        .child(icon_svg(if st.fav_only { "heart-fill" } else { "heart" }, 13.5, if st.fav_only { p.accent } else { p.subtle }))
                                        .on_click(cx.listener(|this, _, _, cx| { this.composers_view.fav_only = !this.composers_view.fav_only; cx.notify(); })),
                                )
                                .when(st.focus_open, |el| {
                                    el.child(focus_chip("comp-f-ll", t(loc, "tracks.focus_lossless"), st.focus_lossless, |a| a.composers_view.focus_lossless = !a.composers_view.focus_lossless, cx))
                                        .child(focus_chip("comp-f-hr", t(loc, "tracks.focus_hires"), st.focus_hires, |a| a.composers_view.focus_hires = !a.composers_view.focus_hires, cx))
                                }),
                        )
                        .child(
                            div().flex().items_center().gap(px(8.0))
                                .child(
                                    div().id("comp-sort-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(5.0))
                                        .cursor_pointer().text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(t(loc, st.sort.label_key())).child(icon_svg("chevron-down", 13.0, p.muted))
                                        .on_click(cx.listener(|this, _, _, cx| { this.composers_view.sort = this.composers_view.sort.toggle(); cx.notify(); })),
                                )
                                .child(render_filter_box(app, p, cx)),
                        ),
                ),
        )
        .child(body)
        .into_any_element()
}

fn render_filter_box(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.composers_view;
    if st.filter_active || !st.filter.is_empty() {
        div().id("comp-filter-box").w(px(196.0)).h(px(30.0)).px(px(10.0)).rounded(px(999.0))
            .bg(p.card).border_1().border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0, if st.filter_active { p.accent } else { p.muted }))
            .child(div().flex_1().min_w(px(0.0)).flex().items_center().overflow_hidden().child(div().text_size(px(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate().child(if st.filter.is_empty() { t(loc, "tracks.filter_placeholder").to_string() } else { st.filter.clone() })).when(st.filter_active, |el| el.child(div().ml(px(1.0)).w(px(1.5)).h(px(13.0)).bg(p.accent).flex_shrink_0())))
            .child(div().id("comp-filter-clear").size(px(18.0)).rounded(px(999.0)).flex().items_center().justify_center().cursor_pointer().child(icon_svg("x", 11.5, p.muted)).on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.composers_view.clear_filter(); cx.notify(); })))
            .on_click(cx.listener(|this, _, _, cx| { this.composers_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    } else {
        div().id("comp-filter-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(6.0)).cursor_pointer()
            .text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5, p.muted)).child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| { this.composers_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    }
}
