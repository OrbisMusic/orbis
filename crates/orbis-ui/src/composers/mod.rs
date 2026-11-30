mod detail;
pub mod logic;

pub use logic::ComposersViewState;

use crate::assets::icon_svg;
use crate::artists::card::render_artist_avatar;
use crate::artists::state::artist_monogram;
use crate::play_morph::play_pause_icon;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::view_controls::{render_focus_chips, render_focus_fav_controls, render_play_shuffle_pill};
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
    let cols = app.layout.artist_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 16.0 } else { 24.0 };
    let avatar_sz = app.layout.artist_avatar_sz(cols, gap);
    let radius = avatar_sz * 0.5;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();

    let mut rows: Vec<AnyElement> = Vec::new();
    for (r_idx, chunk) in groups.chunks(cols).enumerate() {
        let mut cards: Vec<AnyElement> = Vec::with_capacity(cols);
        for (c_idx, g) in chunk.iter().enumerate() {
            let name = g.name.clone();
            let queue_name = g.name.clone();
            let ids: Vec<String> = g.track_indices.iter().filter_map(|&i| app.tracks.get(i).map(|t| t.id.clone())).collect();
            let playing = is_live && ids.iter().any(|id| id == cur_id);
            let tr_n = ids.len().to_string();
            let lead = app.tracks.get(g.lead_idx);
            cards.push(
                div()
                    .id(SharedString::from(format!("comp-card-{r_idx}-{c_idx}")))
                    .group("comp-card").flex_1().min_w(p.px(0.0)).flex().flex_col().items_center().cursor_pointer()
                    .child(
                        div()
                            .relative().size(p.px(avatar_sz)).rounded(p.r(radius))
                            .child(render_artist_avatar(&artist_monogram(&g.name), lead.map_or("", |t| t.id.as_str()), lead.and_then(|t| t.cover_path.as_deref()), avatar_sz, p))
                            .child(div().absolute().inset_0().rounded(p.r(radius)).border(p.bw()).border_color(rgba(0x00000000)).hover(|s| s.border_color(p.accent)))
                            .child(
                                div()
                                    .id(SharedString::from(format!("comp-play-{r_idx}-{c_idx}")))
                                    .absolute().right(p.px(6.0)).bottom(p.px(6.0)).size(p.px(34.0)).rounded(p.r(999.0))
                                    .bg(p.accent).shadow_md().flex().items_center().justify_center()
                                    .when(!playing, |el| el.opacity(0.0).group_hover("comp-card", |s| s.opacity(1.0)))
                                    .hover(|s| s.opacity(0.9))
                                    .child(play_pause_icon(SharedString::from(format!("comp-morph-{r_idx}-{c_idx}")), playing, 15.5, p.primary_ink))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if this.current_track().is_some_and(|c| ids.contains(&c.id)) { this.toggle_play(); } else if !ids.is_empty() { this.start_queue(ids.clone(), 0, queue_name.clone(), None); }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().mt(p.px(12.0)).max_w_full().text_size(p.text(13.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).text_center().truncate().child(name.clone()))
                    .child(div().mt(p.px(2.0)).max_w_full().text_size(p.text(11.8)).text_color(p.muted).text_center().truncate().child(tf(loc, "modal.tracks_count", &[("n", &tr_n)])))
                    .on_click(cx.listener(move |this, _, _, cx| { this.composers_view.selected = Some(name.clone()); cx.notify(); }))
                    .into_any_element(),
            );
        }
        for _ in chunk.len()..cols {
            cards.push(div().flex_1().min_w(p.px(0.0)).into_any_element());
        }
        rows.push(div().w_full().pb(p.px(26.0)).flex().gap(p.px(gap)).children(cards).into_any_element());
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
                            .on_click(cx.listener(|this, _, _, cx| { this.import_library_folders(cx); })),
                    ),
            )
            .into_any_element()
    } else {
        div().w_full().flex().flex_col().children(rows).into_any_element()
    };

    div()
        .id("composers-page").w_full().pb(p.px(40.0)).flex().flex_col()
        .child(
            div().mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(18.0)).flex().flex_col().gap(p.px(12.0))
                .child(
                    div().flex().flex_wrap().items_center().justify_between().gap(p.px(12.0))
                        .child(
                            div().flex().items_end().flex_wrap()
                                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, title_key)))
                                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                                .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(tf(loc, "composers.count", &[("n", &count_n)])))
                                .child(
                                    div().id("comp-scope-link").ml(p.px(14.0)).pb(p.px(4.5)).cursor_pointer().text_size(p.text(13.5)).line_height(p.px(16.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                                        .hover(|s| s.opacity(0.82)).child(t(loc, toggle_key))
                                        .on_click(cx.listener(|this, _, _, cx| { this.composers_view.classical_only = !this.composers_view.classical_only; cx.notify(); })),
                                ),
                        )
                        .child(
                            div().flex().flex_wrap().items_center().justify_end().gap(p.px(8.0))
                                .child(render_filter_control(
                                    app,
                                    FilterControlSpec {
                                        id_prefix: "comp",
                                        placeholder_key: "tracks.filter_placeholder",
                                        active: st.filter_active,
                                        query: &st.filter,
                                        on_activate: |a| a.composers_view.filter_active = true,
                                        on_clear: |a| a.composers_view.clear_filter(),
                                    },
                                    p,
                                    cx,
                                ))
                                .child(crate::view_controls::render_sort_select("comp-sort", st.sort, crate::composers::logic::ClassicalSort::toggle, crate::composers::logic::sort_label_key, |a, v| a.composers_view.sort = v, 36.0, app, p, cx))
                                .child(render_focus_fav_controls(
                                    "comp", st.focus_open, st.fav_only, p, loc,
                                    |a| a.composers_view.focus_open = !a.composers_view.focus_open,
                                    |a| a.composers_view.fav_only = !a.composers_view.fav_only,
                                    cx,
                                ))
                                .child(render_play_shuffle_pill(
                                    "comp-all", None, t(loc, "hero.play"), t(loc, "genres.shuffle"), can_play, p,
                                    move |this| this.start_queue(all_ids.clone(), 0, t(this.session.locale, "nav.composers"), None),
                                    move |this| this.start_shuffled_queue(all_ids_shuf.clone(), t(this.session.locale, "nav.composers"), None),
                                    cx,
                                )),
                        ),
                )
                .when(st.focus_open, |el| el.child(render_focus_chips(
                    "comp", st.focus_lossless, st.focus_hires, p, loc,
                    |a| a.composers_view.focus_lossless = !a.composers_view.focus_lossless,
                    |a| a.composers_view.focus_hires = !a.composers_view.focus_hires,
                    cx,
                ))),
        )
        .child(body)
        .into_any_element()
}
