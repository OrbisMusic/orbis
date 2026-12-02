pub mod logic;

pub use logic::CompositionsViewState;

use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::track_list::render_track_row;
use crate::tracks::page_rows::windowed_rows;
use crate::view_controls::{render_focus_chips, render_focus_fav_controls, render_play_shuffle_pill};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::format_clock;

impl OrbisApp {
    fn work_queue_ids(&self, groups: &[logic::CachedCompositionGroup], shuffle_seed: Option<u64>) -> Vec<String> {
        logic::work_queue(groups, &self.session.reference_recordings, shuffle_seed)
            .into_iter()
            .filter_map(|i| self.tracks.get(i).map(|t| t.id.clone()))
            .collect()
    }
}

pub fn render_compositions_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.compositions_view;
    let groups = st.grouped(&app.tracks, &app.session.liked, &app.session.liked_works, &app.classical_graph, app.tracks_rev, app.liked_rev);
    // Play and shuffle go work by work: one recording each (the pinned reference), movements in order.
    let groups_play = groups.clone();
    let groups_shuf = groups.clone();
    let can_play = !groups.is_empty();
    let title_key = if st.classical_only { "compositions.title_classical" } else { "compositions.title_all" };
    let toggle_key = if st.classical_only { "compositions.show_all" } else { "compositions.show_classical" };

    let body = if groups.is_empty() {
        div()
            .w_full()
            .py(p.px(68.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(p.px(330.0))
                    .p(p.px(28.0))
                    .rounded(p.r(14.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(p.px(14.0))
                    .child(icon_svg("composition", 28.0 * p.m.zoom, p.subtle))
                    .child(div().text_size(p.text(13.4)).text_color(p.subtle).child(t(loc, "compositions.empty_title")))
                    .child(
                        div()
                            .id("compo-add-music")
                            .h(p.px(38.0))
                            .px(p.px(20.0))
                            .rounded(p.r(999.0))
                            .bg(p.primary_btn)
                            .text_color(p.primary_ink)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.92))
                            .text_size(p.text(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(loc, "composers.add_music"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.import_library_folders(cx);
                            })),
                    ),
            )
            .into_any_element()
    } else {
        let row_h = work_row_h(p) + p.bw();
        let n = groups.len();
        let sel = st.selected.as_deref().and_then(|k| groups.iter().position(|g| g.key == k)).unwrap_or(n);
        let [before, after] = &st.row_windows;
        // Only rows near the viewport are built; the open work is taller, so the lists before and after it window separately.
        let mut list = div()
            .w_full()
            .border_t(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .child(windowed_rows(before, sel, row_h, |i| render_work_row(app, &groups[i], i, p, cx)));
        if sel < n {
            list = list
                .child(render_work_row(app, &groups[sel], sel, p, cx))
                .child(windowed_rows(after, n - sel - 1, row_h, |i| render_work_row(app, &groups[sel + 1 + i], sel + 1 + i, p, cx)));
        }
        list.into_any_element()
    };

    div()
        .id("compositions-page")
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(18.0))
                .flex()
                .flex_col()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(p.px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_size(p.text(32.0))
                                        .line_height(p.px(36.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.ink)
                                        .child(t(loc, title_key)),
                                )
                                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                                .child(
                                    div()
                                        .id("compo-scope-link")
                                        .ml(p.px(12.0))
                                        .pb(p.px(4.5))
                                        .cursor_pointer()
                                        .text_size(p.text(13.5))
                                        .line_height(p.px(16.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.accent)
                                        .hover(|s| s.opacity(0.82))
                                        .child(t(loc, toggle_key))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.compositions_view.classical_only = !this.compositions_view.classical_only;
                                            cx.notify();
                                        })),
                                ),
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
                                        id_prefix: "compo",
                                        placeholder_key: "tracks.filter_placeholder",
                                        active: st.filter_active,
                                        query: &st.filter,
                                        on_activate: |a| a.compositions_view.filter_active = true,
                                        on_clear: |a| a.compositions_view.clear_filter(),
                                    },
                                    p,
                                    cx,
                                ))
                                .child(crate::view_controls::render_sort_select(
                                    "compo-sort",
                                    st.sort,
                                    crate::composers::logic::ClassicalSort::toggle,
                                    crate::compositions::logic::sort_label_key,
                                    |a, v| a.compositions_view.sort = v,
                                    36.0,
                                    app,
                                    p,
                                    cx,
                                ))
                                .child(render_focus_fav_controls(
                                    "compo",
                                    st.focus_open,
                                    st.fav_only,
                                    p,
                                    loc,
                                    |a| a.compositions_view.focus_open = !a.compositions_view.focus_open,
                                    |a| a.compositions_view.fav_only = !a.compositions_view.fav_only,
                                    cx,
                                ))
                                .child(render_play_shuffle_pill(
                                    "compo-all",
                                    None,
                                    t(loc, "hero.play"),
                                    t(loc, "genres.shuffle"),
                                    can_play,
                                    p,
                                    move |this| {
                                        let ids = this.work_queue_ids(&groups_play, None);
                                        this.session.shuffle = false;
                                        this.start_queue(ids, 0, t(this.session.locale, "nav.compositions"), None);
                                    },
                                    move |this| {
                                        let ids = this.work_queue_ids(&groups_shuf, Some(crate::library_logic::fresh_shuffle_seed()));
                                        // Track shuffle would scatter movements; the works are already in random order.
                                        this.session.shuffle = false;
                                        this.start_queue(ids, 0, t(this.session.locale, "nav.compositions"), None);
                                    },
                                    cx,
                                )),
                        ),
                )
                .when(st.focus_open, |el| {
                    el.child(render_focus_chips(
                        "compo",
                        st.focus_lossless,
                        st.focus_hires,
                        p,
                        loc,
                        |a| a.compositions_view.focus_lossless = !a.compositions_view.focus_lossless,
                        |a| a.compositions_view.focus_hires = !a.compositions_view.focus_hires,
                        cx,
                    ))
                }),
        )
        .child(body)
        .into_any_element()
}

/// Height of a collapsed work row (plus its bottom border), fixed so the list can be windowed: 60px, or taller
/// when a big theme font needs it (two text lines at gpui's 1.618 line height, the 2px gap and 16px padding).
fn work_row_h(p: Palette) -> gpui::Pixels {
    p.px(60.0).max(p.text((13.8 + 11.8) * 1.618) + p.px(18.0))
}

fn render_work_row(app: &OrbisApp, g: &logic::CachedCompositionGroup, idx: usize, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.compositions_view;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let expanded = st.selected.as_deref() == Some(g.key.as_str());
    let playing = is_live && g.recording_indices.iter().any(|&i| app.tracks.get(i).is_some_and(|t| t.id == cur_id));
    let pinned = app.session.reference_recordings.get(&g.key).map(String::as_str);
    let rec_ids: Vec<String> = logic::reference_recording(g, pinned)
        .map(|r| r.track_indices.iter().filter_map(|&i| app.tracks.get(i).map(|t| t.id.clone())).collect())
        .unwrap_or_default();
    let work_liked = app.session.liked_works.contains(&g.key);
    let k_like = g.key.clone();
    let lead = app.tracks.get(g.lead_idx);
    let (k_tog, title_play) = (g.key.clone(), g.title.clone());
    let rec_n = g.recordings.len().to_string();
    let rec_badge = tf(loc, "compositions.recordings_count", &[("n", &rec_n)]);
    let multi_movement = g.recordings.iter().any(|r| r.track_indices.len() > 1);
    let rec_rows: Vec<AnyElement> = if expanded {
        let mut rows = Vec::new();
        if g.recordings.len() > 1 {
            rows.push(
                div()
                    .pt(p.px(4.0))
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .child(div().text_size(p.text(11.6)).text_color(p.muted).child(t(loc, "compositions.rec_sort_label")))
                    .child(crate::view_controls::render_sort_select(
                        "compo-rec-sort",
                        st.recording_sort,
                        logic::RecordingSort::next,
                        logic::RecordingSort::label_key,
                        |a, v| a.compositions_view.recording_sort = v,
                        28.0,
                        app,
                        p,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        for (ri, rec) in st.recording_sort.apply(&g.recordings, pinned).into_iter().enumerate() {
            let is_ref = pinned == Some(rec.key.as_str());
            // One header per performance, so recordings of the same work can be compared and played whole.
            if multi_movement {
                let ids: Vec<String> = rec.track_indices.iter().filter_map(|&i| app.tracks.get(i).map(|t| t.id.clone())).collect();
                let (mv_n, label) = (rec.track_indices.len().to_string(), format!("{} — {}", g.title, rec.performer));
                rows.push(
                    div()
                        .id(SharedString::from(format!("compo-rec-{idx}-{ri}")))
                        .group("compo-rec")
                        .mt(p.px(if ri == 0 { 2.0 } else { 10.0 }))
                        .py(p.px(6.0))
                        .px(p.px(8.0))
                        .rounded(p.r(8.0))
                        .bg(p.canvas)
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("play-fill", 11.0 * p.m.zoom, p.accent))
                        .when(is_ref, |el| {
                            el.child(
                                div()
                                    .px(p.px(7.0))
                                    .py(p.px(1.5))
                                    .rounded(p.r(999.0))
                                    .bg(p.badge_bg)
                                    .border(p.bw())
                                    .border_color(p.badge_border)
                                    .text_size(p.text(10.4))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .child(t(loc, "compositions.reference")),
                            )
                        })
                        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(
                            match rec.year {
                                Some(y) => format!("{} · {} · {y}", rec.performer, rec.album),
                                None => format!("{} · {}", rec.performer, rec.album),
                            },
                        ))
                        .child(div().text_size(p.text(11.2)).text_color(p.muted).child(tf(loc, "compositions.movements_count", &[("n", &mv_n)])))
                        .child(div().w(p.px(46.0)).text_size(p.text(11.2)).text_color(p.muted).child(format_clock(rec.duration)))
                        .child({
                            let (wk, rk) = (g.key.clone(), rec.key.clone());
                            div()
                                .id(SharedString::from(format!("compo-pin-{idx}-{ri}")))
                                .icon_tip(t(loc, if is_ref { "compositions.unpin_reference" } else { "compositions.pin_reference" }), p)
                                .size(p.px(24.0))
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .opacity(if is_ref { 1.0 } else { 0.0 })
                                .group_hover("compo-rec", |s| s.opacity(1.0))
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg(if is_ref { "star-fill" } else { "star" }, 13.0 * p.m.zoom, if is_ref { p.accent } else { p.muted }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let refs = &mut this.session.reference_recordings;
                                    if refs.get(&wk) == Some(&rk) {
                                        refs.remove(&wk);
                                    } else {
                                        refs.insert(wk.clone(), rk.clone());
                                    }
                                    this.persist();
                                    cx.notify();
                                }))
                        })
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

    div()
        .w_full()
        .flex()
        .flex_col()
        .border_b(p.bw())
        .border_color(p.row_border)
        .child(
            div()
                .id(SharedString::from(format!("compo-row-{idx}")))
                .group("compo-row")
                .h(work_row_h(p))
                .py(p.px(8.0))
                .px(p.px(8.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .cursor_pointer()
                .hover(|s| s.bg(gpui::Rgba { a: 0.08, ..p.accent }))
                .child(div().size(p.px(40.0)).rounded(p.r(7.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(
                    lead.and_then(|t| t.cover_path.as_deref()),
                    &lead.map_or(std::borrow::Cow::Borrowed(g.key.as_str()), crate::cover::track_cover_seed),
                    p.r(7.0),
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(2.0))
                        .child(
                            div()
                                .text_size(p.text(13.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if playing { p.accent } else { p.ink })
                                .truncate()
                                .child(if playing { format!("{}  ♪", g.title) } else { g.title.clone() }),
                        )
                        .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(if g.catalog.is_empty() {
                            g.composer.clone()
                        } else {
                            format!("{} · {}", g.composer, g.catalog)
                        })),
                )
                .child(
                    div()
                        .px(p.px(8.0))
                        .py(p.px(2.5))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .text_size(p.text(10.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .child(rec_badge),
                )
                .child(div().w(p.px(46.0)).text_size(p.text(11.6)).text_color(p.muted).child(format_clock(g.duration)))
                .child(
                    div()
                        .id(SharedString::from(format!("compo-like-{idx}")))
                        .icon_tip(t(loc, if work_liked { "compositions.unlike_work" } else { "compositions.like_work" }), p)
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .opacity(if work_liked { 1.0 } else { 0.0 })
                        .group_hover("compo-row", |s| s.opacity(1.0))
                        .child(icon_svg(if work_liked { "heart-fill" } else { "heart" }, 13.0 * p.m.zoom, if work_liked { p.accent } else { p.muted }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let works = &mut this.session.liked_works;
                            if let Some(i) = works.iter().position(|k| *k == k_like) {
                                works.remove(i);
                            } else {
                                works.push(k_like.clone());
                            }
                            // The ♥ filter's cached groups are keyed on liked_rev.
                            this.liked_rev = this.liked_rev.wrapping_add(1);
                            this.persist();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("compo-play-{idx}")))
                        .icon_tip(t(loc, "track.play"), p)
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .bg(p.active_glass)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.85))
                        .opacity(0.0)
                        .group_hover("compo-row", |s| s.opacity(1.0))
                        .child(icon_svg("play-fill", 12.0 * p.m.zoom, p.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.start_queue(rec_ids.clone(), 0, title_play.clone(), None);
                            cx.notify();
                        })),
                )
                .child(icon_svg(if expanded { "chevron-up" } else { "chevron-down" }, 14.0 * p.m.zoom, p.muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.compositions_view.selected.as_deref() == Some(k_tog.as_str()) {
                        this.compositions_view.selected = None;
                    } else {
                        this.compositions_view.selected = Some(k_tog.clone());
                    }
                    cx.notify();
                })),
        )
        .when(expanded, |el| el.child(div().pl(p.px(28.0)).pb(p.px(6.0)).flex().flex_col().children(rec_rows)))
        .into_any_element()
}
