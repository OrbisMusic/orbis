use super::logic::CachedComposerGroup;
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::library_logic::group_albums_refs;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::{ListenLaterKind, Track};
use std::collections::HashSet;

pub fn render_composer_detail(
    app: &OrbisApp,
    g: &CachedComposerGroup,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let tracks: Vec<&Track> = g.track_indices.iter().filter_map(|&i| app.tracks.get(i)).collect();
    let Some(lead) = app.tracks.get(g.lead_idx).or_else(|| tracks.first().copied()) else {
        return div().into_any_element();
    };
    let albums = group_albums_refs(&tracks);
    let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
    let (ids_s, name_p, name_s, name_l) = (ids.clone(), g.name.clone(), g.name.clone(), g.name.clone());
    let in_later = app.is_in_listen_later(ListenLaterKind::Artist, &g.name);
    let (alb_n, tr_n) = (g.album_count.to_string(), tracks.len().to_string());
    let meta = format!("{} · {}", tf(loc, "shelf.albums_count", &[("n", &alb_n)]), tf(loc, "modal.tracks_count", &[("n", &tr_n)]));

    let album_cards: Vec<AnyElement> = albums
        .iter()
        .take(6)
        .map(|a| {
            let tid = a.lead.id.clone();
            div().id(SharedString::from(format!("comp-alb-{tid}"))).w(p.px(148.0)).flex_shrink_0().flex().flex_col().cursor_pointer()
                .child(div().relative().size(p.px(148.0)).rounded(p.r(10.0)).overflow_hidden().bg(p.card).child(render_cover_fill(a.lead.cover_path.as_deref(), &a.lead.id, 48.0, p.r(10.0))))
                .child(div().mt(p.px(7.0)).text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(a.lead.album.clone()))
                .on_click(cx.listener(move |this, _, _, cx| { this.modal = Some(ModalKind::AlbumDetail(tid.clone())); cx.notify(); }))
                .into_any_element()
        })
        .collect();

    // Composer -> Work: tagged works of this composer, each with how many recordings (album + performer) it has.
    type Recordings = HashSet<(String, String)>;
    let mut works: Vec<(String, String, Recordings)> = Vec::new();
    for tr in &tracks {
        let Some((wid, wtitle, _)) = app.classical_graph.work_by_track.get(&tr.id) else { continue };
        let rec = (tr.album.to_lowercase(), tr.artist.to_lowercase());
        match works.iter_mut().find(|w| &w.0 == wid) {
            Some(w) => { w.2.insert(rec); }
            None => works.push((wid.clone(), wtitle.clone(), HashSet::from([rec]))),
        }
    }
    works.sort_by_key(|w| w.1.to_lowercase());
    let work_rows: Vec<AnyElement> = works
        .into_iter()
        .map(|(wid, wtitle, recs)| {
            let n = recs.len().to_string();
            let (wid_c, title_c) = (wid.clone(), wtitle.clone());
            div().id(SharedString::from(format!("comp-work-{wid}")))
                .py(p.px(9.0)).px(p.px(8.0)).rounded(p.r(8.0)).border_b(p.bw()).border_color(p.row_border)
                .flex().items_center().gap(p.px(10.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(wtitle))
                .child(div().text_size(p.text(11.4)).text_color(p.accent).child(tf(loc, "compositions.recordings_count", &[("n", &n)])))
                .on_click(cx.listener(move |this, _, _, cx| { this.open_composition(&wid_c, &title_c); cx.notify(); }))
                .into_any_element()
        })
        .collect();

    let rows: Vec<AnyElement> = tracks.iter().map(|tr| render_track_row(app, tr, &format!("comp-tr-{}", tr.id), None, true, p, cx)).collect();

    div().w_full().pb(p.px(36.0)).flex().flex_col().gap(p.px(20.0))
        .child(
            div().mt(p.px(42.0)).pt(p.px(8.0)).flex().flex_col().gap(p.px(14.0))
                .child(
                    div().w_full().p(p.px(20.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge).flex().items_center().gap(p.px(20.0))
                        .child(div().relative().size(p.px(112.0)).rounded(p.r(999.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_cover_fill(lead.cover_path.as_deref(), &g.name, 44.0, p.r(56.0))))
                        .child(
                            div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(8.0))
                                .child(div().text_size(p.text(28.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(g.name.clone()))
                                .child(div().text_size(p.text(12.8)).text_color(p.muted).child(meta))
                                .child(
                                    div().mt(p.px(4.0)).flex().items_center().gap(p.px(10.0))
                                        .child(div().id("comp-d-play").h(p.px(36.0)).px(p.px(16.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink).flex().items_center().gap(p.px(7.0)).cursor_pointer().child(icon_svg("play-fill", 13.0 * p.m.zoom, p.primary_ink)).child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play"))).on_click(cx.listener(move |this, _, _, cx| { this.start_queue(ids.clone(), 0, name_p.clone(), None); cx.notify(); })))
                                        .child(div().id("comp-d-shuf").h(p.px(36.0)).px(p.px(14.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge).flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent)).child(icon_svg("shuffle", 13.0 * p.m.zoom, p.ink)).child(div().text_size(p.text(12.4)).text_color(p.ink).child(t(loc, "genres.shuffle"))).on_click(cx.listener(move |this, _, _, cx| { this.start_shuffled_queue(ids_s.clone(), name_s.clone(), None); cx.notify(); })))
                                        .child(div().id("comp-d-later").size(p.px(36.0)).rounded(p.r(999.0)).border(p.bw()).bg(if in_later { p.active_glass } else { rgba(0x00000000) }).border_color(if in_later { p.accent } else { p.edge }).flex().items_center().justify_center().cursor_pointer().hover(|s| s.border_color(p.accent)).child(icon_svg("clock-check", 15.0 * p.m.zoom, if in_later { p.accent } else { p.subtle })).on_click(cx.listener(move |this, _, _, cx| { this.toggle_listen_later_artist(&name_l); cx.notify(); }))),
                                ),
                        ),
                ),
        )
        .when(!album_cards.is_empty(), |el| el.child(div().flex().flex_col().gap(p.px(10.0)).child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.albums"))).child(div().flex().gap(p.px(14.0)).children(album_cards))))
        .when(!work_rows.is_empty(), |el| el.child(div().flex().flex_col().gap(p.px(8.0)).child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "composers.works"))).child(div().border_t(p.bw()).border_color(p.edge).children(work_rows))))
        .child(div().flex().flex_col().gap(p.px(8.0)).child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.tracks"))).child(div().border_t(p.bw()).border_color(p.edge).children(rows)))
        .into_any_element()
}
