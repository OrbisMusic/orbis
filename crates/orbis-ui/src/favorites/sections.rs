use super::state::FavoriteAlbum;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::Mix;

pub fn render_mixes_section(app: &OrbisApp, mixes: &[(usize, &Mix)], show_heading: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let is_live = app.is_playing();
    let cols = app.layout.genre_cols().clamp(1, 3);
    let mut rows: Vec<AnyElement> = Vec::new();

    for (r_idx, chunk) in mixes.chunks(cols).enumerate() {
        let mut cards: Vec<AnyElement> = chunk
            .iter()
            .map(|&(mix_idx, m)| {
                let title = crate::made_for_you::cards::mix_title(m);
                let seed = format!("mix-{title}");
                let n = m.ids.len().to_string();
                let meta = format!("{} · {}", m.genre, tf(loc, "modal.tracks_count", &[("n", &n)]));
                let playing = is_live && app.session.mix_key.as_deref() == Some(m.key.as_str());
                let key = m.key.clone();
                let unsave_key = m.key.clone();
                let open_key = m.key.clone();
                div()
                    .id(SharedString::from(format!("fav-mix-card-{mix_idx}")))
                    .group("fav-mix-card")
                    .flex_1()
                    .min_w(p.px(0.0))
                    .p(p.px(12.0))
                    .rounded(p.r(12.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(if playing { p.accent } else { p.edge })
                    .flex()
                    .items_center()
                    .gap(p.px(12.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(
                        div().relative().size(p.px(58.0)).rounded(p.r(9.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(crate::cover::render_mix_art(
                            m,
                            &seed,
                            p.r(9.0),
                        )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(2.5))
                            .child(
                                div()
                                    .text_size(p.text(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if playing { p.accent } else { p.ink })
                                    .truncate()
                                    .child(title),
                            )
                            .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(meta)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-mix-play-{mix_idx}")))
                            .icon_tip(t(loc, if playing { "hero.pause" } else { "hero.play" }), p)
                            .size(p.px(32.0))
                            .rounded(p.r(999.0))
                            .bg(p.primary_btn)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .when(!playing, |el| el.opacity(0.0).group_hover("fav-mix-card", |s| s.opacity(1.0)))
                            .child(play_pause_icon(SharedString::from(format!("fav-mix-morph-{mix_idx}")), playing, 14.5, p.primary_ink))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.play_mix(&key);
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-mix-unsave-{mix_idx}")))
                            .icon_tip(t(loc, "modal.remove_favorite"), p)
                            .size(p.px(28.0))
                            .rounded(p.r(999.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("bookmark-check", 14.5 * p.m.zoom, p.accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_save_mix(&unsave_key);
                                cx.notify();
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_mix(open_key.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        rows.push(div().id(SharedString::from(format!("fav-mix-row-{r_idx}"))).w_full().flex().gap(p.px(12.0)).children(cards).into_any_element());
    }

    div()
        .w_full()
        .mb(p.px(24.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .when(show_heading, |el| {
            el.child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "favs.saved_mixes").to_uppercase()))
        })
        .children(rows)
        .into_any_element()
}

pub fn render_albums_section(app: &OrbisApp, albums: &[FavoriteAlbum], p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let cols = app.layout.album_cols();
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);

    // Cover + 9px + 2px margins + 20px row gap, plus the title and artist lines (font-scaled, line-height 1.618).
    let row_h = p.px(card_h + 31.0) + p.text((13.6 + 12.0) * 1.618);
    let cols = cols.max(1);
    crate::tracks::page_rows::windowed_rows(&app.favorites_view.albums_window, albums.len().div_ceil(cols), row_h, |r_idx| {
        let chunk = &albums[r_idx * cols..((r_idx + 1) * cols).min(albums.len())];
        let mut cards: Vec<AnyElement> = chunk
            .iter()
            .enumerate()
            .map(|(c_idx, alb)| {
                let lead = &app.tracks[alb.lead];
                let key = alb.key.clone();
                let ids = alb.track_ids.clone();
                let album_name = lead.album.clone();
                let playing = is_live && alb.track_ids.iter().any(|id| id == cur_id);
                div()
                    .id(SharedString::from(format!("fav-alb-{r_idx}-{c_idx}")))
                    .group("fav-alb-card")
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(p.px(card_h))
                            .rounded(p.r(10.0))
                            .overflow_hidden()
                            .bg(p.card)
                            .child(render_track_cover(lead, p.r(10.0)))
                            .child(
                                div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(p.px(8.0))
                                    .left(p.px(8.0))
                                    .px(p.px(7.5))
                                    .py(p.px(2.5))
                                    .rounded(p.r(999.0))
                                    .bg(rgba(0x0c0b12b8))
                                    .border(p.bw())
                                    .border_color(rgba(0xffffff22))
                                    .flex()
                                    .items_center()
                                    .gap(p.px(4.0))
                                    .child(icon_svg("heart-fill", 10.0 * p.m.zoom, p.accent))
                                    .child(
                                        div()
                                            .text_size(p.text(10.4))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgba(0xf4f2f8ee))
                                            .child(alb.liked_count.to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("fav-alb-play-{r_idx}-{c_idx}")))
                                    .icon_tip(t(app.session.locale, if playing { "hero.pause" } else { "hero.play" }), p)
                                    .absolute()
                                    .right(p.px(10.0))
                                    .bottom(p.px(10.0))
                                    .size(p.px(34.0))
                                    .rounded(p.r(999.0))
                                    .bg(p.accent)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.opacity(0.9))
                                    .when(!playing, |el| el.opacity(0.0).group_hover("fav-alb-card", |s| s.opacity(1.0)))
                                    .child(play_pause_icon(SharedString::from(format!("fav-alb-morph-{r_idx}-{c_idx}")), playing, 15.0, p.primary_ink))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let is_cur = this.current_track().is_some_and(|c| ids.iter().any(|id| id == &c.id));
                                        if is_cur {
                                            this.toggle_play();
                                        } else {
                                            this.start_queue(ids.to_vec(), 0, album_name.clone(), None);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().mt(p.px(9.0)).text_size(p.text(13.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
                    .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).truncate().child(lead.artist.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.favorites_view.filter_active = false;
                        this.selected_album = Some(key.clone());
                        this.nav = ActiveNav::Albums;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        div().w_full().h(row_h).flex().gap(p.px(gap)).children(cards).into_any_element()
    })
    .pb(p.px(36.0))
    .into_any_element()
}
