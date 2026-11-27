use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill, render_genre_cover};
use crate::genre_catalog::lookup_genre_meta;
use crate::i18n::{t, tf};
use crate::library_logic::{GenreGroup, build_shuffled_queue, fresh_shuffle_seed, group_albums};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, px,
    rgb, rgba,
};

pub fn render_genre_detail(
    app: &OrbisApp,
    group: &GenreGroup<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.audio.is_playing();
    let has_tracks = !group.tracks.is_empty();
    let owned: Vec<_> = group.tracks.iter().map(|t| (*t).clone()).collect();
    let albums = group_albums(&owned);
    let ids: Vec<String> = group.tracks.iter().map(|t| t.id.clone()).collect();
    let ids_shuf = ids.clone();
    let (genre_play, genre_shuf) = (group.name.clone(), group.name.clone());
    let seed = format!("genre-{}", group.name.to_lowercase());
    let lead_cover = group.lead.and_then(|t| t.cover_path.as_deref());
    let (alb_n, tr_n) = (group.album_count.to_string(), group.tracks.len().to_string());
    let meta_counts = format!(
        "{} · {}",
        tf(loc, "shelf.albums_count", &[("n", &alb_n)]),
        tf(loc, "modal.tracks_count", &[("n", &tr_n)])
    );

    let genre_meta = lookup_genre_meta(&group.name);
    let summary = genre_meta
        .map(|m| m.summary.to_string())
        .unwrap_or_else(|| tf(loc, "genres.fallback_bio", &[("name", &group.name)]));
    let detail = genre_meta.map(|m| m.detail);
    let traits = genre_meta.map(|m| m.traits).unwrap_or(&[]);
    let expanded = !has_tracks || app.genre_bio_expanded;

    let hero_actions = if has_tracks {
        div()
            .flex().flex_wrap().items_center().gap(px(10.0))
            .child(
                div().id("genre-play-all").h(px(38.0)).px(px(18.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                    .flex().items_center().gap(px(8.0)).cursor_pointer().hover(|s| s.opacity(0.92))
                    .child(icon_svg("play-fill", 14.0, p.primary_ink))
                    .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play")))
                    .on_click(cx.listener(move |this, _, _, cx| { this.start_queue(ids.clone(), 0, genre_play.clone(), None); cx.notify(); })),
            )
            .child(
                div().id("genre-shuffle-all").h(px(38.0)).px(px(15.0)).rounded(px(999.0))
                    .bg(rgba(0x16141eb8)).border_1().border_color(rgba(0xffffff38))
                    .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                    .child(icon_svg("shuffle", 14.0, rgb(0xf5f2fa)))
                    .child(div().text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(rgb(0xf5f2fa)).child(t(loc, "genres.shuffle")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let shuffled = build_shuffled_queue(&ids_shuf, 0, fresh_shuffle_seed());
                        this.start_queue(shuffled, 0, genre_shuf.clone(), None);
                        cx.notify();
                    })),
            )
            .child(div().ml(px(6.0)).text_size(px(12.4)).text_color(rgba(0xf4f2f8cc)).child(meta_counts))
            .into_any_element()
    } else {
        div().text_size(px(13.0)).text_color(rgba(0xf4f2f8b8)).child(t(loc, "genres.empty_meta")).into_any_element()
    };

    let compact_hero = app.layout.content_w < 680.0;
    let hero = div()
        .relative().mt(px(46.0)).when(!compact_hero, |el| el.mx(px(-16.0)))
        .h(px(if compact_hero { 268.0 } else { 340.0 })).rounded(px(14.0)).overflow_hidden().bg(p.card)
        .child(render_genre_cover(&group.name, lead_cover, &seed, 96.0, 14.0))
        .child(div().absolute().inset_0().rounded(px(14.0)).bg(linear_gradient(180.0, linear_color_stop(rgba(0x09080f2e), 0.0), linear_color_stop(rgba(0x09080fea), 1.0))))
        .child(corner_mask(14.0, p.canvas))
        .child(div().absolute().inset_0().rounded(px(14.0)).border_1().border_color(rgba(0xffffff1c)))
        .child(
            div()
                .id("genre-back-btn")
                .absolute().top(px(16.0)).left(px(20.0)).h(px(32.0)).px(px(12.0)).rounded(px(999.0))
                .bg(rgba(0x0e0d14b8)).border_1().border_color(rgba(0xffffff34))
                .flex().items_center().gap(px(6.0)).cursor_pointer()
                .hover(|s| s.bg(rgba(0x181622dc)).border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0, rgb(0xf5f2fa)))
                .child(div().text_size(px(12.4)).font_weight(FontWeight::MEDIUM).text_color(rgb(0xf5f2fa)).child(t(loc, "genres.title")))
                .on_click(cx.listener(|this, _, _, cx| { this.selected_genre = None; this.genre_bio_expanded = false; cx.notify(); })),
        )
        .child(
            div().absolute().left(px(if compact_hero { 20.0 } else { 28.0 })).right(px(if compact_hero { 20.0 } else { 28.0 })).bottom(px(22.0)).flex().flex_col().gap(px(10.0))
                .child(div().text_size(px(if compact_hero { 30.0 } else { 42.0 })).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf8f6fc)).truncate().child(group.name.clone()))
                .child(hero_actions),
        );

    let bio_block = div()
        .w_full().max_w(px(860.0)).flex().flex_col().gap(px(10.0))
        .child(div().text_size(px(13.8)).text_color(p.subtle).child(summary))
        .when(expanded, |el| {
            el.when_some(detail, |el, txt| el.child(div().text_size(px(13.5)).text_color(p.muted).child(txt)))
                .when(!traits.is_empty(), |el| {
                    el.child(div().flex().flex_wrap().gap(px(8.0)).children(traits.iter().map(|tag| {
                        div().px(px(10.0)).py(px(4.0)).rounded(px(999.0)).bg(p.badge_bg).border_1().border_color(p.badge_border).text_size(px(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(*tag)
                    })))
                })
        })
        .when(has_tracks && detail.is_some(), |el| {
            el.child(
                div().w_full().flex().justify_center().child(
                    div().id("genre-bio-toggle").size(px(28.0)).rounded(px(999.0)).flex().items_center().justify_center()
                        .cursor_pointer().hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if expanded { "chevron-up" } else { "chevron-down" }, 15.0, p.muted))
                        .on_click(cx.listener(|this, _, _, cx| { this.genre_bio_expanded = !this.genre_bio_expanded; cx.notify(); })),
                ),
            )
        });

    let mut page = div().w_full().pb(px(36.0)).flex().flex_col().gap(px(22.0)).child(hero).child(bio_block);

    if has_tracks {
        let alb_cols = app.layout.genre_detail_cols();
        let alb_h = app.layout.album_card_h(alb_cols, 14.0).min(168.0);
        let mut album_cards: Vec<AnyElement> = albums
            .iter().take(alb_cols)
            .map(|grp| {
                let lead = grp.lead;
                let tid = lead.id.clone();
                div()
                    .id(SharedString::from(format!("g-alb-{tid}")))
                    .flex_1().min_w(px(0.0)).flex().flex_col().cursor_pointer()
                    .child(
                        div().relative().w_full().h(px(alb_h)).rounded(px(10.0)).overflow_hidden().bg(p.card)
                            .child(render_cover_fill(lead.cover_path.as_deref(), &lead.id, 54.0, 10.0))
                            .child(corner_mask(10.0, p.canvas))
                            .child(div().absolute().inset_0().rounded(px(10.0)).border_1().border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent))),
                    )
                    .child(div().mt(px(8.0)).text_size(px(13.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
                    .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(p.muted).truncate().child(lead.artist.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| { this.modal = Some(ModalKind::AlbumDetail(tid.clone())); cx.notify(); }))
                    .into_any_element()
            })
            .collect();
        if !album_cards.is_empty() && album_cards.len() < alb_cols {
            album_cards.resize_with(alb_cols, || div().flex_1().min_w(px(0.0)).into_any_element());
        }

        let show_album_col = app.layout.show_track_row_album();
        let mut track_rows = Vec::with_capacity(group.tracks.len());
        for tr in &group.tracks {
            track_rows.push(render_track_row(tr, &format!("g-tr-{}", tr.id), None, is_live && tr.id == cur_id, show_album_col, p, cx));
        }

        page = page
            .child(
                div().flex().flex_col().gap(px(12.0))
                    .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.albums")))
                    .child(div().flex().gap(px(14.0)).children(album_cards)),
            )
            .child(
                div().flex().flex_col().gap(px(10.0))
                    .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.tracks")))
                    .child(div().border_t_1().border_color(p.edge).children(track_rows)),
            );
    } else {
        page = page.child(
            div()
                .w_full().max_w(px(860.0)).p(px(20.0)).rounded(px(12.0)).bg(p.card).border_1().border_color(p.edge)
                .flex().flex_wrap().items_center().justify_between().gap(px(14.0))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(13.0)).text_color(p.muted).child(tf(loc, "genres.empty_hint", &[("name", &group.name)])))
                .child(
                    div()
                        .id("genre-empty-import").h(px(34.0)).px(px(14.0)).rounded(px(999.0))
                        .bg(p.active_glass).border_1().border_color(p.badge_border)
                        .flex().items_center().gap(px(7.0)).flex_shrink_0().cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("folder", 14.0, p.accent))
                        .child(div().text_size(px(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.import_cta")))
                        .on_click(cx.listener(|this, _, _, cx| { this.import_default_music_folder(cx); })),
                ),
        );
    }

    page.into_any_element()
}
