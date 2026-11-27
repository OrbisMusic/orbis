use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgba,
};
use std::path::{Path as FsPath, PathBuf};

pub(crate) struct ArtistCardData {
    pub key: String,
    pub name: String,
    pub monogram: String,
    pub album_count: usize,
    pub track_count: usize,
    pub lead_id: String,
    pub cover_path: Option<PathBuf>,
    pub track_ids: Vec<String>,
}

/// Renders a crisp circular artist avatar using cached artwork when available or a
/// Roon-inspired editorial 2-letter monogram medallion otherwise.
pub(crate) fn render_artist_avatar(
    monogram: &str,
    lead_id: &str,
    cover_path: Option<&FsPath>,
    size_px: f32,
    mask_bg: Rgba,
    p: Palette,
) -> AnyElement {
    let radius = size_px * 0.5;
    if let Some(path) = cover_path {
        return div()
            .relative().size(px(size_px)).rounded(px(radius)).overflow_hidden().bg(p.card).flex_shrink_0()
            .child(render_cover_fill(Some(path), lead_id, size_px * 0.36, radius))
            .child(corner_mask(radius, mask_bg))
            .child(div().absolute().inset_0().rounded(px(radius)).border_1().border_color(rgba(0xffffff22)))
            .into_any_element();
    }

    let font_sz = (size_px * 0.30).clamp(24.0, 52.0);
    let tint = Rgba { a: 0.08, ..p.accent };
    div()
        .relative().size(px(size_px)).rounded(px(radius)).overflow_hidden()
        .bg(p.card).border_1().border_color(p.edge).flex_shrink_0()
        .flex().items_center().justify_center()
        .child(
            div().absolute().inset_0().rounded(px(radius)).bg(linear_gradient(
                135.0,
                linear_color_stop(tint, 0.0),
                linear_color_stop(Rgba { a: 0.0, ..p.accent }, 1.0),
            )),
        )
        .child(div().relative().text_size(px(font_sz)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(monogram.to_string()))
        .into_any_element()
}

pub(crate) fn render_artist_card(
    (row_idx, col_idx): (usize, usize),
    avatar_sz: f32,
    card: &ArtistCardData,
    cur_id: &str,
    is_live: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = cx.entity().read(cx).session.locale;
    let key = card.key.clone();
    let artist_name = card.name.clone();
    let track_ids = card.track_ids.clone();
    let playing = is_live && card.track_ids.iter().any(|id| id == cur_id);
    let alb_s = card.album_count.to_string();
    let tr_s = card.track_count.to_string();
    let meta = tf(loc, "artists.card_meta", &[("albums", &alb_s), ("tracks", &tr_s)]);
    let radius = avatar_sz * 0.5;

    div()
        .id(SharedString::from(format!("art-card-{row_idx}-{col_idx}")))
        .flex_1().min_w(px(0.0)).flex().flex_col().items_center().cursor_pointer()
        .child(
            div()
                .relative().size(px(avatar_sz)).rounded(px(radius))
                .child(render_artist_avatar(&card.monogram, &card.lead_id, card.cover_path.as_deref(), avatar_sz, p.canvas, p))
                .child(div().absolute().inset_0().rounded(px(radius)).border_1().border_color(rgba(0x00000000)).hover(|s| s.border_color(p.accent)))
                .child(
                    div()
                        .id(SharedString::from(format!("art-play-{row_idx}-{col_idx}")))
                        .absolute().right(px(6.0)).bottom(px(6.0)).size(px(34.0)).rounded(px(999.0))
                        .bg(p.accent).shadow_md().flex().items_center().justify_center().hover(|s| s.opacity(0.9))
                        .child(play_pause_icon(SharedString::from(format!("art-morph-{row_idx}-{col_idx}")), playing, 15.5, p.primary_ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let is_cur = this.current_track().is_some_and(|c| track_ids.iter().any(|id| id == &c.id));
                            if is_cur { this.toggle_play(); } else { this.start_queue(track_ids.clone(), 0, artist_name.clone(), None); }
                            cx.notify();
                        })),
                ),
        )
        .child(div().mt(px(12.0)).max_w_full().text_size(px(13.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).text_center().truncate().child(card.name.clone()))
        .child(div().mt(px(2.0)).max_w_full().text_size(px(11.8)).text_color(p.muted).text_center().truncate().child(meta))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.artists_view.filter_active = false;
            this.artists_view.selected_artist = Some(key.clone());
            cx.notify();
        }))
        .into_any_element()
}

pub(crate) fn render_artist_filter_control(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active = app.artists_view.filter_active;
    let query = &app.artists_view.filter;
    let filter_w = (app.layout.content_w - 40.0).clamp(140.0, 216.0);
    if active || !query.is_empty() {
        return div()
            .id("artists-filter-box")
            .w(px(filter_w)).h(px(30.0)).px(px(10.0)).rounded(px(999.0))
            .bg(p.card).border_1().border_color(if active { p.accent } else { p.edge })
            .flex().items_center().gap(px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0, if active { p.accent } else { p.muted }))
            .child(
                div()
                    .flex_1().min_w(px(0.0)).flex().items_center().overflow_hidden()
                    .child(
                        div()
                            .text_size(px(12.2)).text_color(if query.is_empty() { p.muted } else { p.ink }).truncate()
                            .child(if query.is_empty() { t(loc, "artists.filter_placeholder").into() } else { query.clone() }),
                    )
                    .when(active, |el| el.child(div().ml(px(1.0)).w(px(1.5)).h(px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div()
                    .id("artists-filter-clear")
                    .size(px(18.0)).rounded(px(999.0)).flex().items_center().justify_center().cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.artists_view.clear_filter();
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| { this.artists_view.filter_active = true; cx.notify(); }))
            .into_any_element();
    }
    div()
        .id("artists-filter-btn")
        .h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(6.0))
        .cursor_pointer().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
        .child(icon_svg("search", 13.5, p.muted))
        .child(t(loc, "albums.filter"))
        .on_click(cx.listener(|this, _, _, cx| { this.artists_view.filter_active = true; cx.notify(); }))
        .into_any_element()
}
