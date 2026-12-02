use crate::assets::icon_svg;
use crate::cover::{render_cover_fill, render_track_cover};
use crate::i18n::{t, tf};
use crate::library_logic::album_index_groups;
use crate::library_view::GroupTracks;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::track_list::render_track_row;
use crate::tracks::page_rows::{RowWindow, windowed_rows};
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::ClassicalGraphIndex;
use orbis_types::{ListenLaterKind, Track};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub fn render_composer_detail(app: &OrbisApp, name: &str, group: &GroupTracks, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let tracks = group.tracks.as_slice();
    let d = composer_detail(app, name, group);
    let Some(lead) = tracks.get(d.lead_idx) else {
        return div().into_any_element();
    };
    let (d_p, d_s, name_p, name_s, name_l) = (Rc::clone(&d), Rc::clone(&d), name.to_string(), name.to_string(), name.to_string());
    let in_later = app.is_in_listen_later(ListenLaterKind::Artist, name);
    let (alb_n, tr_n) = (d.album_count.to_string(), tracks.len().to_string());
    let meta = format!("{} · {}", tf(loc, "shelf.albums_count", &[("n", &alb_n)]), tf(loc, "modal.tracks_count", &[("n", &tr_n)]));

    let album_cards: Vec<AnyElement> = d
        .album_leads
        .iter()
        .filter_map(|&i| tracks.get(i))
        .map(|lead| {
            let tid = lead.id.clone();
            div()
                .id(SharedString::from(format!("comp-alb-{tid}")))
                .w(p.px(148.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .cursor_pointer()
                .child(div().relative().size(p.px(148.0)).rounded(p.r(10.0)).overflow_hidden().bg(p.card).child(render_track_cover(lead, p.r(10.0))))
                .child(div().mt(p.px(7.0)).text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::AlbumDetail(tid.clone()));
                    this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                }))
                .into_any_element()
        })
        .collect();

    let work_rows: Vec<AnyElement> = d
        .works
        .iter()
        .map(|(wid, wtitle, recs)| {
            let n = recs.to_string();
            let (wid_c, title_c) = (wid.clone(), wtitle.clone());
            div()
                .id(SharedString::from(format!("comp-work-{wid}")))
                .py(p.px(9.0))
                .px(p.px(8.0))
                .border_b(p.bw())
                .border_color(p.row_border)
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(gpui::Rgba { a: 0.08, ..p.accent }))
                .child(
                    div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(wtitle.clone()),
                )
                .child(div().text_size(p.text(11.4)).text_color(p.accent).child(tf(loc, "compositions.recordings_count", &[("n", &n)])))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_composition(&wid_c, &title_c);
                    this.invalidate(crate::region_views::Dirty::Nav, cx);
                }))
                .into_any_element()
        })
        .collect();

    // `render_track_row` rows are 56px tall (min height), like the user tag page.
    let rows = ROWS.with(|win| {
        windowed_rows(win, tracks.len(), p.px(56.0), |n| match tracks.get(n) {
            Some(tr) => render_track_row(app, tr, &format!("comp-tr-{}", tr.id), None, true, p, cx),
            None => div().h(p.px(56.0)).into_any_element(),
        })
    });

    div()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(
            div().mt(p.px(42.0)).pt(p.px(8.0)).flex().flex_col().gap(p.px(14.0)).child(
                div()
                    .w_full()
                    .p(p.px(20.0))
                    .rounded(p.r(14.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(20.0))
                    .child(div().relative().size(p.px(112.0)).rounded(p.r(999.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_cover_fill(
                        lead.cover_path.as_deref(),
                        name,
                        p.r(56.0),
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(8.0))
                            .child(div().text_size(p.text(28.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(name.to_string()))
                            .child(div().text_size(p.text(12.8)).text_color(p.muted).child(meta))
                            .child(
                                div()
                                    .mt(p.px(4.0))
                                    .flex()
                                    .items_center()
                                    .gap(p.px(10.0))
                                    .child(render_play_shuffle_pill(
                                        "comp-d",
                                        None,
                                        t(loc, "hero.play"),
                                        t(loc, "genres.shuffle"),
                                        true,
                                        p,
                                        move |this| this.start_queue(d_p.track_ids.clone(), 0, name_p.clone(), None),
                                        move |this| this.start_shuffled_queue(d_s.track_ids.clone(), name_s.clone(), None),
                                        cx,
                                    ))
                                    .child(
                                        div()
                                            .id("comp-d-later")
                                            .icon_tip(t(loc, if in_later { "later.remove_artist" } else { "later.add_artist" }), p)
                                            .size(p.px(36.0))
                                            .rounded(p.r(999.0))
                                            .border(p.bw())
                                            .bg(if in_later { p.active_glass } else { rgba(0x00000000) })
                                            .border_color(if in_later { p.accent } else { p.edge })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(p.accent))
                                            .child(icon_svg("clock-check", 15.0 * p.m.zoom, if in_later { p.accent } else { p.subtle }))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_listen_later_artist(&name_l);
                                                this.invalidate(crate::region_views::Dirty::Library, cx);
                                            })),
                                    ),
                            ),
                    ),
            ),
        )
        .when(!album_cards.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(10.0))
                    .child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.albums")))
                    .child(div().flex().gap(p.px(14.0)).children(album_cards)),
            )
        })
        .when(!work_rows.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(8.0))
                    .child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "composers.works")))
                    .child(div().border_t(p.bw()).border_color(p.edge).children(work_rows)),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.tracks")))
                .child(rows.border_t(p.bw()).border_color(p.edge)),
        )
        .into_any_element()
}

/// Per-composer data rebuilt only when the composer or catalog changes; renders run every playback frame.
struct ComposerDetail {
    /// The first track with a cover, else the first.
    lead_idx: usize,
    album_count: usize,
    /// Lead track index of the first six albums.
    album_leads: Vec<usize>,
    /// (work id, title, recordings) — a recording is one (album, artist) pair — sorted by title.
    works: Vec<(String, String, usize)>,
    track_ids: Vec<String>,
}

thread_local! {
    static DETAIL: RefCell<Option<(String, u64, Rc<ComposerDetail>)>> = const { RefCell::new(None) };
    static ROWS: RowWindow = RowWindow::default();
}

fn composer_detail(app: &OrbisApp, name: &str, group: &GroupTracks) -> Rc<ComposerDetail> {
    if let Some(d) = DETAIL.with_borrow(|c| c.as_ref().filter(|(n, k, _)| n == name && *k == group.seq).map(|c| Rc::clone(&c.2))) {
        return d;
    }
    let d = Rc::new(build_composer_detail(&group.tracks, &app.classical_graph));
    DETAIL.set(Some((name.to_string(), group.seq, Rc::clone(&d))));
    d
}

fn build_composer_detail(tracks: &[Track], graph: &ClassicalGraphIndex) -> ComposerDetail {
    let album_leads = album_index_groups(tracks).iter().take(6).map(|(_, ix)| ix[0]).collect();
    let album_count = tracks.iter().map(Track::cluster_key).collect::<HashSet<_>>().len();
    let lead_idx = tracks.iter().position(|t| t.cover_path.is_some()).unwrap_or(0);
    type Recordings = HashSet<(String, String)>;
    let mut works: Vec<(String, String, Recordings)> = Vec::new();
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for tr in tracks {
        let Some((wid, wtitle, _)) = graph.work_by_track.get(&tr.id) else { continue };
        let at = *by_id.entry(wid.as_str()).or_insert_with(|| {
            works.push((wid.clone(), wtitle.clone(), HashSet::new()));
            works.len() - 1
        });
        works[at].2.insert((orbis_types::classical_view::album_without_disc(&tr.album).to_lowercase(), tr.artist.to_lowercase()));
    }
    works.sort_by_key(|w| w.1.to_lowercase());
    ComposerDetail {
        lead_idx,
        album_count,
        album_leads,
        works: works.into_iter().map(|(id, title, recs)| (id, title, recs.len())).collect(),
        track_ids: tracks.iter().map(|t| t.id.clone()).collect(),
    }
}
