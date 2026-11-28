use super::state::FavoriteAlbum;
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::rating::{render_rating, track_key};
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::{Mix, Track, format_clock};

pub fn render_mixes_section(
    app: &OrbisApp,
    mixes: &[(usize, &Mix)],
    show_heading: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let is_live = app.is_playing();
    let cols = app.layout.genre_cols().clamp(1, 3);
    let mut rows: Vec<AnyElement> = Vec::new();

    for (r_idx, chunk) in mixes.chunks(cols).enumerate() {
        let mut cards: Vec<AnyElement> = chunk
            .iter()
            .map(|&(mix_idx, m)| {
                let title = format!("{} {}", m.first, m.last);
                let seed = format!("mix-{title}");
                let n = m.ids.len().to_string();
                let meta = format!("{} · {}", m.genre, tf(loc, "modal.tracks_count", &[("n", &n)]));
                let playing = is_live && app.session.mix_index == Some(mix_idx);
                let ids = m.ids.clone();
                let src = title.clone();
                div()
                    .id(SharedString::from(format!("fav-mix-card-{mix_idx}")))
                    .group("fav-mix-card").flex_1().min_w(p.px(0.0)).p(p.px(12.0)).rounded(p.r(12.0))
                    .bg(p.card).border(p.bw()).border_color(if playing { p.accent } else { p.edge })
                    .flex().items_center().gap(p.px(12.0)).cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(
                        div()
                            .relative().size(p.px(58.0)).rounded(p.r(9.0)).overflow_hidden().bg(p.canvas).flex_shrink_0()
                            .child(render_cover_fill(m.cover_path.as_deref(), &seed, 26.0, p.r(9.0))),
                    )
                    .child(
                        div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(2.5))
                            .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(if playing { p.accent } else { p.ink }).truncate().child(title))
                            .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(meta)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-mix-play-{mix_idx}")))
                            .size(p.px(32.0)).rounded(p.r(999.0)).bg(p.primary_btn).flex_shrink_0()
                            .flex().items_center().justify_center().cursor_pointer().hover(|s| s.opacity(0.9))
                            .when(!playing, |el| el.opacity(0.0).group_hover("fav-mix-card", |s| s.opacity(1.0)))
                            .child(play_pause_icon(SharedString::from(format!("fav-mix-morph-{mix_idx}")), playing, 14.5, p.primary_ink))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if this.session.mix_index == Some(mix_idx) {
                                    this.toggle_play();
                                } else {
                                    this.session.feature_index = mix_idx;
                                    this.start_queue(ids.clone(), 0, src.clone(), Some(mix_idx));
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-mix-unsave-{mix_idx}")))
                            .size(p.px(28.0)).rounded(p.r(999.0)).flex_shrink_0()
                            .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("bookmark-check", 14.5 * p.m.zoom, p.accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_save_mix(mix_idx);
                                cx.notify();
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.session.feature_index = mix_idx;
                        this.go_home();
                        this.persist();
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        rows.push(div().id(SharedString::from(format!("fav-mix-row-{r_idx}"))).w_full().flex().gap(p.px(12.0)).children(cards).into_any_element());
    }

    div()
        .w_full().mb(p.px(24.0)).flex().flex_col().gap(p.px(10.0))
        .when(show_heading, |el| {
            el.child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "favs.saved_mixes").to_uppercase()))
        })
        .children(rows)
        .into_any_element()
}

pub fn render_albums_section(app: &OrbisApp, albums: &[FavoriteAlbum<'_>], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let cols = app.layout.album_cols();
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);

    let rows: Vec<AnyElement> = albums
        .chunks(cols)
        .enumerate()
        .map(|(r_idx, chunk)| {
            let mut cards: Vec<AnyElement> = chunk
                .iter()
                .enumerate()
                .map(|(c_idx, alb)| {
                    let lead = alb.lead;
                    let key = alb.key.clone();
                    let ids = alb.track_ids.clone();
                    let album_name = lead.album.clone();
                    let playing = is_live && alb.track_ids.iter().any(|id| id == cur_id);
                    div()
                        .id(SharedString::from(format!("fav-alb-{r_idx}-{c_idx}")))
                        .group("fav-alb-card").flex_1().min_w(p.px(0.0)).flex().flex_col().cursor_pointer()
                        .child(
                            div()
                                .relative().w_full().h(p.px(card_h)).rounded(p.r(10.0)).overflow_hidden().bg(p.card)
                                .child(render_cover_fill(lead.cover_path.as_deref(), &lead.id, 56.0, p.r(10.0)))
                                .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent)))
                                .child(
                                    div()
                                        .absolute().top(p.px(8.0)).left(p.px(8.0)).px(p.px(7.5)).py(p.px(2.5)).rounded(p.r(999.0))
                                        .bg(rgba(0x0c0b12b8)).border(p.bw()).border_color(rgba(0xffffff22))
                                        .flex().items_center().gap(p.px(4.0))
                                        .child(icon_svg("heart-fill", 10.0 * p.m.zoom, p.accent))
                                        .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(0xf4f2f8ee)).child(alb.liked_count.to_string())),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("fav-alb-play-{r_idx}-{c_idx}")))
                                        .absolute().right(p.px(10.0)).bottom(p.px(10.0)).size(p.px(34.0)).rounded(p.r(999.0))
                                        .bg(p.accent).flex().items_center().justify_center().hover(|s| s.opacity(0.9))
                                        .when(!playing, |el| el.opacity(0.0).group_hover("fav-alb-card", |s| s.opacity(1.0)))
                                        .child(play_pause_icon(SharedString::from(format!("fav-alb-morph-{r_idx}-{c_idx}")), playing, 15.0, p.primary_ink))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            let is_cur = this.current_track().is_some_and(|c| ids.iter().any(|id| id == &c.id));
                                            if is_cur { this.toggle_play(); } else { this.start_queue(ids.clone(), 0, album_name.clone(), None); }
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
            div().w_full().flex().gap(p.px(gap)).children(cards).into_any_element()
        })
        .collect();

    div().w_full().pb(p.px(36.0)).flex().flex_col().gap(p.px(20.0)).children(rows).into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub fn render_fav_track_row(
    app: &OrbisApp, idx: usize, tr: &Track, is_current: bool, is_playing: bool,
    show_album: bool, show_format: bool, p: Palette, cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (tid_play, tid_detail, tid_like, tid_opt) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
    let row_key = format!("fav-tr-{idx}-{}", tr.id);
    let is_hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
    let spec = format!("{} {}/{:.0}k", tr.format, tr.bit_depth, f64::from(tr.sample_rate) / 1000.0);

    div()
        .id(SharedString::from(row_key.clone()))
        .relative().min_h(p.px(56.0)).py(p.px(7.0)).px(p.px(8.0)).rounded(p.r(8.0))
        .border_b(p.bw()).border_color(p.row_border)
        .when(is_current, |el| el.bg(p.active_glass))
        .hover(|s| s.bg(p.active_glass))
        .flex().items_center().gap(p.px(12.0)).cursor_pointer()
        .on_hover(bind_row_hover(row_key.clone(), cx))
        .child(
            div()
                .w(p.px(24.0)).flex_shrink_0().flex().items_center().justify_center()
                .text_size(p.text(11.8)).font_weight(if is_current { FontWeight::BOLD } else { FontWeight::NORMAL })
                .text_color(if is_current { p.accent } else { p.muted })
                .child(if is_playing { "♪".into() } else { format!("{}", idx + 1) }),
        )
        .child(
            div().flex_1().min_w(p.px(0.0)).flex().items_center().gap(p.px(12.0))
                .child(
                    div().size(p.px(40.0)).rounded(p.r(7.0)).overflow_hidden().bg(p.card).flex_shrink_0()
                        .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 20.0, p.r(7.0))),
                )
                .child(
                    div().flex_1().min_w(p.px(0.0)).flex().flex_col()
                        .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(if is_current { p.accent } else { p.ink }).truncate().child(tr.title.clone()))
                        .child(div().mt(p.px(2.0)).text_size(p.text(11.8)).text_color(p.muted).truncate().child(tr.artist.clone())),
                ),
        )
        .when(show_album, |el| {
            el.child(div().w(p.px(172.0)).min_w(p.px(0.0)).text_size(p.text(12.4)).text_color(p.subtle).truncate().child(tr.album.clone()))
        })
        .when(show_format, |el| {
            el.child(
                div().flex_shrink_0().px(p.px(7.5)).py(p.px(2.0)).rounded(p.r(999.0))
                    .bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                    .text_size(p.text(10.2)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(spec),
            )
        })
        .when(show_album, |el| el.child(div().flex_shrink_0().child(render_rating(app, track_key(&tr.id), 11.0, p, cx))))
        .child(div().w(p.px(42.0)).flex_shrink_0().text_size(p.text(11.5)).text_color(p.muted).child(format_clock(tr.duration)))
        .child(
            div().id(SharedString::from(format!("fav-tr-like-{idx}"))).size(p.px(30.0)).rounded(p.r(999.0)).flex_shrink_0()
                .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_bg))
                .child(icon_svg("heart-fill", 15.0 * p.m.zoom, p.accent))
                .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.toggle_like(&tid_like); cx.notify(); })),
        )
        .child(
            div().id(SharedString::from(format!("fav-tr-opt-{idx}"))).size(p.px(30.0)).rounded(p.r(999.0)).flex_shrink_0()
                .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_bg))
                .child(icon_svg("ellipsis", 15.5 * p.m.zoom, p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.modal = Some(ModalKind::TrackOptions(tid_opt.clone())); cx.notify(); })),
        )
        .when(is_hovered, |el| {
            el.child(render_row_hover_actions(&row_key, &tr.id, is_playing, 82.0, move |a| a.play_from_favorites(&tid_play), app, p, cx))
        })
        .on_click(cx.listener(move |this, _, _, cx| { this.open_track_detail(&tid_detail, cx); cx.notify(); }))
        .into_any_element()
}
