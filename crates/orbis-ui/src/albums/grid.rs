use crate::album_card::{AlbumCardData, render_album_card};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::library_logic::AlbumGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, uniform_list,
};
use std::sync::Arc;

pub(super) fn render_grid_body(
    app: &OrbisApp,
    albums: Vec<AlbumGroup<'_>>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (loc, z) = (app.session.locale, p.m.zoom);
    if albums.is_empty() {
        div()
            .w_full()
            .py(p.px(54.0))
            .rounded(p.r(14.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(10.0))
            .child(icon_svg("disc-3", 30.0 * z, p.muted))
            .child(
                div()
                    .text_size(p.text(14.2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.subtle)
                    .child(t(loc, "albums.empty")),
            )
            .when(app.album_fav_only || !app.album_filter.is_empty(), |el| {
                el.child(
                    div()
                        .id("albums-reset-filters")
                        .mt(p.px(4.0))
                        .h(p.px(32.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.active_glass)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .child(t(loc, "albums.clear_filters"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_fav_only = false;
                            this.album_filter.clear();
                            this.album_filter_active = false;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    } else {
        let cols = app.layout.album_cols().max(1);
        let gap = if app.layout.content_w < 640.0 {
            12.0
        } else {
            18.0
        };
        let card_h = app.layout.album_card_h(cols, gap);
        let cards: Arc<Vec<AlbumCardData>> = Arc::new(
            albums
                .into_iter()
                .map(|g| AlbumCardData {
                    key: g.key,
                    lead_id: g.lead.id.clone(),
                    album: g.lead.album.clone(),
                    artist: g.lead.artist.clone(),
                    cover_path: g.lead.cover_path.clone(),
                    track_ids: g.tracks.iter().map(|t| t.id.clone()).collect(),
                })
                .collect(),
        );
        let row_count = cards.len().div_ceil(cols);
        uniform_list(
            "albums-grid-scroll",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let cur_id = this.current_track().map(|t| t.id.as_str()).unwrap_or("");
                let is_live = this.is_playing();
                let mut rows = Vec::with_capacity(range.len());
                for row_idx in range {
                    let start = row_idx * cols;
                    let end = (start + cols).min(cards.len());
                    let mut row_cards: Vec<AnyElement> = (start..end)
                        .enumerate()
                        .map(|(col_idx, i)| {
                            render_album_card(
                                (row_idx, col_idx),
                                card_h,
                                &cards[i],
                                cur_id,
                                is_live,
                                p,
                                cx,
                            )
                        })
                        .collect();
                    row_cards
                        .resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
                    rows.push(
                        div()
                            .w_full()
                            .pb(p.px(20.0))
                            .flex()
                            .gap(p.px(gap))
                            .children(row_cards)
                            .into_any_element(),
                    );
                }
                rows
            }),
        )
        .flex_1()
        .min_h(p.px(0.0))
        .w_full()
        .pb(p.px(36.0))
        .into_any_element()
    }
}
