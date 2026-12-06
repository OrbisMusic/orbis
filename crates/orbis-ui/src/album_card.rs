use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use crate::rating::render_stars;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub(crate) struct AlbumCardData {
    pub key: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub lead_id: String,
    pub album: String,
    pub artist: String,
    pub cover_path: Option<PathBuf>,
    /// Shared with the cached page data: cloned per drawn card, so it must be cheap.
    pub track_ids: std::sync::Arc<[String]>,
}

pub(crate) fn render_album_card(
    pos: (usize, usize),
    card_h: f32,
    card: &AlbumCardData,
    (cur_id, is_live): (&str, bool),
    rating: u8,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let playing = is_live && card.track_ids.iter().any(|id| id == cur_id);
    let (album_ids, album_name) = (card.track_ids.clone(), card.album.clone());
    let on_play = move |this: &mut OrbisApp| {
        if this.current_track().is_some_and(|c| album_ids.iter().any(|id| id == &c.id)) {
            this.toggle_play();
        } else {
            this.start_queue(album_ids.to_vec(), 0, album_name.clone(), None);
        }
    };
    album_card(pos, card_h, card, (playing, rating), None, on_play, p, cx)
}

/// An album card whose cover button runs `on_play` (`card.track_ids` is not read).
#[allow(clippy::too_many_arguments)]
pub(crate) fn album_card(
    (row_idx, col_idx): (usize, usize),
    card_h: f32,
    card: &AlbumCardData,
    (playing, rating): (bool, u8),
    flash: Option<(bool, f32)>,
    on_play: impl Fn(&mut OrbisApp) + 'static,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let key = card.key.clone();

    div()
        .id(SharedString::from(format!("alb-card-{row_idx}-{col_idx}")))
        .group("alb-card")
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
                .child(render_cover_fill(card.cover_path.as_deref(), &card.key, p.r(10.0)))
                .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent)))
                .child(
                    div()
                        .id(SharedString::from(format!("alb-play-{row_idx}-{col_idx}")))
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
                        .when(!playing, |el| el.opacity(0.0).group_hover("alb-card", |s| s.opacity(1.0)))
                        .child(play_pause_icon(SharedString::from(format!("alb-morph-{row_idx}-{col_idx}")), playing, 15.5, p.primary_ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            on_play(this);
                            this.invalidate(crate::region_views::Dirty::Queue, cx);
                        })),
                ),
        )
        .child(
            div()
                .mt(p.px(9.0))
                .px(p.px(4.0))
                .mx(p.px(-4.0))
                .rounded(p.r(4.0))
                .bg(crate::alpha_bar::alpha_flash_bg(flash.filter(|(a, _)| !*a).map(|(_, s)| s), p))
                .text_size(p.text(13.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .truncate()
                .child(card.album.clone()),
        )
        .child(
            div()
                .mt(p.px(2.0))
                .px(p.px(4.0))
                .mx(p.px(-4.0))
                .rounded(p.r(4.0))
                .bg(crate::alpha_bar::alpha_flash_bg(flash.filter(|(a, _)| *a).map(|(_, s)| s), p))
                .text_size(p.text(12.2))
                .text_color(p.muted)
                .truncate()
                .child(card.artist.clone()),
        )
        .when(rating > 0, |el| el.child(div().mt(p.px(3.0)).child(render_stars(rating, 10.0, p))))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.album_filter_active = false;
            this.nav = ActiveNav::Albums;
            this.selected_album = Some(key.clone());
            this.invalidate(crate::region_views::Dirty::Nav, cx);
        }))
        .into_any_element()
}

pub(crate) struct FilterControlSpec<'a> {
    pub id_prefix: &'static str,
    pub placeholder_key: &'static str,
    pub active: bool,
    pub query: &'a str,
    pub on_activate: fn(&mut OrbisApp),
    pub on_clear: fn(&mut OrbisApp),
}

pub(crate) fn render_filter_control(app: &OrbisApp, spec: FilterControlSpec<'_>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let filter_w = (app.layout.content_w - 40.0).clamp(140.0, 216.0);
    let on_activate = spec.on_activate;
    let on_clear = spec.on_clear;
    if spec.active || !spec.query.is_empty() {
        return div()
            .id(SharedString::from(format!("{}-filter-box", spec.id_prefix)))
            .w(p.px(filter_w))
            .h(p.px(36.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(if spec.active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if spec.active { p.accent } else { p.muted }))
            .child(crate::text_field::field_text(spec.query, t(loc, spec.placeholder_key), spec.active, 13.0, p).text_size(p.text(12.2)))
            .child(
                div()
                    .id(SharedString::from(format!("{}-filter-clear", spec.id_prefix)))
                    .icon_tip(t(loc, "tracks.clear_filters"), p)
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        on_clear(this);
                        this.invalidate_each([crate::region_views::Dirty::Pages, crate::region_views::Dirty::Library], cx);
                    })),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                on_activate(this);
                this.invalidate_each([crate::region_views::Dirty::Pages, crate::region_views::Dirty::Nav], cx);
            }))
            .into_any_element();
    }
    div()
        .id(SharedString::from(format!("{}-filter-btn", spec.id_prefix)))
        .h(p.px(36.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(12.6))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.subtle)
        .hover(|s| s.bg(p.active_glass).border_color(p.accent).text_color(p.ink))
        .child(icon_svg("search", 13.5 * p.m.zoom, p.muted))
        .child(t(loc, "albums.filter"))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_activate(this);
            this.invalidate_each([crate::region_views::Dirty::Pages, crate::region_views::Dirty::Nav], cx);
        }))
        .into_any_element()
}
