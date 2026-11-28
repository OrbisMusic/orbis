use super::card::render_artist_avatar;
use super::state::ArtistGroup;
use crate::album_card::{AlbumCardData, render_album_card};
use crate::cover::render_hero_backdrop;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::group_albums_refs;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};
use orbis_types::format_clock;

pub(crate) fn render_artist_detail(app: &OrbisApp, grp: &ArtistGroup<'_>, all: &[ArtistGroup<'_>], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let meta = app.engine_ui.meta.artist_meta.get(&grp.key);
    let busy = app.engine_ui.meta.busy_artists.contains(&grp.key);
    let track_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
    let track_ids_shuf = track_ids.clone();
    let seed_id = grp.lead.id.clone();
    let (play_lbl, shuf_lbl) = (grp.name.clone(), grp.name.clone());
    let total_secs: f64 = grp.tracks.iter().map(|t| t.duration).sum();
    let alb_n = grp.album_count.to_string();
    let tr_n = grp.tracks.len().to_string();
    let mut meta_bits = vec![
        tf(loc, "shelf.albums_count", &[("n", &alb_n)]),
        tf(loc, "modal.tracks_count", &[("n", &tr_n)]),
        format_clock(total_secs),
    ];
    if let Some(span) = meta.and_then(|m| super::profile::active_span(m, loc)) {
        meta_bits.insert(0, span);
    }
    let meta_line = meta_bits.join("  ·  ");

    // Verified portrait first, else the lead album cover; both are local files.
    let portrait = meta.and_then(|m| m.image_path.as_deref()).map(std::path::PathBuf::from).filter(|p| p.is_file());
    let backdrop = portrait.clone().or_else(|| grp.lead.cover_path.clone());
    let display_name = meta.and_then(|m| m.canonical_name.clone()).unwrap_or_else(|| grp.name.clone());
    let tagline = meta.map(|m| m.tagline.trim().to_string()).filter(|s| !s.is_empty());
    let kind_line = [Some(t(loc, "artists.badge").to_string()), meta.and_then(|m| m.artist_type.clone()).map(|s| s.to_uppercase()), meta.and_then(|m| m.country.clone()).map(|s| s.to_uppercase())]
        .into_iter().flatten().collect::<Vec<_>>().join("  ·  ");
    let genres: Vec<String> = meta.map(|m| if m.online_genres.is_empty() { m.genres.clone() } else { m.online_genres.clone() })
        .filter(|g| !g.is_empty()).unwrap_or_else(|| grp.genres.clone());
    let photo_credit = portrait.as_ref().and(meta).and_then(|m| m.image_credit.clone());

    let gen_req = || crate::metadata_actions::ArtistGenRequest {
        key: grp.key.clone(),
        name: grp.name.clone(),
        genres: grp.genres.clone(),
        albums: {
            let mut a: Vec<String> = grp.tracks.iter().map(|t| t.album.clone()).collect();
            a.sort();
            a.dedup();
            a
        },
        track_titles: grp.tracks.iter().map(|t| t.title.clone()).collect(),
    };
    let req = std::cell::RefCell::new(Some(gen_req()));

    let genre_pills: Vec<AnyElement> = genres.iter().take(5).map(|g| {
        div()
            .px(p.px(10.0)).py(p.px(3.5)).rounded(p.r(999.0)).bg(rgba(0xffffff1f)).border(p.bw()).border_color(rgba(0xffffff33))
            .text_size(p.text(11.2)).font_weight(FontWeight::MEDIUM).text_color(rgb(0xf4f1fa)).child(g.clone())
            .into_any_element()
    }).collect();

    let stacked = app.layout.album_detail_stacked();
    let avatar_sz = if stacked { 112.0 } else { 168.0 };
    let hero_h = if stacked { 300.0 } else { 340.0 };
    let glass_btn = |id: &'static str, icon: &'static str, label: &str| {
        div()
            .id(id)
            .h(p.px(40.0)).px(p.px(16.0)).rounded(p.r(999.0)).bg(rgba(0xffffff1a)).border(p.bw()).border_color(rgba(0xffffff40))
            .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(rgba(0xffffff33)))
            .child(icon_svg(icon, 13.5 * p.m.zoom, rgb(0xffffff)))
            .child(div().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(rgb(0xffffff)).child(label.to_string()))
    };
    let profile_lbl = t(loc, if busy { "artists.profile_busy" } else if meta.is_some() { "artists.profile_refresh" } else { "artists.profile_build" });

    let header_card = div()
        .relative().w_full().min_h(p.px(hero_h)).rounded(p.r(16.0)).overflow_hidden().bg(rgb(0x17151f))
        .child(render_hero_backdrop(backdrop.as_deref(), &grp.key, p.r(16.0)))
        .child(div().absolute().inset_0().rounded(p.r(16.0)).bg(linear_gradient(
            if stacked { 180.0 } else { 90.0 },
            linear_color_stop(rgba(0x0b0a14eb), 0.0),
            linear_color_stop(rgba(0x0b0a1452), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(16.0)).border(p.bw()).border_color(rgba(0xffffff1a)))
        .child(
            div()
                .relative().w_full().min_h(p.px(hero_h)).p(p.px(if stacked { 20.0 } else { 32.0 })).pt(p.px(56.0))
                .flex()
                .when(stacked, |el| el.flex_col().items_start().justify_end().gap(p.px(16.0)))
                .when(!stacked, |el| el.items_center().gap(p.px(28.0)))
                .child(
                    div().rounded(p.r(999.0)).border(p.px(3.0)).border_color(rgba(0xffffff4d)).shadow_lg().flex_shrink_0()
                        .child(render_artist_avatar(&grp.monogram, &grp.lead.id, portrait.as_deref().or(grp.lead.cover_path.as_deref()), avatar_sz, p)),
                )
                .child(
                    div()
                        .flex_1().min_w(p.px(0.0)).w_full().flex().flex_col().gap(p.px(8.0))
                        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xc9bff0)).child(kind_line))
                        .child(div().text_size(p.text(if stacked { 30.0 } else { 46.0 })).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xffffff)).truncate().child(display_name))
                        .when_some(tagline, |el, tl| el.child(div().max_w(p.px(640.0)).text_size(p.text(14.4)).italic().text_color(rgb(0xe6e1f2)).child(tl)))
                        .child(div().text_size(p.text(12.6)).text_color(rgb(0xc4bdd2)).child(meta_line))
                        .when(!genre_pills.is_empty(), |el| el.child(div().flex().flex_wrap().gap(p.px(7.0)).children(genre_pills)))
                        .child(
                            div().mt(p.px(8.0)).flex().flex_wrap().items_center().gap(p.px(10.0))
                                .child(
                                    div()
                                        .id("art-detail-play")
                                        .h(p.px(40.0)).px(p.px(20.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                                        .flex().items_center().gap(p.px(8.0)).cursor_pointer().hover(|s| s.opacity(0.9))
                                        .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "artists.play_artist")))
                                        .on_click(cx.listener(move |this, _, _, cx| { this.start_queue(track_ids.clone(), 0, play_lbl.clone(), None); cx.notify(); })),
                                )
                                .child(glass_btn("art-detail-shuffle", "shuffle", t(loc, "genres.shuffle"))
                                    .on_click(cx.listener(move |this, _, _, cx| { this.start_shuffled_queue(track_ids_shuf.clone(), shuf_lbl.clone(), None); cx.notify(); })))
                                .child(glass_btn("art-detail-radio", "radio", t(loc, "queue.radio_title"))
                                    .on_click(cx.listener(move |this, _, _, cx| { this.start_orbit_radio_from(&seed_id); cx.notify(); })))
                                .child(div().ml(p.px(4.0)).child(crate::rating::render_rating(app, crate::rating::artist_key(&grp.key), 16.0, p, cx))),
                        ),
                ),
        )
        .when_some(photo_credit, |el, credit| {
            el.child(div().absolute().bottom(p.px(10.0)).right(p.px(14.0)).text_size(p.text(10.0)).text_color(rgba(0xffffff8c))
                .child(tf(loc, "artists.photo_credit", &[("credit", &credit)])))
        })
        // AI action sits beside Back (same layout as album detail); the rating stays last in the action row.
        .child(
            div()
                .absolute().top(p.px(16.0)).right(p.px(if stacked { 16.0 } else { 20.0 }))
                .flex().items_center().gap(p.px(8.0))
                .child(
                    div()
                        .id("art-back-btn")
                        .h(p.px(30.0)).pl(p.px(9.0)).pr(p.px(12.0)).rounded(p.r(999.0)).bg(rgba(0x0b0a1466)).border(p.bw()).border_color(rgba(0xffffff33))
                        .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.bg(rgba(0x0b0a14a6)))
                        .child(icon_svg("chevron-left", 14.0 * p.m.zoom, rgb(0xffffff)))
                        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(rgb(0xffffff)).child(t(loc, "artists.title")))
                        .on_click(cx.listener(|this, _, _, cx| { this.artists_view.selected_artist = None; cx.notify(); })),
                )
                .child(
                    div()
                        .id("art-detail-ai-bio")
                        .h(p.px(30.0)).px(p.px(12.0)).rounded(p.r(999.0)).bg(rgba(0x0b0a1466)).border(p.bw()).border_color(rgba(0xffffff33))
                        .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.bg(rgba(0x0b0a14a6)))
                        .when(busy, |el| el.opacity(0.6))
                        .child(icon_svg("sparkles", 13.5 * p.m.zoom, rgb(0xffffff)))
                        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xffffff)).child(profile_lbl))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(r) = req.borrow_mut().take() { this.generate_artist_metadata_ai(r, cx); }
                            cx.notify();
                        })),
                ),
        );

    let profile_section = match meta {
        Some(m) => super::profile::render_profile(app, m, all, p, cx),
        None => super::profile::render_profile_cta(busy, loc, p),
    };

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
        .child(profile_section)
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
