use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::library_logic::{GenreGroup, GenreSort, group_albums, group_genres};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, px, rgb, rgba,
};

pub fn render_genres_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let groups = group_genres(&app.tracks, app.genre_sort);
    if let Some(selected) = app.selected_genre.as_deref()
        && let Some(group) = groups.iter().find(|g| g.name.eq_ignore_ascii_case(selected))
    {
        return render_genre_detail(app, group, p, cx);
    }
    render_genres_mosaic(app, &groups, p, cx)
}

fn render_genres_mosaic(app: &OrbisApp, groups: &[GenreGroup<'_>], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let sort_key = match app.genre_sort {
        GenreSort::ByAlbums => "genres.sort_albums",
        GenreSort::Alphabetical => "genres.sort_alpha",
    };
    let count_str = groups.len().to_string();

    let mut rows: Vec<AnyElement> = Vec::new();
    for (row_idx, chunk) in groups.chunks(3).enumerate() {
        let wide_slot = if chunk.len() == 3 { Some(row_idx % 3) } else { None };
        let mut cards: Vec<AnyElement> = Vec::with_capacity(chunk.len());
        for (col_idx, g) in chunk.iter().enumerate() {
            let is_wide = wide_slot == Some(col_idx);
            let name = g.name.clone();
            let seed = format!("genre-{}", g.name.to_lowercase());
            let alb_n = g.album_count.to_string();
            let badge = tf(loc, "shelf.albums_count", &[("n", &alb_n)]);
            let mut card = div()
                .id(SharedString::from(format!("genre-card-{row_idx}-{col_idx}")))
                .relative().flex_1().min_w(px(0.0)).h(px(232.0)).rounded(px(12.0)).overflow_hidden()
                .bg(p.card).border_1().border_color(rgba(0xffffff1a)).cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(render_cover_fill(g.lead.cover_path.as_deref(), &seed, if is_wide { 74.0 } else { 62.0 }, 12.0))
                .child(
                    div().absolute().inset_0().rounded(px(12.0)).bg(linear_gradient(
                        180.0,
                        linear_color_stop(rgba(0x09080f12), 0.0),
                        linear_color_stop(rgba(0x09080fe2), 1.0),
                    )),
                )
                .child(
                    div()
                        .absolute().top(px(12.0)).right(px(12.0)).px(px(9.0)).py(px(3.5)).rounded(px(999.0))
                        .bg(rgba(0x0e0d14aa)).border_1().border_color(rgba(0xffffff24))
                        .text_size(px(11.0)).font_weight(FontWeight::MEDIUM).text_color(rgba(0xf4f2f8e6))
                        .child(badge),
                )
                .child(
                    div()
                        .absolute().left_0().right_0().bottom(px(20.0)).px(px(18.0)).flex().justify_center()
                        .child(div().text_size(px(24.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf8f6fc)).truncate().child(name.clone())),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_genre = Some(name.clone());
                    cx.notify();
                }));
            if is_wide {
                card.style().flex_grow = Some(2.0);
            }
            cards.push(card.into_any_element());
        }
        rows.push(div().w_full().flex().gap(px(14.0)).children(cards).into_any_element());
    }

    div()
        .w_full().pb(px(36.0)).flex().flex_col()
        .child(
            div()
                .mt(px(42.0)).pt(px(8.0)).mb(px(20.0)).flex().flex_col().gap(px(8.0))
                .child(
                    div()
                        .flex().items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "genres.title")))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(
                    div()
                        .flex().items_center().gap(px(12.0))
                        .child(
                            div()
                                .id("genres-sort-btn")
                                .h(px(28.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(5.0))
                                .cursor_pointer().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                .child(t(loc, sort_key))
                                .child(icon_svg("chevron-down", 13.5, p.muted))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.genre_sort = this.genre_sort.toggle();
                                    cx.notify();
                                })),
                        )
                        .child(div().text_size(px(12.2)).text_color(p.muted).child(tf(loc, "genres.count", &[("n", &count_str)]))),
                ),
        )
        .child(div().w_full().flex().flex_col().gap(px(14.0)).children(rows))
        .into_any_element()
}

fn render_genre_detail(app: &OrbisApp, group: &GenreGroup<'_>, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.audio.is_playing();
    let owned: Vec<_> = group.tracks.iter().map(|t| (*t).clone()).collect();
    let albums = group_albums(&owned);
    let ids: Vec<String> = group.tracks.iter().map(|t| t.id.clone()).collect();
    let genre_name = group.name.clone();
    let seed = format!("genre-{}", group.name.to_lowercase());
    let (alb_n, tr_n) = (group.album_count.to_string(), group.tracks.len().to_string());
    let meta = format!(
        "{} · {}",
        tf(loc, "shelf.albums_count", &[("n", &alb_n)]),
        tf(loc, "modal.tracks_count", &[("n", &tr_n)])
    );

    let album_cards: Vec<AnyElement> = albums
        .iter()
        .take(5)
        .map(|grp| {
            let lead = grp.lead;
            let tid = lead.id.clone();
            div()
                .id(SharedString::from(format!("g-alb-{tid}")))
                .w(px(154.0)).flex_shrink_0().flex().flex_col().cursor_pointer()
                .child(
                    div()
                        .size(px(154.0)).rounded(px(10.0)).overflow_hidden().bg(p.card)
                        .border_1().border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent))
                        .child(render_cover_fill(lead.cover_path.as_deref(), &lead.id, 54.0, 10.0)),
                )
                .child(div().mt(px(8.0)).text_size(px(13.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
                .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(p.muted).truncate().child(lead.artist.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::AlbumDetail(tid.clone()));
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let mut track_rows = Vec::with_capacity(group.tracks.len());
    for tr in &group.tracks {
        track_rows.push(render_track_row(tr, &format!("g-tr-{}", tr.id), None, is_live && tr.id == cur_id, true, p, cx));
    }

    div()
        .w_full().pb(px(36.0)).flex().flex_col().gap(px(22.0))
        .child(
            div()
                .mt(px(42.0)).pt(px(8.0)).flex().flex_col().gap(px(16.0))
                .child(
                    div()
                        .id("genre-back-btn")
                        .w(px(116.0)).h(px(32.0)).px(px(12.0)).rounded(px(999.0))
                        .border_1().border_color(p.edge).flex().items_center().gap(px(6.0)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("chevron-left", 14.0, p.subtle))
                        .child(div().text_size(px(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.title")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected_genre = None;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex().items_center().gap(px(18.0))
                        .child(div().size(px(92.0)).rounded(px(12.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(group.lead.cover_path.as_deref(), &seed, 42.0, 12.0)))
                        .child(
                            div()
                                .flex_1().min_w(px(0.0)).flex().flex_col()
                                .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "genres.badge")))
                                .child(
                                    div().mt(px(2.0)).flex().items_baseline()
                                        .child(div().text_size(px(30.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(group.name.clone()))
                                        .child(div().text_size(px(30.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                                )
                                .child(div().mt(px(2.0)).text_size(px(13.0)).text_color(p.subtle).child(meta)),
                        )
                        .child(
                            div()
                                .id("genre-play-all")
                                .h(px(40.0)).px(px(20.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                                .flex().items_center().gap(px(8.0)).cursor_pointer().hover(|s| s.opacity(0.92))
                                .child(icon_svg("play-fill", 14.5, p.primary_ink))
                                .child(div().text_size(px(13.2)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start_queue(ids.clone(), 0, genre_name.clone(), None);
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            div().flex().flex_col().gap(px(12.0))
                .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.albums")))
                .child(div().flex().gap(px(14.0)).children(album_cards)),
        )
        .child(
            div().flex().flex_col().gap(px(10.0))
                .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.tracks")))
                .child(div().border_t_1().border_color(p.edge).children(track_rows)),
        )
        .into_any_element()
}
