use crate::album_card::{AlbumCardData, render_album_card};
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::library_logic::{group_albums, track_matches_query};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{SearchHitKind, Track, format_clock};
use std::collections::HashSet;

pub struct OfflineMatches<'a> {
    pub tracks: Vec<&'a Track>,
    pub albums: Vec<AlbumCardData>,
    pub artists: Vec<String>,
}

pub fn collect_offline_matches<'a>(app: &'a OrbisApp, query: &str) -> OfflineMatches<'a> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return OfflineMatches { tracks: Vec::new(), albums: Vec::new(), artists: Vec::new() };
    }
    let mut seen_ids = HashSet::new();
    let mut tracks: Vec<&Track> = Vec::new();
    for hit in &app.search_view.offline_hits {
        if hit.kind == SearchHitKind::Track
            && let Some(tr) = app.track_by_id(&hit.id)
            && seen_ids.insert(tr.id.as_str())
        {
            tracks.push(tr);
        }
    }
    for tr in &app.tracks {
        if track_matches_query(tr, &q) && seen_ids.insert(tr.id.as_str()) {
            tracks.push(tr);
        }
    }

    let albums: Vec<AlbumCardData> = group_albums(&app.tracks)
        .into_iter()
        .filter(|g| {
            g.lead.album.to_lowercase().contains(&q)
                || g.lead.artist.to_lowercase().contains(&q)
                || g.tracks.iter().any(|t| t.title.to_lowercase().contains(&q))
        })
        .take(6)
        .map(|g| AlbumCardData {
            key: g.key,
            lead_id: g.lead.id.clone(),
            album: g.lead.album.clone(),
            artist: g.lead.artist.clone(),
            cover_path: g.lead.cover_path.clone(),
            track_ids: g.tracks.iter().map(|t| t.id.clone()).collect(),
        })
        .collect();

    let mut artist_seen = HashSet::new();
    let mut artists = Vec::new();
    for tr in &tracks {
        let low = tr.artist.to_lowercase();
        if low.contains(&q) && artist_seen.insert(low) {
            artists.push(tr.artist.clone());
            if artists.len() >= 8 { break; }
        }
    }
    OfflineMatches { tracks, albums, artists }
}

pub fn render_offline_section(
    app: &OrbisApp,
    matches: &OfflineMatches<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let total = matches.tracks.len() + matches.albums.len();
    let total_s = total.to_string();

    let section_hdr = div()
        .mb(px(12.0)).flex().items_center().justify_between()
        .child(
            div().flex().items_center().gap(px(8.0))
                .child(icon_svg("folder", 14.0, p.accent))
                .child(div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "search.section_offline").to_uppercase()))
                .child(div().px(px(7.0)).py(px(1.5)).rounded(px(999.0)).bg(p.badge_bg).text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(total_s)),
        );

    if total == 0 {
        return div()
            .w_full().mb(px(24.0)).flex().flex_col()
            .child(section_hdr)
            .child(
                div().w_full().px(px(16.0)).py(px(18.0)).rounded(px(12.0)).bg(p.card).border_1().border_color(p.edge)
                    .text_size(px(13.0)).text_color(p.muted).child(t(loc, "search.offline_empty")),
            )
            .into_any_element();
    }

    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();

    let mut block = div().w_full().mb(px(26.0)).flex().flex_col().child(section_hdr);

    if !matches.artists.is_empty() {
        let artist_chips: Vec<AnyElement> = matches.artists.iter().enumerate().map(|(i, name)| {
            let n_click = name.clone();
            div()
                .id(SharedString::from(format!("srch-art-{i}")))
                .h(px(30.0)).px(px(12.0)).rounded(px(999.0)).bg(p.card).border_1().border_color(p.edge)
                .flex().items_center().gap(px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(icon_svg("users", 12.5, p.accent))
                .child(div().text_size(px(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(name.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_artist_detail(&n_click);
                    cx.notify();
                }))
                .into_any_element()
        }).collect();
        block = block.child(div().mb(px(14.0)).flex().flex_wrap().gap(px(7.0)).children(artist_chips));
    }

    if !matches.albums.is_empty() {
        let cols = app.layout.album_cols().clamp(2, 5);
        let gap = if app.layout.content_w < 640.0 { 12.0 } else { 16.0 };
        let card_h = app.layout.album_card_h(cols, gap);
        let shown: Vec<&AlbumCardData> = matches.albums.iter().take(cols).collect();
        let mut cards: Vec<AnyElement> = shown.iter().enumerate()
            .map(|(i, alb)| render_album_card((99, i), card_h, alb, cur_id, is_live, p, cx))
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(px(0.0)).into_any_element());
        block = block.child(div().w_full().mb(px(16.0)).flex().gap(px(gap)).children(cards));
    }

    if !matches.tracks.is_empty() {
        let liked: HashSet<&str> = app.session.liked.iter().map(String::as_str).collect();
        let all_ids: Vec<String> = matches.tracks.iter().map(|t| t.id.clone()).collect();
        let track_rows: Vec<AnyElement> = matches.tracks.iter().take(10).enumerate().map(|(i, tr)| {
            let row_key = format!("srch-off-{}", tr.id);
            let hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
            let is_cur = tr.id == cur_id;
            let playing = is_cur && is_live;
            let is_liked = liked.contains(tr.id.as_str());
            let (tid_play, tid_click, tid_like) = (tr.id.clone(), tr.id.clone(), tr.id.clone());
            let queue_ids = all_ids.clone();
            let q_copy = all_ids.clone();
            let fmt_meta = format!("{} · {}:{:02}", tr.format, (tr.duration as u64) / 60, (tr.duration as u64) % 60);

            div()
                .id(SharedString::from(row_key.clone()))
                .relative().w_full().px(px(12.0)).py(px(8.0)).rounded(px(10.0))
                .bg(if is_cur { p.active_bg } else if hovered { p.card } else { p.canvas })
                .border_b_1().border_color(p.row_border)
                .flex().items_center().justify_between().gap(px(12.0)).cursor_pointer()
                .on_hover(bind_row_hover(row_key.clone(), cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let pos = q_copy.iter().position(|x| x == &tid_click).unwrap_or(0);
                    this.start_queue(q_copy.clone(), pos, t(this.session.locale, "search.title"), None);
                    cx.notify();
                }))
                .child(
                    div().flex_1().min_w(px(0.0)).flex().items_center().gap(px(11.0))
                        .child(
                            div().relative().size(px(40.0)).rounded(px(7.0)).overflow_hidden().bg(p.card).flex_shrink_0()
                                .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 18.0, 7.0))
                                .child(corner_mask(7.0, if is_cur { p.active_bg } else { p.canvas })),
                        )
                        .child(
                            div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(1.5))
                                .child(div().text_size(px(13.6)).font_weight(FontWeight::MEDIUM).text_color(if is_cur { p.accent } else { p.ink }).truncate().child(tr.title.clone()))
                                .child(div().text_size(px(11.8)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                        ),
                )
                .child(
                    div().flex_shrink_0().flex().items_center().gap(px(10.0))
                        .child(div().px(px(7.0)).py(px(2.0)).rounded(px(6.0)).bg(p.badge_bg).text_size(px(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(tr.format.clone()))
                        .child(div().w(px(42.0)).text_size(px(11.8)).text_color(p.muted).child(if fmt_meta.is_empty() { String::new() } else { format_clock(tr.duration) }))
                        .child(
                            div().id(SharedString::from(format!("srch-like-{i}"))).size(px(26.0)).rounded(px(999.0))
                                .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                                .child(icon_svg(if is_liked { "heart-fill" } else { "heart" }, 13.5, if is_liked { p.accent } else { p.muted }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_like(&tid_like);
                                    cx.notify();
                                })),
                        ),
                )
                .when(hovered, |el| {
                    el.child(render_row_hover_actions(&row_key, &tr.id, playing, 46.0, move |a| {
                        let pos = queue_ids.iter().position(|x| x == &tid_play).unwrap_or(0);
                        a.start_queue(queue_ids.clone(), pos, t(a.session.locale, "search.title"), None);
                    }, app, p, cx))
                })
                .into_any_element()
        }).collect();

        block = block.child(div().w_full().flex().flex_col().children(track_rows));
        if matches.tracks.len() > 10 {
            let more_n = (matches.tracks.len() - 10).to_string();
            block = block.child(
                div().mt(px(8.0)).text_size(px(11.8)).text_color(p.muted)
                    .child(tf(loc, "search.offline_more_tracks", &[("n", &more_n)])),
            );
        }
    }

    block.into_any_element()
}
