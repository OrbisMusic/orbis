use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::library_logic::group_albums;
use crate::play_morph::play_pause_icon;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, rgb, rgba,
};

pub fn render_shelf(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let albums = group_albums(&app.tracks);
    let page_size = app.layout.shelf_cols();
    let card_gap = if app.layout.content_w < 640.0 {
        12.0
    } else {
        18.0
    };
    let card_h = app.layout.album_card_h(page_size, card_gap);
    let max_offset = albums.len().saturating_sub(page_size);
    let offset = app.shelf_offset.min(max_offset);
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let (z, r10) = (p.m.zoom, f32::from(p.r(10.0)));

    let mut cards = Vec::with_capacity(page_size);
    for grp in albums.iter().skip(offset).take(page_size) {
        let lead = grp.lead;
        let tid = lead.id.clone();
        let album_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
        let album_name = lead.album.clone();
        let playing = is_live && grp.tracks.iter().any(|t| t.id == cur_id);

        cards.push(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .id(SharedString::from(format!("card-cover-{tid}")))
                        .relative()
                        .w_full()
                        .h(p.px(card_h))
                        .rounded(p.r(10.0))
                        .overflow_hidden()
                        .bg(rgb(0x292932))
                        .cursor_pointer()
                        .child(render_cover_fill(
                            lead.cover_path.as_deref(),
                            &lead.id,
                            62.0 * z,
                            r10,
                        ))
                        .child(corner_mask(r10, p.canvas))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(p.r(10.0))
                                .border(p.bw())
                                .border_color(rgba(0xffffff18)),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("card-play-{tid}")))
                                .absolute()
                                .right(p.px(10.0))
                                .bottom(p.px(10.0))
                                .size(p.px(36.0))
                                .rounded(p.r(999.0))
                                .bg(p.accent)
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|s| s.opacity(0.9))
                                .child(play_pause_icon(
                                    SharedString::from(format!("shelf-play-morph-{tid}")),
                                    playing,
                                    16.5 * z,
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
                                        this.start_queue(
                                            album_ids.clone(),
                                            0,
                                            album_name.clone(),
                                            None,
                                        );
                                    }
                                    cx.notify();
                                })),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AlbumDetail(tid.clone()));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .mt(p.px(10.0))
                        .text_size(p.text(14.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(lead.album.clone()),
                )
                .child(
                    div()
                        .mt(p.px(2.0))
                        .text_size(p.text(12.6))
                        .text_color(p.muted)
                        .truncate()
                        .child(lead.artist.clone()),
                )
                .into_any_element(),
        );
    }

    let loc = app.session.locale;
    let count_str = albums.len().to_string();
    div()
        .w_full()
        .min_w(p.px(0.0))
        .mt(p.px(28.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(p.px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(p.px(12.0))
                        .child(
                            div()
                                .text_size(p.text(23.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "shelf.title")),
                        )
                        .child(div().text_size(p.text(12.5)).text_color(p.muted).child(tf(
                            loc,
                            "shelf.albums_count",
                            &[("n", &count_str)],
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(
                            div()
                                .id("shelf-prev")
                                .size(p.px(29.0))
                                .rounded(p.r(999.0))
                                .bg(rgba(0x00000000))
                                .border(p.bw())
                                .border_color(p.edge)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .opacity(if offset == 0 { 0.38 } else { 1.0 })
                                .child(icon_svg("chevron-left", 14.0 * z, p.subtle))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shelf_offset = this.shelf_offset.saturating_sub(1);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("shelf-next")
                                .size(p.px(29.0))
                                .rounded(p.r(999.0))
                                .bg(rgba(0x00000000))
                                .border(p.bw())
                                .border_color(p.edge)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .opacity(if offset >= max_offset { 0.38 } else { 1.0 })
                                .child(icon_svg("chevron-right", 14.0 * z, p.subtle))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.shelf_offset = (this.shelf_offset + 1).min(max_offset);
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(div().flex().gap(p.px(card_gap)).children(cards))
        .into_any_element()
}
