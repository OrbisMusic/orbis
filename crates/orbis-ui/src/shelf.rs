use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, img, prelude::*, px, rgb, rgba,
};
use std::path::Path;
use std::sync::Arc;

pub fn render_shelf(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let page_size = 5_usize;
    let max_offset = app.tracks.len().saturating_sub(page_size);
    let offset = app.shelf_offset.min(max_offset);
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.audio.is_playing();

    let mut cards = Vec::with_capacity(page_size);
    for t in app.tracks.iter().skip(offset).take(page_size) {
        let tid = t.id.clone();
        let tid_play = t.id.clone();
        let playing = t.id == cur_id && is_live;
        let cover = t.cover_path.as_deref().map(Arc::<Path>::from);

        cards.push(
            div()
                .flex_1()
                .min_w(px(136.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .id(SharedString::from(format!("card-cover-{tid}")))
                        .relative()
                        .w_full()
                        .h(px(176.0))
                        .rounded(px(9.0))
                        .overflow_hidden()
                        .bg(rgb(0x292932))
                        .border_1()
                        .border_color(rgba(0xffffff18))
                        .cursor_pointer()
                        .when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover)))
                        .child(
                            div()
                                .id(SharedString::from(format!("card-play-{tid_play}")))
                                .absolute()
                                .right(px(10.0))
                                .bottom(px(10.0))
                                .size(px(36.0))
                                .rounded(px(999.0))
                                .bg(p.accent)
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|s| s.opacity(0.9))
                                .child(icon_svg(if playing { "pause-fill" } else { "play-fill" }, 14.5, p.primary_ink))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if this.current_track().map(|c| c.id.as_str()) == Some(tid_play.as_str()) {
                                        this.toggle_play();
                                    } else {
                                        this.start_track_from_shelf(&tid_play);
                                    }
                                    cx.notify();
                                })),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AlbumDetail(tid.clone()));
                            cx.notify();
                        })),
                )
                .child(div().mt(px(10.0)).text_size(px(14.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t.album.clone()))
                .child(div().mt(px(2.0)).text_size(px(12.6)).text_color(p.muted).truncate().child(t.artist.clone()))
                .into_any_element(),
        );
    }

    let loc = app.session.locale;
    let count_str = app.tracks.len().to_string();
    div()
        .mt(px(28.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(12.0))
                        .child(div().text_size(px(23.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "shelf.title")))
                        .child(div().text_size(px(12.5)).text_color(p.muted).child(tf(loc, "shelf.albums_count", &[("n", &count_str)]))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("shelf-prev")
                                .size(px(29.0))
                                .rounded(px(999.0))
                                .bg(p.card_glass)
                                .border_1()
                                .border_color(p.edge)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .opacity(if offset == 0 { 0.38 } else { 1.0 })
                                .child(icon_svg("chevron-left", 14.0, p.subtle))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shelf_offset = this.shelf_offset.saturating_sub(1);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("shelf-next")
                                .size(px(29.0))
                                .rounded(px(999.0))
                                .bg(p.card_glass)
                                .border_1()
                                .border_color(p.edge)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .opacity(if offset >= max_offset { 0.38 } else { 1.0 })
                                .child(icon_svg("chevron-right", 14.0, p.subtle))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.shelf_offset = (this.shelf_offset + 1).min(max_offset);
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(div().flex().gap(px(18.0)).children(cards))
        .into_any_element()
}
