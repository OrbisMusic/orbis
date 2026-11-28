use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use std::path::PathBuf;

pub(crate) struct AlbumCardData {
    pub key: String,
    pub lead_id: String,
    pub album: String,
    pub artist: String,
    pub cover_path: Option<PathBuf>,
    pub track_ids: Vec<String>,
}

pub(crate) fn render_album_card(
    (row_idx, col_idx): (usize, usize),
    card_h: f32,
    card: &AlbumCardData,
    cur_id: &str,
    is_live: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (key, album_name, album_ids) =
        (card.key.clone(), card.album.clone(), card.track_ids.clone());
    let playing = is_live && card.track_ids.iter().any(|id| id == cur_id);
    let (z, r10) = (p.m.zoom, f32::from(p.r(10.0)));

    div()
        .id(SharedString::from(format!("alb-card-{row_idx}-{col_idx}")))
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
                .child(render_cover_fill(
                    card.cover_path.as_deref(),
                    &card.lead_id,
                    60.0 * z,
                    r10,
                ))
                .child(corner_mask(r10, p.canvas))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(p.r(10.0))
                        .border(p.bw())
                        .border_color(rgba(0xffffff18))
                        .hover(|s| s.border_color(p.accent)),
                )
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
                        .child(play_pause_icon(
                            SharedString::from(format!("alb-morph-{row_idx}-{col_idx}")),
                            playing,
                            15.5 * z,
                            p.primary_ink,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let is_cur = this
                                .current_track()
                                .is_some_and(|c| album_ids.iter().any(|id| id == &c.id));
                            if is_cur {
                                this.toggle_play();
                            } else {
                                this.start_queue(album_ids.clone(), 0, album_name.clone(), None);
                            }
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .mt(p.px(9.0))
                .text_size(p.text(13.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .truncate()
                .child(card.album.clone()),
        )
        .child(
            div()
                .mt(p.px(2.0))
                .text_size(p.text(12.2))
                .text_color(p.muted)
                .truncate()
                .child(card.artist.clone()),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.album_filter_active = false;
            this.selected_album = Some(key.clone());
            cx.notify();
        }))
        .into_any_element()
}

pub(crate) fn render_filter_control(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let filter_w = (app.layout.content_w - 40.0).clamp(140.0, 216.0);
    if app.album_filter_active || !app.album_filter.is_empty() {
        return div()
            .id("albums-filter-box")
            .w(p.px(filter_w))
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(if app.album_filter_active {
                p.accent
            } else {
                p.edge
            })
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .child(icon_svg(
                "search",
                13.0 * z,
                if app.album_filter_active {
                    p.accent
                } else {
                    p.muted
                },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(p.text(12.2))
                            .text_color(if app.album_filter.is_empty() {
                                p.muted
                            } else {
                                p.ink
                            })
                            .truncate()
                            .child(if app.album_filter.is_empty() {
                                t(loc, "albums.filter_placeholder").into()
                            } else {
                                app.album_filter.clone()
                            }),
                    )
                    .when(app.album_filter_active, |el| {
                        el.child(
                            div()
                                .ml(p.px(1.0))
                                .w(p.px(1.5))
                                .h(p.px(13.0))
                                .bg(p.accent)
                                .flex_shrink_0(),
                        )
                    }),
            )
            .child(
                div()
                    .id("albums-filter-clear")
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * z, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.album_filter.clear();
                        this.album_filter_active = false;
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.album_filter_active = true;
                cx.notify();
            }))
            .into_any_element();
    }
    div()
        .id("albums-filter-btn")
        .h(p.px(30.0))
        .px(p.px(10.0))
        .rounded(p.r(8.0))
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.subtle)
        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
        .child(icon_svg("search", 13.5 * z, p.muted))
        .child(t(loc, "albums.filter"))
        .on_click(cx.listener(|this, _, _, cx| {
            this.album_filter_active = true;
            cx.notify();
        }))
        .into_any_element()
}
