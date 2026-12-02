use super::logic;
use super::open_work::OpenWork;
use super::recording_row::render_recording_header;
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::classical_view::WorkRow;
use orbis_types::format_clock;

/// Height of a collapsed work row (plus its bottom border), fixed so the list can be windowed: 60px, or taller
/// when a big theme font needs it (two text lines at gpui's 1.618 line height, the 2px gap and 16px padding).
pub(super) fn work_row_h(p: Palette) -> gpui::Pixels {
    p.px(60.0).max(p.text((13.8 + 11.8) * 1.618) + p.px(18.0))
}

/// One work's row; `open` is the expanded work's tracks and recordings once they are read, `current` the work key of the playing track.
pub(super) fn render_work_row(
    app: &OrbisApp,
    g: &WorkRow,
    open: Option<&OpenWork>,
    current: Option<&str>,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let tracks = open.map_or(&[][..], |o| o.group.tracks.as_slice());
    let recordings = open.map_or(&[][..], |o| o.recordings.as_slice());
    let loc = app.session.locale;
    let st = &app.compositions_view;
    let is_live = app.is_playing();
    let expanded = st.selected.as_deref() == Some(g.key.as_str());
    let playing = is_live && current == Some(g.key.as_str());
    let pinned = app.session.reference_recordings.get(&g.key).map(String::as_str);
    let work_liked = app.session.liked_works.contains(&g.key);
    let k_like = g.key.clone();
    let lead = app.pages.cache.cached(&g.lead_id);
    let (k_tog, k_play, title_play) = (g.key.clone(), g.key.clone(), g.title.clone());
    let rec_n = g.recording_count.to_string();
    let rec_badge = tf(loc, "compositions.recordings_count", &[("n", &rec_n)]);
    let multi_movement = recordings.iter().any(|r| r.track_indices.len() > 1);
    let rec_rows: Vec<AnyElement> = if expanded {
        let mut rows = Vec::new();
        if recordings.len() > 1 {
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
        for (ri, rec) in st.recording_sort.apply(recordings, pinned).into_iter().enumerate() {
            let is_ref = pinned == Some(rec.key.as_str());
            // One header per performance, so recordings of the same work can be compared and played whole.
            if multi_movement {
                rows.push(render_recording_header(app, tracks, g, rec, ri, is_ref, p, cx));
            }
            for (i, &ti) in rec.track_indices.iter().enumerate() {
                if let Some(tr) = tracks.get(ti) {
                    rows.push(render_track_row(app, tr, &format!("compo-{}-{ri}-{i}-{}", g.key, tr.id), None, true, p, cx));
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
                .id(SharedString::from(format!("compo-row-{}", g.key)))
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
                        .id(SharedString::from(format!("compo-like-{}", g.key)))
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
                            this.liked_rev = this.liked_rev.wrapping_add(1);
                            this.persist();
                            this.invalidate_each([crate::region_views::Dirty::Library, crate::region_views::Dirty::stage_page()], cx);
                        })),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("compo-play-{}", g.key)))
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
                            this.play_work(k_play.clone(), title_play.clone());
                            this.invalidate(crate::region_views::Dirty::Queue, cx);
                        })),
                )
                .child(icon_svg(if expanded { "chevron-up" } else { "chevron-down" }, 14.0 * p.m.zoom, p.muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.compositions_view.selected.as_deref() == Some(k_tog.as_str()) {
                        this.compositions_view.selected = None;
                    } else {
                        this.compositions_view.selected = Some(k_tog.clone());
                    }
                    this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                })),
        )
        .when(expanded, |el| el.child(div().pl(p.px(28.0)).pb(p.px(6.0)).flex().flex_col().children(rec_rows)))
        .into_any_element()
}
