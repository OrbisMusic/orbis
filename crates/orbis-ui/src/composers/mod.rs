mod detail;
pub mod logic;

pub use logic::ComposersViewState;

use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::view_controls::{render_focus_chips, render_focus_fav_controls, render_inline_filter_box};
use detail::render_composer_detail;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rgba,
};
use logic::CachedComposerGroup;

pub fn render_composers_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let groups = app.composers_view.grouped(
        &app.tracks,
        &app.session.liked,
        &app.classical_graph,
        app.tracks_rev,
        app.liked_rev,
    );
    if let Some(sel) = app.composers_view.selected.as_deref()
        && let Some(group) = groups.iter().find(|g| g.name.eq_ignore_ascii_case(sel))
    {
        return render_composer_detail(app, group, p, cx);
    }
    render_composers_grid(app, &groups, p, cx)
}

fn render_composers_grid(
    app: &OrbisApp,
    groups: &[CachedComposerGroup],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.composers_view;
    let all_ids: Vec<String> = groups
        .iter()
        .flat_map(|g| g.track_indices.iter().filter_map(|&i| app.tracks.get(i).map(|t| t.id.clone())))
        .collect();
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
            let tr_n = g.track_indices.len().to_string();
            let cover = app.tracks.get(g.lead_idx).and_then(|t| t.cover_path.as_deref());
            cards.push(
                div()
                    .id(SharedString::from(format!("comp-card-{r_idx}-{c_idx}")))
                    .flex_1().min_w(p.px(0.0)).p(p.px(14.0)).rounded(p.r(12.0))
                    .bg(p.card).border(p.bw()).border_color(p.edge)
                    .flex().flex_col().items_center().gap(p.px(10.0)).cursor_pointer()
                    .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                    .child(
                        div().relative().size(p.px(104.0)).rounded(p.r(999.0)).overflow_hidden().bg(p.canvas)
                            .child(render_cover_fill(cover, &g.name, 42.0, 52.0))
                            .child(corner_mask(52.0, p.card))
                            .child(div().absolute().inset_0().rounded(p.r(999.0)).border(p.bw()).border_color(rgba(0xffffff20))),
                    )
                    .child(div().w_full().flex().justify_center().child(div().text_size(p.text(13.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(name.clone())))
                    .child(div().text_size(p.text(11.8)).text_color(p.muted).child(tf(loc, "modal.tracks_count", &[("n", &tr_n)])))
                    .on_click(cx.listener(move |this, _, _, cx| { this.composers_view.selected = Some(name.clone()); cx.notify(); }))
                    .into_any_element(),
            );
        }
        for _ in chunk.len()..cols {
            cards.push(div().flex_1().min_w(p.px(0.0)).into_any_element());
        }
        rows.push(div().w_full().flex().gap(p.px(14.0)).children(cards).into_any_element());
    }

    let body = if groups.is_empty() {
        div()
            .w_full().py(p.px(64.0)).flex().justify_center()
            .child(
                div().w(p.px(330.0)).p(p.px(28.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
                    .flex().flex_col().items_center().gap(p.px(14.0))
                    .child(icon_svg("composer", 28.0 * p.m.zoom, p.subtle))
                    .child(div().text_size(p.text(13.4)).text_color(p.subtle).child(t(loc, "composers.empty_title")))
                    .child(
                        div().id("comp-add-music").h(p.px(38.0)).px(p.px(20.0)).rounded(p.r(999.0))
                            .bg(p.primary_btn).text_color(p.primary_ink)
                            .flex().items_center().cursor_pointer().hover(|s| s.opacity(0.92))
                            .text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "composers.add_music"))
                            .on_click(cx.listener(|this, _, _, cx| { this.import_default_music_folder(cx); })),
                    ),
            )
            .into_any_element()
    } else {
        div().w_full().flex().flex_col().gap(p.px(14.0)).children(rows).into_any_element()
    };

    div()
        .id("composers-page").w_full().pb(p.px(40.0)).flex().flex_col()
        .child(
            div().mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(18.0)).flex().flex_col().gap(p.px(12.0))
                .child(
                    div().flex().flex_wrap().items_start().justify_between().gap(p.px(12.0))
                .child(
                    div().flex().flex_col().gap(p.px(6.0))
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(p.text(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, title_key)))
                        .child(div().text_size(p.text(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(
                    div().flex().items_center().gap(p.px(14.0))
                        .child(div().text_size(p.text(12.8)).text_color(p.muted).child(tf(loc, "composers.count", &[("n", &count_n)])))
                        .child(
                            div().id("comp-scope-link").cursor_pointer().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                                .hover(|s| s.opacity(0.82)).child(t(loc, toggle_key))
                                .on_click(cx.listener(|this, _, _, cx| { this.composers_view.classical_only = !this.composers_view.classical_only; cx.notify(); })),
                        ),
                ),
                )
                .child(
                    div().mt(p.px(4.0)).flex().items_center().gap(p.px(10.0))
                        .child(render_focus_fav_controls(
                                    "comp", st.focus_open, st.fav_only, p, loc,
                                    |a| a.composers_view.focus_open = !a.composers_view.focus_open,
                                    |a| a.composers_view.fav_only = !a.composers_view.fav_only,
                                    cx,
                                ))
                        .child(
                            div().id("comp-play-all").h(p.px(38.0)).px(p.px(18.0)).rounded(p.r(999.0))
                                .bg(p.primary_btn).text_color(p.primary_ink).opacity(if can_play { 1.0 } else { 0.45 })
                                .flex().items_center().gap(p.px(8.0)).cursor_pointer()
                                .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play")))
                                .on_click(cx.listener(move |this, _, _, cx| { if !all_ids.is_empty() { this.start_queue(all_ids.clone(), 0, t(this.session.locale, "nav.composers"), None); cx.notify(); } })),
                        )
                        .child(
                            div().id("comp-shuf-all").h(p.px(38.0)).px(p.px(14.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                .opacity(if can_play { 1.0 } else { 0.45 })
                                .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.ink))
                                .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.shuffle")))
                                .on_click(cx.listener(move |this, _, _, cx| { if !all_ids_shuf.is_empty() { this.start_shuffled_queue(all_ids_shuf.clone(), t(this.session.locale, "nav.composers"), None); cx.notify(); } })),
                        ),
                ),
                )
                .child(
                    div().flex().flex_wrap().items_center().justify_between().gap(p.px(10.0))
                        .child(div().when(st.focus_open, |el| el.child(render_focus_chips(
                            "comp", st.focus_lossless, st.focus_hires, p, loc,
                            |a| a.composers_view.focus_lossless = !a.composers_view.focus_lossless,
                            |a| a.composers_view.focus_hires = !a.composers_view.focus_hires,
                            cx,
                        ))))
                        .child(
                            div().flex().items_center().gap(p.px(8.0))
                                .child(
                                    div().id("comp-sort-btn").h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(5.0))
                                        .cursor_pointer().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(t(loc, st.sort.label_key())).child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
                                        .on_click(cx.listener(|this, _, _, cx| { this.composers_view.sort = this.composers_view.sort.toggle(); cx.notify(); })),
                                )
                                .child(render_inline_filter_box(
                                    "comp", &st.filter, st.filter_active, 196.0, p, loc,
                                    |a| a.composers_view.filter_active = true,
                                    |a| a.composers_view.clear_filter(),
                                    cx,
                                )),
                        ),
                ),
        )
        .child(body)
        .into_any_element()
}
