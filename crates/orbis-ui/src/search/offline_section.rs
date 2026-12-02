use super::offline_row::{PlayFrom, render_offline_placeholder, render_offline_row};
use crate::album_card::{AlbumCardData, render_album_card};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_types::library_query::{LibraryQuery, Listing, QuerySort};
use orbis_types::{SearchHitKind, Track};
use std::rc::Rc;
use std::sync::Arc;

/// Tracks the section lists before "N more".
const SHOWN: usize = 10;

/// The tracks the text matches, in library order: the section lists them after the index's hits.
pub(crate) fn local_query(q: &str) -> LibraryQuery {
    LibraryQuery { any_q: q.to_owned(), sort: QuerySort::Index, asc: true, ..LibraryQuery::default() }
}

/// `(matched tracks, albums)` of the committed query.
pub(super) fn offline_counts(app: &OrbisApp) -> (u64, usize) {
    if app.search_view.committed_query.trim().is_empty() {
        return (0, 0);
    }
    let listed = app.pages.search.total().unwrap_or(0);
    app.pages.offline.shown().map_or((listed, 0), |m| (m.track_total(listed), m.albums.len()))
}

/// For a committed query, whatever the scope (the header counts local matches): sets the listing and asks for the
/// rows and the section the page draws, after this frame.
pub(super) fn want_section(app: &OrbisApp, cx: &mut Context<'_, OrbisApp>) {
    let sv = &app.search_view;
    let q = sv.committed_query.trim().to_lowercase();
    let listing = Listing::Tracks(local_query(&q));
    let rev = sv.offline_hits_rev;
    let hits = app.pages.offline.shown().map_or(0, |m| m.hits.len());
    let ask = app.pages.offline.needs(&q, rev).then(|| {
        let ids: Vec<String> = sv.offline_hits.iter().filter(|h| h.kind == SearchHitKind::Track).map(|h| h.id.clone()).collect();
        (q, ids)
    });
    // Hits the listing holds too are skipped there, so up to `hits` more rows fill the list.
    let rows = (SHOWN + hits) as u64;
    after_render(cx, move |pages, cx| {
        pages.search.set_listing(listing);
        pages.search.want(0..rows, cx);
        if let Some((q, ids)) = ask {
            pages.want_offline(q, ids, rev, cx);
        }
    });
}

pub fn render_offline_section(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let q = app.search_view.committed_query.trim().to_lowercase();
    let matches = app.pages.offline.shown().filter(|_| !q.is_empty());
    let hits: &[Track] = matches.map_or(&[][..], |m| m.hits.as_slice());
    let albums: &[AlbumCardData] = matches.map_or(&[][..], |m| m.albums.as_slice());
    let artists: &[String] = matches.map_or(&[][..], |m| m.artists.as_slice());
    let (track_total, album_n) = offline_counts(app);
    let total_s = (track_total + album_n as u64).to_string();

    let section_hdr = div().mb(p.px(12.0)).flex().items_center().justify_between().child(
        div()
            .flex()
            .items_center()
            .gap(p.px(8.0))
            .child(icon_svg("folder", 14.0 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "search.section_offline").to_uppercase()))
            .child(
                div()
                    .px(p.px(7.0))
                    .py(p.px(1.5))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .text_size(p.text(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accent)
                    .child(total_s),
            ),
    );

    // Empty only once the listing answered: no flash of the empty state while it opens.
    if track_total == 0 && album_n == 0 && (q.is_empty() || app.pages.search.is_empty()) {
        return div()
            .w_full()
            .mb(p.px(24.0))
            .flex()
            .flex_col()
            .child(section_hdr)
            .child(
                div()
                    .w_full()
                    .px(p.px(16.0))
                    .py(p.px(18.0))
                    .rounded(p.r(12.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .text_size(p.text(13.0))
                    .text_color(p.muted)
                    .child(t(loc, "search.offline_empty")),
            )
            .into_any_element();
    }

    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();

    let mut block = div().w_full().mb(p.px(26.0)).flex().flex_col().child(section_hdr);

    if !artists.is_empty() {
        let artist_chips: Vec<AnyElement> = artists
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let n_click = name.clone();
                div()
                    .id(SharedString::from(format!("srch-art-{i}")))
                    .h(p.px(30.0))
                    .px(p.px(12.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                    .child(icon_svg("users", 12.5 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(name.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_artist_detail(&n_click, cx);
                        this.invalidate(crate::region_views::Dirty::Nav, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        block = block.child(div().mb(p.px(14.0)).flex().flex_wrap().gap(p.px(7.0)).children(artist_chips));
    }

    if !albums.is_empty() {
        let cols = app.layout.album_cols().clamp(2, 5);
        let gap = if app.layout.content_w < 640.0 { 12.0 } else { 16.0 };
        let card_h = app.layout.album_card_h(cols, gap);
        let mut cards: Vec<AnyElement> = albums
            .iter()
            .take(cols)
            .enumerate()
            .map(|(i, alb)| render_album_card((99, i), card_h, alb, (cur_id, is_live), app.rating(&crate::rating::album_key(&alb.key)), p, cx))
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        block = block.child(div().w_full().mb(p.px(16.0)).flex().gap(p.px(gap)).children(cards));
    }

    if track_total > 0 {
        let src = &app.pages.search;
        let listed = src.total().unwrap_or(0);
        let hit_ids: Arc<[String]> = hits.iter().map(|t| t.id.clone()).collect();
        let (from_hits, from_listing) = (Rc::new(PlayFrom::Hits(Arc::clone(&hit_ids))), Rc::new(PlayFrom::Listing(local_query(&q))));
        let mut rows: Vec<AnyElement> = hits.iter().take(SHOWN).map(|tr| render_offline_row(app, tr, &from_hits, p, cx)).collect();
        let mut n = 0;
        while rows.len() < SHOWN && n < listed {
            match src.row(n) {
                Some(tr) if hit_ids.contains(&tr.id) => {}
                Some(tr) => rows.push(render_offline_row(app, tr, &from_listing, p, cx)),
                None => rows.push(render_offline_placeholder(p)),
            }
            n += 1;
        }
        block = block.child(div().w_full().flex().flex_col().children(rows));
        if track_total > SHOWN as u64 {
            let more_n = (track_total - SHOWN as u64).to_string();
            block =
                block.child(div().mt(p.px(8.0)).text_size(p.text(11.8)).text_color(p.muted).child(tf(loc, "search.offline_more_tracks", &[("n", &more_n)])));
        }
    }

    block.into_any_element()
}
