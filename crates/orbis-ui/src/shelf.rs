use crate::album_logic::{AlbumSort, AlbumViewQuery};
use crate::assets::icon_svg;
use crate::carousel_drag::{CarouselKind, visual_dx};
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::view_controls::render_sort_select;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, canvas, div, prelude::FluentBuilder, relative, rgb, rgba,
};

pub fn render_shelf(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let q = AlbumViewQuery { liked: &[], liked_rev: 0, fav_only: false, query: "", sort: app.shelf_sort, stats_rev: app.stats_rev };
    let view = app.album_cache.view("shelf", &app.tracks, app.tracks_rev, &q, &app.session.ratings, &app.album_dates);
    let albums = &view.cards;
    let page_size = app.layout.shelf_cols();
    let card_gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(page_size, card_gap);
    // Two rows, filled column by column, so the carousel still moves one column at a time.
    let columns: Vec<_> = albums.chunks(SHELF_ROWS).collect();
    let max_offset = columns.len().saturating_sub(page_size);
    let offset = app.shelf_offset.min(max_offset);
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();

    // Render one neighbour on each side so a drag reveals them, Embla-style.
    // While a drag is held, render one neighbour on each side so it can slide in, Embla-style.
    let held = app.carousel_drag.is_some_and(|d| d.kind == CarouselKind::Shelf);
    let first = if held { offset.saturating_sub(1) } else { offset };
    let end = (offset + page_size + usize::from(held)).min(columns.len());
    let lead_extra = (offset - first) as f32;
    let slot = 1.0 / page_size as f32;
    let drag_dx = visual_dx(app.carousel_dx(CarouselKind::Shelf), offset == 0, offset >= max_offset);
    let entity = cx.entity().downgrade();
    let zoom = p.m.zoom;

    let mut cols = Vec::with_capacity(page_size + 2);
    for &col in columns.iter().skip(first).take(end.saturating_sub(first)) {
        let mut cards = Vec::with_capacity(SHELF_ROWS);
        for grp in col {
            let tid = grp.lead_id.clone();
            let key = grp.key.clone();
            let album_ids = grp.track_ids.clone();
            let album_name = grp.album.clone();
            let playing = is_live && grp.track_ids.iter().any(|id| id == cur_id);

            cards.push(
                div()
                    .group("shelf-card")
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
                            .child(render_cover_fill(grp.cover_path.as_deref(), &grp.key, p.r(10.0)))
                            .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18)))
                            .child(
                                div()
                                    .id(SharedString::from(format!("card-play-{tid}")))
                                    .icon_tip(t(app.session.locale, if playing { "hero.pause" } else { "track.play" }), p)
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
                                    .when(!playing, |el| el.opacity(0.0).group_hover("shelf-card", |s| s.opacity(1.0)))
                                    .child(play_pause_icon(SharedString::from(format!("shelf-play-morph-{tid}")), playing, 16.5, p.primary_ink))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let is_cur = this.current_track().is_some_and(|c| album_ids.iter().any(|id| id == &c.id));
                                        if is_cur {
                                            this.toggle_play();
                                        } else {
                                            this.start_queue(album_ids.to_vec(), 0, album_name.clone(), None);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_albums();
                                this.selected_album = Some(key.clone());
                                cx.notify();
                            })),
                    )
                    .child(div().mt(p.px(10.0)).text_size(p.text(14.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(grp.album.clone()))
                    .child(div().mt(p.px(2.0)).text_size(p.text(12.6)).text_color(p.muted).truncate().child(grp.artist.clone()))
                    .into_any_element(),
            );
        }
        cols.push(
            // Slot = (row + gap) / cols; padding gap/2 each side gives the gap between cards.
            div().w(relative(slot)).flex_shrink_0().px(p.px(card_gap / 2.0)).flex().flex_col().gap(p.px(card_gap)).children(cards),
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
                        .items_center()
                        .gap(p.px(12.0))
                        .child(div().text_size(p.text(23.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "shelf.title")))
                        .child(div().text_size(p.text(12.5)).text_color(p.muted).child(tf(loc, "shelf.albums_count", &[("n", &count_str)]))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(render_sort_select(
                            "shelf-sort",
                            app.shelf_sort,
                            AlbumSort::next,
                            AlbumSort::label_key,
                            |a, v| {
                                a.shelf_sort = v;
                                a.shelf_offset = 0;
                            },
                            29.0,
                            app,
                            p,
                            cx,
                        ))
                        .child(
                            div()
                                .id("shelf-prev")
                                .icon_tip(t(loc, "tip.previous"), p)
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
                                .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.subtle))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shelf_offset = this.shelf_offset.saturating_sub(1);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("shelf-next")
                                .icon_tip(t(loc, "tip.next"), p)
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
                                .child(icon_svg("chevron-right", 14.0 * p.m.zoom, p.subtle))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.shelf_offset = (this.shelf_offset + 1).min(max_offset);
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            div()
                .id("shelf-row")
                .w_full()
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, _| {
                        this.begin_carousel_drag(CarouselKind::Shelf, ev.position.x);
                    }),
                )
                // A real drag swallows the release so the card under the pointer doesn't open.
                .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
                    if this.carousel_drag.is_some_and(|d| d.kind == CarouselKind::Shelf && d.moved()) {
                        this.finish_carousel_drag();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .on_scroll_wheel(cx.listener(move |this, ev: &ScrollWheelEvent, _, cx| {
                    let d = ev.delta.pixel_delta(gpui::px(16.0));
                    let (dx, dy) = (f32::from(d.x), f32::from(d.y));
                    if dx.abs() <= dy.abs() {
                        return; // vertical: let the page scroll
                    }
                    cx.stop_propagation();
                    let step = horizontal_steps(dx, &mut this.shelf_wheel_accum);
                    let next = this.shelf_offset.min(max_offset).saturating_add_signed(step).min(max_offset);
                    if next != this.shelf_offset {
                        this.shelf_offset = next;
                        cx.notify();
                    }
                }))
                // Measures the visible row so a released drag snaps by one real card width.
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            let step = (f32::from(bounds.size.width) / zoom + card_gap) / page_size as f32;
                            let _ = entity.update(cx, |app, _| app.shelf_step_px = step);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(div().relative().left(p.px(drag_dx)).child(
                    // Bleeds gap/2 past each edge so the slots line up with the row edges.
                    div().mx(p.px(-card_gap / 2.0)).child(div().relative().left(relative(-lead_extra * slot)).flex().children(cols)),
                )),
        )
        .into_any_element()
}

pub(crate) const SHELF_ROWS: usize = 2;

/// Pixels of horizontal swipe per one-card shift.
const PX_PER_CARD: f32 = 60.0;

/// Converts horizontal wheel pixels into card steps (swipe left = forward), keeping the remainder.
fn horizontal_steps(dx: f32, accum: &mut f32) -> isize {
    *accum -= dx;
    let n = (*accum / PX_PER_CARD).trunc();
    *accum -= n * PX_PER_CARD;
    n as isize
}

#[cfg(test)]
mod tests {
    use super::horizontal_steps;

    #[test]
    fn horizontal_steps_accumulates_and_keeps_remainder() {
        let mut acc = 0.0;
        assert_eq!(horizontal_steps(-40.0, &mut acc), 0);
        assert_eq!(horizontal_steps(-40.0, &mut acc), 1);
        assert_eq!(horizontal_steps(130.0, &mut acc), -1);
        assert_eq!(acc, -50.0);
    }
}
