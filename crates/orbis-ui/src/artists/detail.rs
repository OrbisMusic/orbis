use super::card::render_artist_avatar;
use super::state::ArtistGroup;
use crate::album_card::{AlbumCardData, render_album_card};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::group_albums_refs;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::format_clock;

pub(crate) fn render_artist_detail(app: &OrbisApp, grp: &ArtistGroup<'_>, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let track_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
    let track_ids_shuf = track_ids.clone();
    let seed_id = grp.lead.id.clone();
    let (play_lbl, shuf_lbl) = (grp.name.clone(), grp.name.clone());
    let total_secs: f64 = grp.tracks.iter().map(|t| t.duration).sum();
    let alb_n = grp.album_count.to_string();
    let tr_n = grp.tracks.len().to_string();
    let meta_line = format!(
        "{} · {} · {}",
        tf(loc, "shelf.albums_count", &[("n", &alb_n)]),
        tf(loc, "modal.tracks_count", &[("n", &tr_n)]),
        format_clock(total_secs),
    );
    let ai_bio_prompt = format!(
        "Write a concise audiophile artist profile for '{}' (genres: {}, {} albums, {} tracks in my library). Highlight musical signature, key influences, and best listening notes.",
        grp.name, grp.genres.join(", "), grp.album_count, grp.tracks.len(),
    );

    let genre_pills: Vec<AnyElement> = grp.genres.iter().take(3).map(|g| {
        div()
            .px(p.px(8.5)).py(p.px(2.5)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
            .text_size(p.text(10.6)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(g.clone())
            .into_any_element()
    }).collect();

    let stacked = app.layout.album_detail_stacked();
    let avatar_sz = if stacked { 120.0 } else { 156.0 };

    let header_card = div()
        .relative()
        .w_full().p(p.px(if stacked { 16.0 } else { 22.0 })).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(render_artist_avatar(&grp.monogram, &grp.lead.id, grp.lead.cover_path.as_deref(), avatar_sz, p))
        .child(
            div()
                .flex_1().min_w(p.px(0.0)).w_full().flex().flex_col().gap(p.px(10.0))
                .child(
                    div().flex().flex_wrap().items_center().gap(p.px(8.0)).when(!stacked, |el| el.pr(p.px(250.0)))
                        .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "artists.badge")))
                        .children(genre_pills),
                )
                .child(div().text_size(p.text(if stacked { 24.0 } else { 30.0 })).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(grp.name.clone()))
                .child(div().text_size(p.text(13.2)).text_color(p.subtle).truncate().child(meta_line))
                .child(
                    div().mt(p.px(4.0)).flex().flex_wrap().items_center().gap(p.px(10.0))
                        .child(
                            div()
                                .id("art-detail-play")
                                .h(p.px(38.0)).px(p.px(18.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                                .flex().items_center().gap(p.px(8.0)).cursor_pointer().hover(|s| s.opacity(0.9))
                                .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "artists.play_artist")))
                                .on_click(cx.listener(move |this, _, _, cx| { this.start_queue(track_ids.clone(), 0, play_lbl.clone(), None); cx.notify(); })),
                        )
                        .child(
                            div()
                                .id("art-detail-shuffle")
                                .h(p.px(38.0)).px(p.px(15.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.ink))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.shuffle")))
                                .on_click(cx.listener(move |this, _, _, cx| { this.start_shuffled_queue(track_ids_shuf.clone(), shuf_lbl.clone(), None); cx.notify(); })),
                        )
                        .child(
                            div()
                                .id("art-detail-radio")
                                .h(p.px(38.0)).px(p.px(15.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("radio", 13.5 * p.m.zoom, p.accent))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "queue.radio_title")))
                                .on_click(cx.listener(move |this, _, _, cx| { this.start_orbit_radio_from(&seed_id); cx.notify(); })),
                        )
                        .child(div().ml(p.px(4.0)).child(crate::rating::render_rating(app, crate::rating::artist_key(&grp.key), 16.0, p, cx))),
                ),
        )
        .child(
            div()
                .absolute().top(p.px(if stacked { 16.0 } else { 18.0 })).right(p.px(if stacked { 16.0 } else { 20.0 }))
                .flex().items_center().gap(p.px(8.0))
                .child(
                    div()
                        .id("art-back-btn")
                        .h(p.px(30.0)).pl(p.px(9.0)).pr(p.px(12.0)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                        .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.subtle))
                        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "artists.title")))
                        .on_click(cx.listener(|this, _, _, cx| { this.artists_view.selected_artist = None; cx.notify(); })),
                )
                .child(
                    div()
                        .id("art-detail-ai-bio")
                        .h(p.px(30.0)).px(p.px(12.0)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                        .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 13.5 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "artists.ai_bio")))
                        .on_click(cx.listener(move |this, _, _, cx| { this.ask_ai_with_prompt(ai_bio_prompt.clone(), true, cx); cx.notify(); })),
                ),
        );

    let albums: Vec<AlbumCardData> = group_albums_refs(&grp.tracks)
        .into_iter()
        .map(|g| {
            let lead = g.tracks.iter().copied().find(|t| t.cover_path.is_some()).unwrap_or(g.lead);
            AlbumCardData {
                key: g.key,
                lead_id: lead.id.clone(),
                album: lead.album.clone(),
                artist: format!("{} · {}-bit", lead.format, lead.bit_depth),
                cover_path: lead.cover_path.clone(),
                track_ids: g.tracks.iter().map(|t| t.id.clone()).collect(),
            }
        })
        .collect();
    let cols = app.layout.album_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);
    let album_rows: Vec<AnyElement> = albums
        .chunks(cols)
        .enumerate()
        .map(|(r_idx, chunk)| {
            let mut items: Vec<AnyElement> = chunk
                .iter()
                .enumerate()
                .map(|(c_idx, card)| render_album_card((r_idx, c_idx), card_h, card, (cur_id, is_live), app.rating(&crate::rating::album_key(&card.key)), p, cx))
                .collect();
            items.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
            div().w_full().flex().gap(p.px(gap)).children(items).into_any_element()
        })
        .collect();

    let show_album_col = app.layout.show_track_row_album();
    let track_rows: Vec<AnyElement> = grp
        .tracks
        .iter()
        .enumerate()
        .map(|(idx, tr)| render_track_row(app, tr, &format!("art-pg-tr-{idx}-{}", tr.id), None, show_album_col, p, cx))
        .collect();

    div()
        .w_full().min_w(p.px(0.0)).pb(p.px(36.0)).flex().flex_col().gap(p.px(24.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(header_card))
        .when(!albums.is_empty(), |el| {
            el.child(
                div().w_full().flex().flex_col().gap(p.px(12.0))
                    .child(div().text_size(p.text(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "artists.albums_section")))
                    .child(div().w_full().flex().flex_col().gap(p.px(18.0)).children(album_rows)),
            )
        })
        .child(
            div().w_full().flex().flex_col().gap(p.px(10.0))
                .child(div().text_size(p.text(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.tracks")))
                .child(div().w_full().border_t(p.bw()).border_color(p.edge).children(track_rows)),
        )
        .into_any_element()
}
