pub mod logic;

pub use logic::CompositionsViewState;

use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use logic::group_compositions;
use orbis_types::format_clock;

pub fn render_compositions_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.compositions_view;
    let groups = group_compositions(&app.tracks, &app.session.liked, st);
    let all_ids: Vec<String> = groups.iter().flat_map(|g| g.recordings.iter().map(|t| t.id.clone())).collect();
    let all_ids_shuf = all_ids.clone();
    let can_play = !all_ids.is_empty();
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let title_key = if st.classical_only { "compositions.title_classical" } else { "compositions.title_all" };
    let toggle_key = if st.classical_only { "compositions.show_all" } else { "compositions.show_classical" };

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
            .w_full().py(px(68.0)).flex().justify_center()
            .child(
                div().w(px(330.0)).p(px(28.0)).rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge)
                    .flex().flex_col().items_center().gap(px(14.0))
                    .child(icon_svg("composition", 28.0, p.subtle))
                    .child(div().text_size(px(13.4)).text_color(p.subtle).child(t(loc, "compositions.empty_title")))
                    .child(
                        div().id("compo-add-music").h(px(38.0)).px(px(20.0)).rounded(px(999.0))
                            .bg(p.primary_btn).text_color(p.primary_ink)
                            .flex().items_center().cursor_pointer().hover(|s| s.opacity(0.92))
                            .text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "composers.add_music"))
                            .on_click(cx.listener(|this, _, _, cx| { this.import_default_music_folder(cx); })),
                    ),
            )
            .into_any_element()
    } else {
        let mut items = Vec::with_capacity(groups.len());
        for (idx, g) in groups.iter().enumerate() {
            let expanded = st.expanded_key.as_deref() == Some(g.key.as_str());
            let playing = is_live && g.recordings.iter().any(|t| t.id == cur_id);
            let rec_ids: Vec<String> = g.recordings.iter().map(|t| t.id.clone()).collect();
            let (k_tog, title_play) = (g.key.clone(), g.title.clone());
            let rec_n = g.recordings.len().to_string();
            let rec_badge = tf(loc, "compositions.recordings_count", &[("n", &rec_n)]);
            let rec_rows: Vec<AnyElement> = if expanded {
                g.recordings.iter().enumerate().map(|(i, tr)| {
                    render_track_row(app, tr, &format!("compo-{idx}-{i}-{}", tr.id), None, true, p, cx)
                }).collect()
            } else {
                Vec::new()
            };

            items.push(
                div()
                    .w_full().flex().flex_col().border_b_1().border_color(p.row_border)
                    .child(
                        div()
                            .id(SharedString::from(format!("compo-row-{idx}")))
                            .min_h(px(60.0)).py(px(8.0)).px(px(8.0)).rounded(px(10.0))
                            .flex().items_center().gap(px(12.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
                            .child(
                                div().size(px(40.0)).rounded(px(7.0)).overflow_hidden().bg(p.card).flex_shrink_0()
                                    .child(render_cover_fill(g.lead.cover_path.as_deref(), &g.lead.id, 18.0, 7.0)),
                            )
                            .child(
                                div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0))
                                    .child(div().text_size(px(13.8)).font_weight(FontWeight::MEDIUM).text_color(if playing { p.accent } else { p.ink }).truncate().child(if playing { format!("{}  ♪", g.title) } else { g.title.clone() }))
                                    .child(div().text_size(px(11.8)).text_color(p.muted).truncate().child(g.composer.clone())),
                            )
                            .child(div().px(px(8.0)).py(px(2.5)).rounded(px(999.0)).bg(p.badge_bg).border_1().border_color(p.badge_border).text_size(px(10.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(rec_badge))
                            .child(div().w(px(46.0)).text_size(px(11.6)).text_color(p.muted).child(format_clock(g.duration)))
                            .child(
                                div().id(SharedString::from(format!("compo-play-{idx}")))
                                    .size(px(30.0)).rounded(px(999.0)).bg(p.active_glass).flex().items_center().justify_center().cursor_pointer()
                                    .hover(|s| s.opacity(0.85))
                                    .child(icon_svg("play-fill", 12.0, p.accent))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.start_queue(rec_ids.clone(), 0, title_play.clone(), None);
                                        cx.notify();
                                    })),
                            )
                            .child(icon_svg(if expanded { "chevron-up" } else { "chevron-down" }, 14.0, p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.compositions_view.expanded_key.as_deref() == Some(k_tog.as_str()) {
                                    this.compositions_view.expanded_key = None;
                                } else {
                                    this.compositions_view.expanded_key = Some(k_tog.clone());
                                }
                                cx.notify();
                            })),
                    )
                    .when(expanded, |el| el.child(div().pl(px(28.0)).pb(px(6.0)).flex().flex_col().children(rec_rows)))
                    .into_any_element(),
            );
        }
        div().w_full().border_t_1().border_color(p.edge).flex().flex_col().children(items).into_any_element()
    };

    div()
        .id("compositions-page").w_full().pb(px(40.0)).flex().flex_col()
        .child(
            div().mt(px(42.0)).pt(px(8.0)).mb(px(18.0)).flex().flex_col().gap(px(12.0))
                .child(
                    div().flex().flex_wrap().items_start().justify_between().gap(px(12.0))
                        .child(
                            div().flex().flex_col().gap(px(6.0))
                                .child(
                                    div().flex().items_baseline()
                                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, title_key)))
                                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                                )
                                .child(
                                    div().id("compo-scope-link").cursor_pointer().text_size(px(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                                        .hover(|s| s.opacity(0.82)).child(t(loc, toggle_key))
                                        .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.classical_only = !this.compositions_view.classical_only; cx.notify(); })),
                                ),
                        )
                        .child(
                            div().mt(px(4.0)).flex().items_center().gap(px(8.0))
                                .child(
                                    div().id("compo-play-all").h(px(38.0)).px(px(18.0)).rounded(px(999.0))
                                        .bg(p.primary_btn).text_color(p.primary_ink).opacity(if can_play { 1.0 } else { 0.45 })
                                        .flex().items_center().gap(px(8.0)).cursor_pointer()
                                        .child(icon_svg("play-fill", 13.5, p.primary_ink))
                                        .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play")))
                                        .on_click(cx.listener(move |this, _, _, cx| { if !all_ids.is_empty() { this.start_queue(all_ids.clone(), 0, t(this.session.locale, "nav.compositions"), None); cx.notify(); } })),
                                )
                                .child(
                                    div().id("compo-shuf-all").size(px(38.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                                        .opacity(if can_play { 1.0 } else { 0.45 })
                                        .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                        .child(icon_svg("shuffle", 14.0, p.ink))
                                        .on_click(cx.listener(move |this, _, _, cx| { if !all_ids_shuf.is_empty() { this.start_shuffled_queue(all_ids_shuf.clone(), t(this.session.locale, "nav.compositions"), None); cx.notify(); } })),
                                ),
                        ),
                )
                .child(
                    div().pt(px(2.0)).flex().flex_wrap().items_center().justify_between().gap(px(10.0))
                        .child(
                            div().flex().flex_wrap().items_center().gap(px(8.0))
                                .child(
                                    div().id("compo-focus-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0))
                                        .flex().items_center().gap(px(5.0)).cursor_pointer()
                                        .bg(if st.focus_open { p.active_glass } else { rgba(0x00000000) })
                                        .text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(if st.focus_open { p.ink } else { p.subtle })
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(icon_svg(if st.focus_open { "chevron-down" } else { "chevron-right" }, 13.0, p.muted))
                                        .child(t(loc, "albums.focus"))
                                        .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.focus_open = !this.compositions_view.focus_open; cx.notify(); })),
                                )
                                .child(
                                    div().id("compo-fav-btn").size(px(30.0)).rounded(px(999.0)).border_1()
                                        .bg(if st.fav_only { p.active_glass } else { rgba(0x00000000) })
                                        .border_color(if st.fav_only { p.accent } else { p.edge })
                                        .flex().items_center().justify_center().cursor_pointer()
                                        .hover(|s| s.border_color(p.accent))
                                        .child(icon_svg(if st.fav_only { "heart-fill" } else { "heart" }, 13.5, if st.fav_only { p.accent } else { p.subtle }))
                                        .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.fav_only = !this.compositions_view.fav_only; cx.notify(); })),
                                )
                                .when(st.focus_open, |el| {
                                    el.child(focus_chip("compo-f-ll", t(loc, "tracks.focus_lossless"), st.focus_lossless, |a| a.compositions_view.focus_lossless = !a.compositions_view.focus_lossless, cx))
                                        .child(focus_chip("compo-f-hr", t(loc, "tracks.focus_hires"), st.focus_hires, |a| a.compositions_view.focus_hires = !a.compositions_view.focus_hires, cx))
                                }),
                        )
                        .child(
                            div().flex().items_center().gap(px(8.0))
                                .child(
                                    div().id("compo-sort-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(5.0))
                                        .cursor_pointer().text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(t(loc, st.sort.label_key())).child(icon_svg("chevron-down", 13.0, p.muted))
                                        .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.sort = this.compositions_view.sort.toggle(); cx.notify(); })),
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
    let st = &app.compositions_view;
    if st.filter_active || !st.filter.is_empty() {
        div().id("compo-filter-box").w(px(196.0)).h(px(30.0)).px(px(10.0)).rounded(px(999.0))
            .bg(p.card).border_1().border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0, if st.filter_active { p.accent } else { p.muted }))
            .child(div().flex_1().min_w(px(0.0)).flex().items_center().overflow_hidden().child(div().text_size(px(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate().child(if st.filter.is_empty() { t(loc, "tracks.filter_placeholder").to_string() } else { st.filter.clone() })).when(st.filter_active, |el| el.child(div().ml(px(1.0)).w(px(1.5)).h(px(13.0)).bg(p.accent).flex_shrink_0())))
            .child(div().id("compo-filter-clear").size(px(18.0)).rounded(px(999.0)).flex().items_center().justify_center().cursor_pointer().child(icon_svg("x", 11.5, p.muted)).on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.compositions_view.clear_filter(); cx.notify(); })))
            .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    } else {
        div().id("compo-filter-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(6.0)).cursor_pointer()
            .text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5, p.muted)).child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| { this.compositions_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    }
}
