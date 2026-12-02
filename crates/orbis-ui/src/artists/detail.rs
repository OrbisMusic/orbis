use super::state::ArtistIndexGroup;
use crate::album_card::render_album_card;
use crate::assets::icon_svg;
use crate::cover::{hero_height, render_hero_backdrop};
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::TableScope;
use crate::tracks::page_rows::render_page_table_rows;
use crate::tracks::page_rows::windowed_rows;
use crate::tracks::render_tracks_toolbar;
use crate::tracks::table_header::render_table_header;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div,
    linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};
use orbis_types::{ListenLaterKind, format_clock};

pub(crate) fn render_artist_detail(app: &OrbisApp, grp: &ArtistIndexGroup, all: &[ArtistIndexGroup], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let meta = app.engine_ui.meta.artist_meta.get(&grp.key);
    let busy = app.engine_ui.meta.busy_artists.contains(&grp.key);
    let page = app.detail_page(&format!("artist:{}", grp.key), &grp.tracks);
    let lead = &app.tracks[grp.lead];
    let (track_ids, track_ids_shuf) = (page.ids.clone(), page.ids.clone());
    let seed_id = lead.id.clone();
    let (play_lbl, shuf_lbl) = (grp.name.clone(), grp.name.clone());
    let total_secs = page.total_secs;
    let alb_n = grp.album_count.to_string();
    let tr_n = grp.tracks.len().to_string();
    let mut meta_bits = vec![tf(loc, "shelf.albums_count", &[("n", &alb_n)]), tf(loc, "modal.tracks_count", &[("n", &tr_n)]), format_clock(total_secs)];
    if let Some(span) = meta.and_then(|m| super::profile::active_span(m, loc)) {
        meta_bits.insert(0, span);
    }
    let meta_line = meta_bits.join("  ·  ");

    // Verified portrait first, else the lead album cover; both are local files.
    let portrait = meta.and_then(|m| m.image_path.as_deref()).map(std::path::PathBuf::from).filter(|p| p.is_file());
    let backdrop = portrait.clone().or_else(|| lead.cover_path.clone());
    // The tracks' artist already carries any allowed catalog rename (placeholders only), so the page
    // agrees with the user's tags instead of showing a catalog name the tracks don't use.
    let display_name = grp.name.clone();
    let tagline = meta.map(|m| m.tagline.trim().to_string()).filter(|s| !s.is_empty());
    let kind_line = [
        Some(t(loc, "artists.badge").to_string()),
        meta.and_then(|m| m.artist_type.clone()).map(|s| s.to_uppercase()),
        meta.and_then(|m| m.country.clone()).map(|s| s.to_uppercase()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("  ·  ");
    let genres: Vec<String> = meta
        .map(|m| if m.online_genres.is_empty() { m.genres.clone() } else { m.online_genres.clone() })
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| grp.genres.clone());
    let photo_credit = portrait.as_ref().and(meta).and_then(|m| m.image_credit.clone());

    let gen_key = grp.key.clone();

    let stacked = app.layout.album_detail_stacked();
    let hero_h = hero_height(stacked);
    let white = rgb(0xffffff);
    let verified = meta.is_some_and(|m| m.musicbrainz_id.is_some());
    let profile_lbl = t(
        loc,
        if busy {
            "artists.profile_busy"
        } else if meta.is_some() {
            "artists.profile_refresh"
        } else {
            "artists.profile_build"
        },
    );

    let header_card = div()
        .relative()
        .w_full()
        .h(p.px(hero_h))
        .rounded(p.r(18.0))
        .overflow_hidden()
        .bg(rgb(0x17151f))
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
                .relative()
                .size_full()
                .px(p.px(if stacked { 20.0 } else { 36.0 }))
                .pb(p.px(if stacked { 32.0 } else { 40.0 }))
                .flex()
                .flex_col()
                .justify_end()
                .gap(p.px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .when(verified, |el| {
                            el.child(div().size(p.px(18.0)).rounded(p.r(999.0)).bg(rgb(0x3d91ff)).flex().items_center().justify_center().child(icon_svg(
                                "check",
                                11.0 * p.m.zoom,
                                white,
                            )))
                        })
                        .child(div().text_size(p.text(11.5)).font_weight(FontWeight::BOLD).text_color(white).child(kind_line)),
                )
                .child(
                    div()
                        .w_full()
                        .text_size(p.text(if stacked { 36.0 } else { 76.0 }))
                        .line_height(p.px(if stacked { 42.0 } else { 84.0 }))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(white)
                        .line_clamp(2)
                        .child(display_name),
                )
                .when_some(tagline, |el, tl| {
                    el.child(div().w_full().max_w(p.px(720.0)).text_size(p.text(14.0)).text_color(rgba(0xffffffd9)).line_clamp(1).child(tl))
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(div().text_size(p.text(12.8)).text_color(rgba(0xffffffb3)).child(meta_line))
                        .children(genres.iter().take(3).map(|g| {
                            div()
                                .px(p.px(9.0))
                                .py(p.px(2.5))
                                .rounded(p.r(999.0))
                                .bg(rgba(0xffffff1f))
                                .text_size(p.text(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(white)
                                .child(g.clone())
                        })),
                ),
        )
        .when_some(photo_credit, |el, credit| {
            el.child(div().absolute().bottom(p.px(10.0)).right(p.px(14.0)).text_size(p.text(10.0)).text_color(rgba(0xffffff8c)).child(tf(
                loc,
                "artists.photo_credit",
                &[("credit", &credit)],
            )))
        })
        .child(
            div()
                .id("art-detail-ai-bio")
                .absolute()
                .top(p.px(16.0))
                .right(p.px(if stacked { 16.0 } else { 20.0 }))
                .h(p.px(30.0))
                .px(p.px(12.0))
                .rounded(p.r(999.0))
                .bg(rgba(0x0b0a1466))
                .border(p.bw())
                .border_color(rgba(0xffffff33))
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0x0b0a14a6)))
                .when(busy, |el| el.opacity(0.6))
                .child(icon_svg("sparkles", 13.5 * p.m.zoom, white))
                .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(white).child(profile_lbl))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // Built on click, not per frame: it copies every album and title of the artist.
                    if let Some(r) = this.artist_gen_request(&gen_key) {
                        this.generate_artist_metadata_ai(r, cx);
                    }
                    cx.notify();
                })),
        );

    // Same action bar as the album page: one big play, then borderless icon actions.
    let icon_btn = |id: &'static str, icon: &'static str, on: bool| {
        div()
            .id(id)
            .size(p.px(40.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(icon, 20.0 * p.m.zoom, if on { p.accent } else { p.subtle }))
    };
    let about_tab = app.artists_view.about_tab;
    // Same actions as the album page; like / playlist act on the lead track there too.
    let liked = page.any_liked;
    let in_later = app.is_in_listen_later(ListenLaterKind::Artist, &grp.name.trim().to_lowercase());
    let (lead_like, lead_pl, later_name) = (lead.id.clone(), lead.id.clone(), grp.name.clone());
    let rm_ids = page.ids.clone();
    let action_btns = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(12.0))
        .child(render_play_shuffle_pill(
            "art-detail",
            None,
            t(loc, "hero.play"),
            t(loc, "genres.shuffle"),
            true,
            p,
            move |this| this.start_queue(track_ids.to_vec(), 0, play_lbl.clone(), None),
            move |this| this.start_shuffled_queue(track_ids_shuf.to_vec(), shuf_lbl.clone(), None),
            cx,
        ))
        .child(
            icon_btn("art-detail-like", if liked { "heart-fill" } else { "heart" }, liked)
                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&lead_like);
                    cx.notify();
                })),
        )
        .child(
            icon_btn("art-detail-later", "clock-check", in_later)
                .icon_tip(t(loc, if in_later { "later.remove_artist" } else { "later.add_artist" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_listen_later_artist(&later_name);
                    cx.notify();
                })),
        )
        .child(icon_btn("art-detail-pl", "plus", false).icon_tip(t(loc, "modal.add_to_playlist"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.modal = Some(ModalKind::AddToPlaylist(lead_pl.clone()));
            cx.notify();
        })))
        .child(icon_btn("art-detail-radio", "radio", false).icon_tip(t(loc, "tracks.orbit_radio"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.start_orbit_radio_from(&seed_id);
            cx.notify();
        })))
        .child(crate::popover_menu::detail_menu(
            app,
            "art-detail-more",
            40.0,
            false,
            lead.audio_path.clone(),
            t(loc, "library.remove_artist").into(),
            rm_ids,
            Vec::new(),
            p,
            cx,
        ));
    // flex_1 left group instead of ml_auto: auto margins in a wrapping row left the rating short of the edge.
    let action_bar = div()
        .pl(p.px(8.0))
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(action_btns.flex_1().min_w(p.px(0.0)))
        .child(div().flex_shrink_0().child(crate::rating::render_rating(app, crate::rating::artist_key(&grp.key), 16.0, p, cx)));
    let header_card = div().relative().pb(p.px(18.0)).child(header_card).child(crate::view_controls::render_hero_tab_pill(
        "art",
        [t(loc, "artists.tab_overview"), t(loc, "artists.about")],
        about_tab,
        p,
        |this, about| this.artists_view.about_tab = about,
        cx,
    ));

    let profile_section = match meta {
        Some(m) => super::profile::render_profile(app, m, all, p, cx),
        None => super::profile::render_profile_cta(busy, loc, p),
    };

    let albums = &page.albums;
    let cols = app.layout.album_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);
    // Same row height as the Albums grid, so a prolific artist's discography windows the same way.
    let row_h = p.px(card_h + 44.0) + p.text((13.8 + 12.2) * 1.618);
    let album_rows = windowed_rows(&app.artists_view.albums_window, albums.len().div_ceil(cols), row_h, |r_idx| {
        let mut items: Vec<AnyElement> = albums[r_idx * cols..((r_idx + 1) * cols).min(albums.len())]
            .iter()
            .enumerate()
            .map(|(c_idx, a)| {
                let card = a.card(&app.tracks, |lead| format!("{} · {}-bit", lead.format, lead.bit_depth));
                render_album_card((r_idx, c_idx), card_h, &card, (cur_id, is_live), app.rating(&crate::rating::album_key(&card.key)), p, cx)
            })
            .collect();
        items.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        div().w_full().h(row_h).flex().gap(p.px(gap)).children(items).into_any_element()
    });

    // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
    let table_rows = app.table_rows(&app.artists_view.table);
    let track_rows =
        render_page_table_rows(TableScope::Artist, table_rows.len(), |n| table_rows.get(n).and_then(|&i| app.tracks.get(i)).map(|tr| (tr, None)), app, p, cx);

    let heading = |text: &str| div().text_size(p.text(22.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(text.to_string());
    // Overview tab: tracks then discography; About tab: the long-form profile.
    div()
        .relative()
        .w_full()
        .min_w(p.px(0.0))
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(28.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).flex().flex_col().gap(p.px(18.0)).child(header_card).child(action_bar))
        .when(about_tab, |el| el.child(profile_section))
        .when(!about_tab, |el| {
            el.child(
                div().flex().flex_col().gap(p.px(10.0)).child(heading(t(loc, "nav.tracks"))).child(
                    div()
                        .flex()
                        .flex_col()
                        .child(render_tracks_toolbar(TableScope::Artist, app, p, cx))
                        .child(render_table_header(TableScope::Artist, app, p, cx))
                        .child(track_rows),
                ),
            )
        })
        .when(!about_tab && !albums.is_empty(), |el| {
            el.child(div().w_full().flex().flex_col().gap(p.px(14.0)).child(heading(t(loc, "artists.albums_section"))).child(album_rows))
        })
        .when(app.artists_view.table.popover.is_some(), |el| {
            el.child(
                deferred(div().id("artist-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.artists_view.table.close_popovers();
                        cx.notify();
                    }),
                ))
                .with_priority(2),
            )
        })
        .into_any_element()
}
