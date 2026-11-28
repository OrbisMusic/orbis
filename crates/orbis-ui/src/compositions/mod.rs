pub mod logic;

pub use logic::CompositionsViewState;

use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use crate::view_controls::{render_focus_chips, render_focus_fav_controls, render_inline_filter_box};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::format_clock;

pub fn render_compositions_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.compositions_view;
    let groups = st.grouped(
        &app.tracks,
        &app.session.liked,
        &app.classical_graph,
        app.tracks_rev,
        app.liked_rev,
    );
    let all_ids: Vec<String> = groups
        .iter()
        .flat_map(|g| g.recording_indices.iter().filter_map(|&i| app.tracks.get(i).map(|t| t.id.clone())))
        .collect();
    let all_ids_shuf = all_ids.clone();
    let can_play = !all_ids.is_empty();
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let title_key = if st.classical_only { "compositions.title_classical" } else { "compositions.title_all" };
    let toggle_key = if st.classical_only { "compositions.show_all" } else { "compositions.show_classical" };

    let body = if groups.is_empty() {
        div()
            .w_full().py(p.px(68.0)).flex().justify_center()
            .child(
                div().w(p.px(330.0)).p(p.px(28.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
                    .flex().flex_col().items_center().gap(p.px(14.0))
                    .child(icon_svg("composition", 28.0 * p.m.zoom, p.subtle))
                    .child(div().text_size(p.text(13.4)).text_color(p.subtle).child(t(loc, "compositions.empty_title")))
                    .child(
                        div().id("compo-add-music").h(p.px(38.0)).px(p.px(20.0)).rounded(p.r(999.0))
                            .bg(p.primary_btn).text_color(p.primary_ink)
                            .flex().items_center().cursor_pointer().hover(|s| s.opacity(0.92))
                            .text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "composers.add_music"))
                            .on_click(cx.listener(|this, _, _, cx| { this.import_default_music_folder(cx); })),
                    ),
            )
            .into_any_element()
    } else {
        let mut items = Vec::with_capacity(groups.len());
        for (idx, g) in groups.iter().enumerate() {
            let expanded = st.expanded_key.as_deref() == Some(g.key.as_str());
            let playing = is_live && g.recording_indices.iter().any(|&i| app.tracks.get(i).is_some_and(|t| t.id == cur_id));
            let rec_ids: Vec<String> = g.recording_indices.iter().filter_map(|&i| app.tracks.get(i).map(|t| t.id.clone())).collect();
            let lead = app.tracks.get(g.lead_idx);
            let (k_tog, title_play) = (g.key.clone(), g.title.clone());
            let rec_n = g.recordings.len().to_string();
            let rec_badge = tf(loc, "compositions.recordings_count", &[("n", &rec_n)]);
            let multi_movement = g.recordings.iter().any(|r| r.track_indices.len() > 1);
            let rec_rows: Vec<AnyElement> = if expanded {
                let mut rows = Vec::new();
                for (ri, rec) in g.recordings.iter().enumerate() {
                    // One header per performance, so recordings of the same work can be compared and played whole.
                    if multi_movement {
                        let ids: Vec<String> = rec.track_indices.iter().filter_map(|&i| app.tracks.get(i).map(|t| t.id.clone())).collect();
                        let (mv_n, label) = (rec.track_indices.len().to_string(), format!("{} — {}", g.title, rec.performer));
                        rows.push(
                            div()
                                .id(SharedString::from(format!("compo-rec-{idx}-{ri}"))).group("compo-rec")
                                .mt(p.px(if ri == 0 { 2.0 } else { 10.0 })).py(p.px(6.0)).px(p.px(8.0)).rounded(p.r(8.0)).bg(p.canvas)
                                .flex().items_center().gap(p.px(10.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
                                .child(icon_svg("play-fill", 11.0 * p.m.zoom, p.accent))
                                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(format!("{} · {}", rec.performer, rec.album)))
                                .child(div().text_size(p.text(11.2)).text_color(p.muted).child(tf(loc, "compositions.movements_count", &[("n", &mv_n)])))
                                .child(div().w(p.px(46.0)).text_size(p.text(11.2)).text_color(p.muted).child(format_clock(rec.duration)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start_queue(ids.clone(), 0, label.clone(), None);
                                    cx.notify();
                                }))
                                .into_any_element(),
                        );
                    }
                    for (i, &ti) in rec.track_indices.iter().enumerate() {
                        if let Some(tr) = app.tracks.get(ti) {
                            rows.push(render_track_row(app, tr, &format!("compo-{idx}-{ri}-{i}-{}", tr.id), None, true, p, cx));
                        }
                    }
                }
                rows
            } else {
                Vec::new()
            };

            items.push(
                div()
                    .w_full().flex().flex_col().border_b(p.bw()).border_color(p.row_border)
                    .child(
                        div()
                            .id(SharedString::from(format!("compo-row-{idx}"))).group("compo-row")
                            .min_h(p.px(60.0)).py(p.px(8.0)).px(p.px(8.0)).rounded(p.r(10.0))
                            .flex().items_center().gap(p.px(12.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
                            .child(
                                div().size(p.px(40.0)).rounded(p.r(7.0)).overflow_hidden().bg(p.card).flex_shrink_0()
                                    .child(render_cover_fill(lead.and_then(|t| t.cover_path.as_deref()), lead.map(|t| t.id.as_str()).unwrap_or(&g.key), 18.0, p.r(7.0))),
                            )
                            .child(
                                div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(2.0))
                                    .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(if playing { p.accent } else { p.ink }).truncate().child(if playing { format!("{}  ♪", g.title) } else { g.title.clone() }))
                                    .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(g.composer.clone())),
                            )
                            .child(div().px(p.px(8.0)).py(p.px(2.5)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border).text_size(p.text(10.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(rec_badge))
                            .child(div().w(p.px(46.0)).text_size(p.text(11.6)).text_color(p.muted).child(format_clock(g.duration)))
                            .child(
                                div().id(SharedString::from(format!("compo-play-{idx}")))
                                    .size(p.px(30.0)).rounded(p.r(999.0)).bg(p.active_glass).flex().items_center().justify_center().cursor_pointer()
                                    .hover(|s| s.opacity(0.85)).opacity(0.0).group_hover("compo-row", |s| s.opacity(1.0))
                                    .child(icon_svg("play-fill", 12.0 * p.m.zoom, p.accent))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.start_queue(rec_ids.clone(), 0, title_play.clone(), None);
                                        cx.notify();
                                    })),
                            )
                            .child(icon_svg(if expanded { "chevron-up" } else { "chevron-down" }, 14.0 * p.m.zoom, p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.compositions_view.expanded_key.as_deref() == Some(k_tog.as_str()) {
                                    this.compositions_view.expanded_key = None;
                                } else {
                                    this.compositions_view.expanded_key = Some(k_tog.clone());
                                }
                                cx.notify();
                            })),
                    )
                    .when(expanded, |el| el.child(div().pl(p.px(28.0)).pb(p.px(6.0)).flex().flex_col().children(rec_rows)))
                    .into_any_element(),
            );
        }
        div().w_full().border_t(p.bw()).border_color(p.edge).flex().flex_col().children(items).into_any_element()
    };

    div()
        .id("compositions-page").w_full().pb(p.px(40.0)).flex().flex_col()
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
                                    div().id("compo-scope-link").cursor_pointer().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                                        .hover(|s| s.opacity(0.82)).child(t(loc, toggle_key))
                                        .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.classical_only = !this.compositions_view.classical_only; cx.notify(); })),
                                ),
                        )
                        .child(
                            div().mt(p.px(4.0)).flex().items_center().gap(p.px(8.0))
                                .child(render_focus_fav_controls(
                                    "compo", st.focus_open, st.fav_only, p, loc,
                                    |a| a.compositions_view.focus_open = !a.compositions_view.focus_open,
                                    |a| a.compositions_view.fav_only = !a.compositions_view.fav_only,
                                    cx,
                                ))
                                .child(
                                    div().id("compo-play-all").h(p.px(38.0)).px(p.px(18.0)).rounded(p.r(999.0))
                                        .bg(p.primary_btn).text_color(p.primary_ink).opacity(if can_play { 1.0 } else { 0.45 })
                                        .flex().items_center().gap(p.px(8.0)).cursor_pointer()
                                        .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play")))
                                        .on_click(cx.listener(move |this, _, _, cx| { if !all_ids.is_empty() { this.start_queue(all_ids.clone(), 0, t(this.session.locale, "nav.compositions"), None); cx.notify(); } })),
                                )
                                .child(
                                    div().id("compo-shuf-all").size(p.px(38.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                        .opacity(if can_play { 1.0 } else { 0.45 })
                                        .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                        .child(icon_svg("shuffle", 14.0 * p.m.zoom, p.ink))
                                        .on_click(cx.listener(move |this, _, _, cx| { if !all_ids_shuf.is_empty() { this.start_shuffled_queue(all_ids_shuf.clone(), t(this.session.locale, "nav.compositions"), None); cx.notify(); } })),
                                ),
                        ),
                )
                .child(
                    div().flex().flex_wrap().items_center().justify_between().gap(p.px(10.0))
                        .child(div().when(st.focus_open, |el| el.child(render_focus_chips(
                            "compo", st.focus_lossless, st.focus_hires, p, loc,
                            |a| a.compositions_view.focus_lossless = !a.compositions_view.focus_lossless,
                            |a| a.compositions_view.focus_hires = !a.compositions_view.focus_hires,
                            cx,
                        ))))
                        .child(
                            div().flex().items_center().gap(p.px(8.0))
                                .child(
                                    div().id("compo-sort-btn").h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(5.0))
                                        .cursor_pointer().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(t(loc, st.sort.label_key())).child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
                                        .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.sort = this.compositions_view.sort.toggle(); cx.notify(); })),
                                )
                                .child(render_inline_filter_box(
                                    "compo", &st.filter, st.filter_active, 196.0, p, loc,
                                    |a| a.compositions_view.filter_active = true,
                                    |a| a.compositions_view.clear_filter(),
                                    cx,
                                )),
                        ),
                ),
        )
        .child(body)
        .into_any_element()
}
