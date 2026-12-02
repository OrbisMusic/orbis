use crate::album_card::render_album_card;
use crate::assets::icon_svg;
use crate::cover::render_genre_cover;
use crate::genre_catalog::lookup_genre_meta;
use crate::i18n::{t, tf};
use crate::library_logic::GenreIndexGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::TableScope;
use crate::tracks::page_rows::render_page_table_rows;
use crate::tracks::render_tracks_toolbar;
use crate::tracks::table_header::render_table_header;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div,
    linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};

pub fn render_genre_detail(app: &OrbisApp, group: &GenreIndexGroup, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let has_tracks = !group.tracks.is_empty();
    let page = app.detail_page(&format!("genre:{}", group.name), &group.tracks);
    let albums = &page.albums;
    let (ids, ids_shuf) = (page.ids.clone(), page.ids.clone());
    let (genre_play, genre_shuf) = (group.name.clone(), group.name.clone());
    let seed = format!("genre-{}", group.name.to_lowercase());
    let lead_cover = group.lead.and_then(|i| app.tracks[i].cover_path.as_deref());
    let (alb_n, tr_n) = (albums.len().to_string(), group.tracks.len().to_string());
    let tracks_lbl = tf(loc, "modal.tracks_count", &[("n", &tr_n)]);
    let meta_counts = if albums.is_empty() { tracks_lbl } else { format!("{} · {tracks_lbl}", tf(loc, "shelf.albums_count", &[("n", &alb_n)])) };

    let genre_meta = lookup_genre_meta(&group.name);
    let summary = genre_meta.map(|m| t(loc, m.summary).to_string()).unwrap_or_else(|| tf(loc, "genres.fallback_bio", &[("name", &group.name)]));
    let detail = genre_meta.map(|m| t(loc, m.detail));
    let traits = genre_meta.map(|m| m.traits).unwrap_or(&[]);
    // shortcut: estimates line count from ~0.5em glyph width instead of measuring text; swap for a measured
    // height if the toggle shows up wrongly on unusual fonts or scripts.
    let chars_per_line = ((app.layout.content_w - 51.0).min(860.0) / (13.6 * 0.5)).max(1.0) as usize;
    let can_toggle = has_tracks && detail.is_some_and(|d| d.chars().count() > 2 * chars_per_line);
    let expanded = !can_toggle || app.genre_bio_expanded;

    let hero_actions = if has_tracks {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(p.px(10.0))
            .child(render_play_shuffle_pill(
                "genre",
                None,
                t(loc, "hero.play"),
                t(loc, "genres.shuffle"),
                true,
                p,
                move |this| this.start_queue(ids.to_vec(), 0, genre_play.clone(), None),
                move |this| this.start_shuffled_queue(ids_shuf.to_vec(), genre_shuf.clone(), None),
                cx,
            ))
            .child(div().ml(p.px(6.0)).text_size(p.text(12.4)).text_color(rgba(0xf4f2f8cc)).child(meta_counts))
            .into_any_element()
    } else {
        div().text_size(p.text(13.0)).text_color(rgba(0xf4f2f8b8)).child(t(loc, "genres.empty_meta")).into_any_element()
    };

    let compact_hero = app.layout.content_w < 680.0;
    let pad = p.px(if compact_hero { 20.0 } else { 28.0 });
    // Content stays in flow (like the album hero): an absolute box with left/right insets measured the
    // truncated title at zero width and drew only "…".
    let hero = div()
        .relative()
        .w_full()
        .mt(p.px(46.0))
        .min_h(p.px(if compact_hero { 268.0 } else { 340.0 }))
        .rounded(p.r(14.0))
        .overflow_hidden()
        .bg(p.card)
        .flex()
        .flex_col()
        .justify_end()
        .child(div().absolute().inset_0().child(render_genre_cover(&group.name, lead_cover, &seed, p.r(14.0))))
        .child(div().absolute().inset_0().rounded(p.r(14.0)).bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x09080f2e), 0.0),
            linear_color_stop(rgba(0x09080fea), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(14.0)).border(p.bw()).border_color(rgba(0xffffff1c)))
        .child(
            div()
                .relative()
                .w_full()
                .pt(p.px(48.0))
                .px(pad)
                .pb(p.px(22.0))
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(11.0)).font_weight(FontWeight::BOLD).text_color(rgba(0xffffffb3)).child(t(loc, "nav.genres").to_uppercase()))
                .child(
                    div()
                        .w_full()
                        .text_size(p.text(if compact_hero { 32.0 } else { 56.0 }))
                        .line_height(p.px(if compact_hero { 38.0 } else { 62.0 }))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(rgb(0xf8f6fc))
                        .line_clamp(2)
                        .child(group.name.clone()),
                )
                .child(hero_actions),
        );

    // About card: accent rail, lead summary, collapsible detail and trait chips, text "Show more / less" toggle.
    let bio_block = div()
        .w_full()
        .relative()
        .rounded(p.r(14.0))
        .overflow_hidden()
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .child(div().absolute().top_0().bottom_0().left_0().w(p.px(3.0)).bg(p.accent))
        .child(
            div()
                .w_full()
                .px(p.px(24.0))
                .py(p.px(20.0))
                .flex()
                .flex_col()
                .gap(p.px(12.0))
                .child(div().flex().items_center().gap(p.px(8.0)).child(icon_svg("sparkles", 13.0 * p.m.zoom, p.accent)).child(
                    div().text_size(p.text(11.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(format!(
                        "{} {}",
                        t(loc, "artists.about").to_uppercase(),
                        group.name.to_uppercase()
                    )),
                ))
                .child(
                    div().max_w(p.px(860.0)).text_size(p.text(17.0)).line_height(p.px(26.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(summary),
                )
                .when_some(detail, |el, txt| {
                    el.child(
                        div()
                            .max_w(p.px(860.0))
                            .text_size(p.text(13.6))
                            .line_height(p.px(21.0))
                            .text_color(p.muted)
                            .when(!expanded, |d| d.line_clamp(2))
                            .child(txt),
                    )
                })
                .when(!traits.is_empty(), |el| {
                    el.child(div().flex().flex_wrap().gap(p.px(8.0)).children(traits.iter().map(|tag| {
                        div()
                            .px(p.px(10.0))
                            .py(p.px(4.0))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .text_size(p.text(11.4))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.accent)
                            .child(t(loc, *tag))
                    })))
                })
                .when(can_toggle, |el| {
                    el.child(
                        div()
                            .id("genre-bio-toggle")
                            .flex()
                            .items_center()
                            .gap(p.px(5.0))
                            .cursor_pointer()
                            .text_size(p.text(12.6))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .hover(|s| s.underline())
                            .child(t(loc, if expanded { "tip.show_less" } else { "tip.show_more" }))
                            .child(icon_svg(if expanded { "chevron-up" } else { "chevron-down" }, 13.0 * p.m.zoom, p.accent))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.genre_bio_expanded = !this.genre_bio_expanded;
                                cx.notify();
                            })),
                    )
                }),
        );

    let mut page = div().relative().w_full().pb(p.px(36.0)).flex().flex_col().gap(p.px(22.0)).child(hero).child(bio_block);

    if has_tracks {
        let (cur_id, is_live) = (app.current_track().map(|t| t.id.clone()).unwrap_or_default(), app.is_playing());
        let heading = |text: &str| div().text_size(p.text(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(text.to_string());

        // Placeholder-album tracks ("Local Library") form no album, so the section can be empty.
        if !albums.is_empty() {
            let cols = app.layout.album_cols().max(1);
            let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
            let card_h = app.layout.album_card_h(cols, gap);
            let mut cards: Vec<AnyElement> = albums
                .iter()
                .take(cols)
                .enumerate()
                .map(|(c_idx, g)| {
                    let card = g.card(&app.tracks, |lead| lead.artist.clone());
                    render_album_card((0, c_idx), card_h, &card, (&cur_id, is_live), app.rating(&crate::rating::album_key(&card.key)), p, cx)
                })
                .collect();
            cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
            page = page.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(p.px(12.0))
                    .child(heading(t(loc, "nav.albums")))
                    .child(div().w_full().flex().gap(p.px(gap)).children(cards)),
            );
        }

        // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
        let visible = app.table_rows(&app.genre_table);
        let no_rows = visible.is_empty();
        let track_rows =
            render_page_table_rows(TableScope::Genre, visible.len(), |n| visible.get(n).and_then(|&i| app.tracks.get(i)).map(|tr| (tr, None)), app, p, cx);
        page = page.child(
            div().flex().flex_col().gap(p.px(10.0)).child(heading(t(loc, "nav.tracks"))).child(
                div()
                    .flex()
                    .flex_col()
                    .child(render_tracks_toolbar(TableScope::Genre, app, p, cx))
                    .child(render_table_header(TableScope::Genre, app, p, cx))
                    .when(no_rows, |el| el.child(crate::tracks::table_row::render_filtered_empty(TableScope::Genre, app, p, cx)))
                    .child(track_rows),
            ),
        );
        if app.genre_table.popover.is_some() {
            let backdrop = div().id("genre-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.genre_table.close_popovers();
                    cx.notify();
                }),
            );
            page = page.child(deferred(backdrop).with_priority(2));
        }
    } else {
        page = page.child(
            div()
                .w_full()
                .max_w(p.px(860.0))
                .p(p.px(20.0))
                .rounded(p.r(12.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(14.0))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.muted).child(tf(
                    loc,
                    "genres.empty_hint",
                    &[("name", &group.name)],
                )))
                .child(
                    div()
                        .id("genre-empty-import")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.active_glass)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("folder", 14.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.import_cta")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.import_library_folders(cx);
                        })),
                ),
        );
    }

    page.into_any_element()
}
