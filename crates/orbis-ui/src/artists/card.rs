use super::state::artist_key;
use crate::cover::render_cover_fill;
use crate::i18n::tf;
use crate::library_view::artist_tracks_query;
use crate::play_morph::play_pause_icon;
use crate::rating::render_stars;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, prelude::*, rgba,
};
use orbis_types::LocaleId;
use std::path::{Path as FsPath, PathBuf};

pub(crate) struct ArtistCardData {
    pub key: String,
    pub name: String,
    pub monogram: String,
    pub album_count: usize,
    pub track_count: usize,
    pub lead_id: String,
    pub cover_path: Option<PathBuf>,
    pub rating: u8,
}

/// Renders a crisp circular artist avatar using cached artwork when available or a
/// Roon-inspired editorial 2-letter monogram medallion otherwise.
pub(crate) fn render_artist_avatar(monogram: &str, lead_id: &str, cover_path: Option<&FsPath>, size_px: f32, p: Palette) -> AnyElement {
    let radius = size_px * 0.5;
    if let Some(path) = cover_path {
        return div()
            .relative()
            .size(p.px(size_px))
            .rounded(p.r(radius))
            .overflow_hidden()
            .bg(p.card)
            .flex_shrink_0()
            .child(render_cover_fill(Some(path), lead_id, p.r(radius)))
            .child(div().absolute().inset_0().rounded(p.r(radius)).border(p.bw()).border_color(rgba(0xffffff22)))
            .into_any_element();
    }

    let font_sz = (size_px * 0.30).clamp(24.0, 52.0);
    let tint = Rgba { a: 0.08, ..p.accent };
    div()
        .relative()
        .size(p.px(size_px))
        .rounded(p.r(radius))
        .overflow_hidden()
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(div().absolute().inset_0().rounded(p.r(radius)).bg(linear_gradient(
            135.0,
            linear_color_stop(tint, 0.0),
            linear_color_stop(Rgba { a: 0.0, ..p.accent }, 1.0),
        )))
        .child(div().relative().text_size(p.text(font_sz)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(monogram.to_string()))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_artist_card(
    (row_idx, col_idx): (usize, usize),
    avatar_sz: f32,
    card: &ArtistCardData,
    cur_artist_key: &str,
    is_live: bool,
    flash: Option<f32>,
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let key = card.key.clone();
    let play_key = card.key.clone();
    let artist_name = card.name.clone();
    let playing = is_live && cur_artist_key == card.key;
    let alb_s = card.album_count.to_string();
    let tr_s = card.track_count.to_string();
    let meta = tf(loc, "artists.card_meta", &[("albums", &alb_s), ("tracks", &tr_s)]);
    let radius = avatar_sz * 0.5;

    div()
        .id(SharedString::from(format!("art-card-{row_idx}-{col_idx}")))
        .group("art-card")
        .flex_1()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .relative()
                .size(p.px(avatar_sz))
                .rounded(p.r(radius))
                .child(render_artist_avatar(&card.monogram, &card.lead_id, card.cover_path.as_deref(), avatar_sz, p))
                .child(div().absolute().inset_0().rounded(p.r(radius)).border(p.bw()).border_color(rgba(0x00000000)).hover(|s| s.border_color(p.accent)))
                .child(
                    div()
                        .id(SharedString::from(format!("art-play-{row_idx}-{col_idx}")))
                        .absolute()
                        .right(p.px(6.0))
                        .bottom(p.px(6.0))
                        .size(p.px(34.0))
                        .rounded(p.r(999.0))
                        .bg(p.accent)
                        .shadow_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        // Hidden until the card is hovered; stays visible on the playing artist.
                        .when(!playing, |el| el.opacity(0.0).group_hover("art-card", |s| s.opacity(1.0)))
                        .hover(|s| s.opacity(0.9))
                        .child(play_pause_icon(SharedString::from(format!("art-morph-{row_idx}-{col_idx}")), playing, 15.5, p.primary_ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let is_cur = this.current_track().is_some_and(|c| artist_key(&c.artist) == play_key);
                            if is_cur {
                                this.toggle_play();
                            } else {
                                this.start_query_queue(artist_tracks_query(&play_key), None, false, artist_name.clone());
                            }
                            this.invalidate(crate::region_views::Dirty::Queue, cx);
                        })),
                ),
        )
        .child(
            div()
                .mt(p.px(12.0))
                .px(p.px(6.0))
                .rounded(p.r(4.0))
                .bg(crate::alpha_bar::alpha_flash_bg(flash, p))
                .max_w_full()
                .text_size(p.text(13.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .text_center()
                .truncate()
                .child(card.name.clone()),
        )
        .child(div().mt(p.px(2.0)).max_w_full().text_size(p.text(11.8)).text_color(p.muted).text_center().truncate().child(meta))
        .when(card.rating > 0, |el| el.child(div().mt(p.px(3.0)).child(render_stars(card.rating, 10.0, p))))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.artists_view.filter_active = false;
            this.artists_view.selected_artist = Some(key.clone());
            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
        }))
        .into_any_element()
}
