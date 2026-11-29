use super::state::ArtistGroup;
use crate::album_card::{AlbumCardData, render_album_card};
use crate::cover::render_hero_backdrop;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::group_albums_refs;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::TableScope;
use crate::tracks::table_header::render_table_header;
use crate::tracks::table_row::render_track_table_row;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, MouseButton, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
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
    // The tracks' artist already carries any allowed catalog rename (placeholders only), so the page
    // agrees with the user's tags instead of showing a catalog name the tracks don't use.
    let display_name = grp.name.clone();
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

    let stacked = app.layout.album_detail_stacked();
    let hero_h = if stacked { 300.0 } else { 380.0 };
    let white = rgb(0xffffff);
    let verified = meta.is_some_and(|m| m.musicbrainz_id.is_some());
    let profile_lbl = t(loc, if busy { "artists.profile_busy" } else if meta.is_some() { "artists.profile_refresh" } else { "artists.profile_build" });

    let header_card = div()
        .relative().w_full().h(p.px(hero_h)).rounded(p.r(18.0)).overflow_hidden().bg(rgb(0x17151f))
        .child(render_hero_backdrop(backdrop.as_deref(), &grp.key, p.r(18.0)))
        // Bottom-heavy scrim so the name reads over any photo.
        .child(div().absolute().inset_0().rounded(p.r(18.0)).bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x0b0a1414), 0.0),
            linear_color_stop(rgba(0x0b0a14eb), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(18.0)).border(p.bw()).border_color(rgba(0xffffff1a)))
        .child(
            // In normal flow (not absolute): gpui gives absolutely placed text no width, so it ellipsizes to "…".
            div()
                .relative().size_full().px(p.px(if stacked { 20.0 } else { 36.0 })).pb(p.px(if stacked { 20.0 } else { 30.0 }))
                .flex().flex_col().justify_end().gap(p.px(6.0))
                .child(
                    div().flex().items_center().gap(p.px(7.0))
                        .when(verified, |el| el.child(
                            div().size(p.px(18.0)).rounded(p.r(999.0)).bg(rgb(0x3d91ff)).flex().items_center().justify_center()
                                .child(icon_svg("check", 11.0 * p.m.zoom, white)),
                        ))
                        .child(div().text_size(p.text(11.5)).font_weight(FontWeight::BOLD).text_color(white).child(kind_line)),
                )
                .child(
                    div().w_full().text_size(p.text(if stacked { 36.0 } else { 76.0 })).line_height(p.px(if stacked { 42.0 } else { 84.0 }))
                        .font_weight(FontWeight::EXTRA_BOLD).text_color(white).line_clamp(2).child(display_name),
                )
                .when_some(tagline, |el, tl| el.child(div().w_full().max_w(p.px(720.0)).text_size(p.text(14.0)).text_color(rgba(0xffffffd9)).line_clamp(1).child(tl)))
                .child(
                    div().flex().flex_wrap().items_center().gap(p.px(10.0))
                        .child(div().text_size(p.text(12.8)).text_color(rgba(0xffffffb3)).child(meta_line))
                        .children(genres.iter().take(3).map(|g| {
                            div().px(p.px(9.0)).py(p.px(2.5)).rounded(p.r(999.0)).bg(rgba(0xffffff1f))
                                .text_size(p.text(11.0)).font_weight(FontWeight::MEDIUM).text_color(white).child(g.clone())
                        })),
                ),
        )
        .when_some(photo_credit, |el, credit| {
            el.child(div().absolute().bottom(p.px(10.0)).right(p.px(14.0)).text_size(p.text(10.0)).text_color(rgba(0xffffff8c))
                .child(tf(loc, "artists.photo_credit", &[("credit", &credit)])))
        })
        .child(
            div()
                .id("art-detail-ai-bio")
                .absolute().top(p.px(16.0)).right(p.px(if stacked { 16.0 } else { 20.0 }))
                .h(p.px(30.0)).px(p.px(12.0)).rounded(p.r(999.0)).bg(rgba(0x0b0a1466)).border(p.bw()).border_color(rgba(0xffffff33))
                .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.bg(rgba(0x0b0a14a6)))
                .when(busy, |el| el.opacity(0.6))
                .child(icon_svg("sparkles", 13.5 * p.m.zoom, white))
                .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(white).child(profile_lbl))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(r) = req.borrow_mut().take() { this.generate_artist_metadata_ai(r, cx); }
                    cx.notify();
                })),
        );

    // Same action bar as the album page: one big play, then borderless icon actions.
    let icon_btn = |id: &'static str, icon: &'static str| {
        div()
            .id(id)
            .size(p.px(40.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(icon, 20.0 * p.m.zoom, p.subtle))
    };
    let action_bar = div()
        .w_full().px(p.px(8.0)).flex().flex_wrap().items_center().gap(p.px(12.0))
        .child(render_play_shuffle_pill(
            "art-detail", None, t(loc, "hero.play"), t(loc, "genres.shuffle"), true, p,
            move |this| this.start_queue(track_ids.clone(), 0, play_lbl.clone(), None),
            move |this| this.start_shuffled_queue(track_ids_shuf.clone(), shuf_lbl.clone(), None),
            cx,
        ))
        .child(icon_btn("art-detail-radio", "radio").icon_tip(t(loc, "tracks.orbit_radio"), p)
            .on_click(cx.listener(move |this, _, _, cx| { this.start_orbit_radio_from(&seed_id); cx.notify(); })))
        .child(div().ml_auto().child(crate::rating::render_rating(app, crate::rating::artist_key(&grp.key), 16.0, p, cx)));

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

    // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
    let table_rows = app.artists_view.table.visible_indices(&app.tracks, &app.session.liked, &app.session.ratings);
    let track_rows: Vec<AnyElement> = table_rows
        .iter()
        .filter_map(|&i| app.tracks.get(i))
        .enumerate()
        .map(|(n, tr)| {
            let is_cur = tr.id == cur_id;
            render_track_table_row(TableScope::Artist, tr, n + 1, None, is_cur, is_cur && is_live, app.session.liked.contains(&tr.id), app, p, cx)
        })
        .collect();

    let heading = |text: &str| div().text_size(p.text(22.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(text.to_string());
    // Spotify / Apple Music order: hero, actions, popular tracks, discography, then the long-form about.
    div()
        .relative().w_full().min_w(p.px(0.0)).pb(p.px(36.0)).flex().flex_col().gap(p.px(28.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).flex().flex_col().gap(p.px(18.0)).child(header_card).child(action_bar))
        .child(
            div().w_full().flex().flex_col().gap(p.px(10.0))
                .child(heading(t(loc, "nav.tracks")))
                .child(div().w_full().flex().flex_col().child(render_table_header(TableScope::Artist, app, p, cx)).children(track_rows)),
        )
        .when(!albums.is_empty(), |el| {
            el.child(
                div().w_full().flex().flex_col().gap(p.px(14.0))
                    .child(heading(t(loc, "artists.albums_section")))
                    .child(div().w_full().flex().flex_col().gap(p.px(18.0)).children(album_rows)),
            )
        })
        .child(
            div().w_full().flex().flex_col().gap(p.px(14.0))
                .child(heading(t(loc, "artists.about")))
                .child(profile_section),
        )
        .when(app.artists_view.table.popover.is_some(), |el| {
            el.child(deferred(
                div().id("artist-popover-backdrop").absolute().inset_0()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.artists_view.table.close_popovers(); cx.notify(); })),
            ).with_priority(2))
        })
        .into_any_element()
}
