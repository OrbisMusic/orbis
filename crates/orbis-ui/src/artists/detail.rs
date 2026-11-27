use super::card::render_artist_avatar;
use super::state::ArtistGroup;
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::library_logic::{AlbumGroup, group_albums_refs};
use crate::play_morph::play_pause_icon;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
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
            .px(px(8.5)).py(px(2.5)).rounded(px(999.0)).bg(p.badge_bg).border_1().border_color(p.badge_border)
            .text_size(px(10.6)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(g.clone())
            .into_any_element()
    }).collect();

    let stacked = app.layout.album_detail_stacked();
    let avatar_sz = if stacked { 120.0 } else { 156.0 };

    let header_card = div()
        .relative()
        .w_full().p(px(if stacked { 16.0 } else { 22.0 })).rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(px(16.0)))
        .when(!stacked, |el| el.items_center().gap(px(24.0)))
        .child(render_artist_avatar(&grp.monogram, &grp.lead.id, grp.lead.cover_path.as_deref(), avatar_sz, p.card, p))
        .child(
            div()
                .flex_1().min_w(px(0.0)).w_full().flex().flex_col().gap(px(10.0))
                .child(
                    div().flex().flex_wrap().items_center().gap(px(8.0)).when(!stacked, |el| el.pr(px(136.0)))
                        .child(div().text_size(px(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "artists.badge")))
                        .children(genre_pills),
                )
                .child(div().text_size(px(if stacked { 24.0 } else { 30.0 })).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(grp.name.clone()))
                .child(div().text_size(px(13.2)).text_color(p.subtle).truncate().child(meta_line))
                .child(
                    div().mt(px(4.0)).flex().flex_wrap().items_center().gap(px(10.0))
                        .child(
                            div()
                                .id("art-detail-play")
                                .h(px(38.0)).px(px(18.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                                .flex().items_center().gap(px(8.0)).cursor_pointer().hover(|s| s.opacity(0.9))
                                .child(icon_svg("play-fill", 13.5, p.primary_ink))
                                .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "artists.play_artist")))
                                .on_click(cx.listener(move |this, _, _, cx| { this.start_queue(track_ids.clone(), 0, play_lbl.clone(), None); cx.notify(); })),
                        )
                        .child(
                            div()
                                .id("art-detail-shuffle")
                                .h(px(38.0)).px(px(15.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                                .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("shuffle", 13.5, p.ink))
                                .child(div().text_size(px(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.shuffle")))
                                .on_click(cx.listener(move |this, _, _, cx| { this.start_shuffled_queue(track_ids_shuf.clone(), shuf_lbl.clone(), None); cx.notify(); })),
                        )
                        .child(
                            div()
                                .id("art-detail-radio")
                                .h(px(38.0)).px(px(15.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                                .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("radio", 13.5, p.accent))
                                .child(div().text_size(px(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "queue.radio_title")))
                                .on_click(cx.listener(move |this, _, _, cx| { this.start_orbit_radio_from(&seed_id); cx.notify(); })),
                        )
                        .child(
                            div()
                                .id("art-detail-ai-bio")
                                .h(px(38.0)).px(px(15.0)).rounded(px(999.0)).bg(p.badge_bg).border_1().border_color(p.badge_border)
                                .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                                .child(icon_svg("sparkles", 13.5, p.accent))
                                .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "artists.ai_bio")))
                                .on_click(cx.listener(move |this, _, _, cx| { this.ask_ai_with_prompt(ai_bio_prompt.clone(), true, cx); cx.notify(); })),
                        ),
                ),
        )
        .child(
            div()
                .id("art-back-btn")
                .absolute().top(px(if stacked { 16.0 } else { 18.0 })).right(px(if stacked { 16.0 } else { 20.0 }))
                .h(px(30.0)).pl(px(9.0)).pr(px(12.0)).rounded(px(999.0)).bg(p.canvas).border_1().border_color(p.edge)
                .flex().items_center().gap(px(5.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0, p.subtle))
                .child(div().text_size(px(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "artists.title")))
                .on_click(cx.listener(|this, _, _, cx| { this.artists_view.selected_artist = None; cx.notify(); })),
        );

    let albums = group_albums_refs(&grp.tracks);
    let cols = app.layout.album_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);
    let album_rows = render_artist_albums_grid(&albums, cols, gap, card_h, cur_id, is_live, p, cx);

    let show_album_col = app.layout.show_track_row_album();
    let track_rows: Vec<AnyElement> = grp
        .tracks
        .iter()
        .enumerate()
        .map(|(idx, tr)| render_track_row(app, tr, &format!("art-pg-tr-{idx}-{}", tr.id), None, show_album_col, p, cx))
        .collect();

    div()
        .w_full().min_w(px(0.0)).pb(px(36.0)).flex().flex_col().gap(px(24.0))
        .child(div().mt(px(48.0)).pt(px(6.0)).child(header_card))
        .when(!albums.is_empty(), |el| {
            el.child(
                div().w_full().flex().flex_col().gap(px(12.0))
                    .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "artists.albums_section")))
                    .child(div().w_full().flex().flex_col().gap(px(18.0)).children(album_rows)),
            )
        })
        .child(
            div().w_full().flex().flex_col().gap(px(10.0))
                .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.tracks")))
                .child(div().w_full().border_t_1().border_color(p.edge).children(track_rows)),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_artist_albums_grid(
    albums: &[AlbumGroup<'_>],
    cols: usize,
    gap: f32,
    card_h: f32,
    cur_id: &str,
    is_live: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let mut rows = Vec::with_capacity(albums.len().div_ceil(cols));
    for (r_idx, chunk) in albums.chunks(cols).enumerate() {
        let mut items: Vec<AnyElement> = chunk
            .iter()
            .enumerate()
            .map(|(c_idx, grp)| {
                let lead = grp.tracks.iter().copied().find(|t| t.cover_path.is_some()).unwrap_or(grp.lead);
                let key = grp.key.clone();
                let album_name = lead.album.clone();
                let ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
                let playing = is_live && ids.iter().any(|id| id == cur_id);
                div()
                    .id(SharedString::from(format!("art-alb-{r_idx}-{c_idx}")))
                    .flex_1().min_w(px(0.0)).flex().flex_col().cursor_pointer()
                    .child(
                        div()
                            .relative().w_full().h(px(card_h)).rounded(px(10.0)).overflow_hidden().bg(p.card)
                            .child(render_cover_fill(lead.cover_path.as_deref(), &lead.id, 56.0, 10.0))
                            .child(corner_mask(10.0, p.canvas))
                            .child(div().absolute().inset_0().rounded(px(10.0)).border_1().border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent)))
                            .child(
                                div()
                                    .id(SharedString::from(format!("art-alb-play-{r_idx}-{c_idx}")))
                                    .absolute().right(px(10.0)).bottom(px(10.0)).size(px(32.0)).rounded(px(999.0))
                                    .bg(p.accent).flex().items_center().justify_center().hover(|s| s.opacity(0.9))
                                    .child(play_pause_icon(SharedString::from(format!("art-alb-morph-{r_idx}-{c_idx}")), playing, 14.5, p.primary_ink))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let is_cur = this.current_track().is_some_and(|c| ids.iter().any(|id| id == &c.id));
                                        if is_cur { this.toggle_play(); } else { this.start_queue(ids.clone(), 0, album_name.clone(), None); }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().mt(px(8.0)).text_size(px(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
                    .child(div().mt(px(2.0)).text_size(px(11.6)).text_color(p.muted).truncate().child(format!("{} · {}-bit", lead.format, lead.bit_depth)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.nav = ActiveNav::Albums;
                        this.selected_album = Some(key.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        items.resize_with(cols, || div().flex_1().min_w(px(0.0)).into_any_element());
        rows.push(div().w_full().flex().gap(px(gap)).children(items).into_any_element());
    }
    rows
}
