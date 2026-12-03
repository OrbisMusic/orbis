use crate::carousel_drag::{CarouselKind, visual_dx};
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::library_view::{after_render, album_tracks_query};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, ScrollWheelEvent,
    SharedString, StatefulInteractiveElement, Styled, canvas, div, ease_out_quint, prelude::FluentBuilder, relative, rgb, rgba,
};
use header::render_shelf_header;
use orbis_types::Track;
use orbis_types::library_query::{AlbumQuery, Listing};
use std::time::Duration;

mod header;
#[cfg(test)]
mod tests;

pub fn render_shelf(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let src = &app.pages.shelf;
    let total = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let page_size = app.layout.shelf_cols();
    let rows = app.session.slots.clamped_shelf_rows();
    let card_gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(page_size, card_gap);
    // Fill row 1 across the viewport before wrapping; beyond `rows` full rows, fill column-major for O(1) paging.
    let ncols = shelf_col_count(total, page_size, rows);
    let max_offset = ncols.saturating_sub(page_size);
    let offset = app.shelf_offset.min(max_offset);
    let live_key = app.current_track().filter(|_| app.is_playing()).map(|t| t.cluster_key());

    // While a drag is held, render one neighbour on each side so it can slide in, Embla-style.
    let held = app.carousel_drag.is_some_and(|d| d.kind == CarouselKind::Shelf);
    let settle_dur = Duration::from_millis(340);
    let settle = (!held).then(|| app.active_settle(CarouselKind::Shelf, settle_dur)).flatten();
    let (first, end) = if held {
        (offset.saturating_sub(1), (offset + page_size + 1).min(ncols))
    } else if let Some(s) = settle {
        (offset.min(s.from_idx), (offset.max(s.from_idx) + page_size).min(ncols))
    } else {
        (offset, (offset + page_size).min(ncols))
    };
    let lead_extra = (offset - first) as f32;
    let slot = 1.0 / page_size as f32;
    let drag_dx = visual_dx(app.carousel_dx(CarouselKind::Shelf), offset == 0, offset >= max_offset);
    let entity = cx.entity().downgrade();
    let zoom = p.m.zoom;

    // Only the visible columns' albums are read, never the whole library.
    let cards = if total <= page_size * rows { 0..total as u64 } else { (first * rows).min(total) as u64..(end * rows).min(total) as u64 };
    let listing = Listing::Albums(AlbumQuery { sort: app.shelf_sort, ..AlbumQuery::default() });
    after_render(cx, move |pages, cx| {
        pages.shelf.set_listing(listing);
        pages.shelf.want(cards, cx);
    });

    let mut cols = Vec::with_capacity(page_size + 2);
    for col in first..end {
        let cards: Vec<AnyElement> = shelf_col_range(col, total, page_size, rows)
            .into_iter()
            .map(|i| match src.row(i as u64) {
                Some(lead) => render_card(lead, live_key.as_deref(), card_h, app, p, cx),
                // Not read yet: the cover's box, so the column keeps its height.
                None => div().w_full().h(p.px(card_h)).rounded(p.r(10.0)).bg(rgb(0x292932)).into_any_element(),
            })
            .collect();
        cols.push(
            // Slot = (row + gap) / cols; padding gap/2 each side gives the gap between cards.
            div().w(relative(slot)).flex_shrink_0().px(p.px(card_gap / 2.0)).flex().flex_col().gap(p.px(card_gap)).children(cards),
        );
    }

    let count_str = total.to_string();
    div()
        .w_full()
        .min_w(p.px(0.0))
        .mt(p.px(28.0))
        .flex()
        .flex_col()
        .child(render_shelf_header(app, &count_str, offset, max_offset, p, cx))
        .when(src.is_empty(), |el| el.child(crate::home_empty::render_shelf_empty(app, p, cx)))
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
                        this.invalidate_each(
                            [
                                crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Shelf)),
                                crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Home)),
                            ],
                            cx,
                        );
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
                    if step != 0 && this.step_shelf(step, max_offset) {
                        this.invalidate_each(
                            [
                                crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Shelf)),
                                crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Home)),
                            ],
                            cx,
                        );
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
                // Bleeds gap/2 past each edge so the slots line up with the row edges.
                .child({
                    let track = div().mx(p.px(-card_gap / 2.0)).child(div().relative().left(relative(-lead_extra * slot)).flex().children(cols));
                    if held {
                        div().relative().left(p.px(drag_dx)).child(track).into_any_element()
                    } else if let Some(s) = settle {
                        div()
                            .relative()
                            .child(track)
                            .with_animation(
                                SharedString::from(format!("shelf-settle-{}", s.seq)),
                                Animation::new(settle_dur).with_easing(ease_out_quint()),
                                move |el, t| el.left(p.px(s.from_px * (1.0 - t))),
                            )
                            .into_any_element()
                    } else {
                        track.into_any_element()
                    }
                }),
        )
        .into_any_element()
}

/// One card from its album's lead track; Play plays the album from its first track.
fn render_card(lead: &Track, live_key: Option<&str>, card_h: f32, app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let key = lead.cluster_key();
    let tid = lead.id.clone();
    let playing = live_key == Some(key.as_str());
    let (lead_id, album_name) = (lead.id.clone(), lead.album.clone());
    let (play_key, open_key) = (key.clone(), key.clone());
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
                .child(render_cover_fill(lead.cover_path.as_deref(), &key, p.r(10.0)))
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
                            if this.current_track().is_some_and(|c| c.cluster_key() == play_key) {
                                this.toggle_play();
                            } else {
                                // shortcut: with shuffle on the lead anchors the queue (the old first track, the lead unless it lacks a cover).
                                let start = this.session.shuffle.then(|| lead_id.clone());
                                this.start_query_queue(album_tracks_query(&play_key), start, false, album_name.clone());
                            }
                            this.invalidate(crate::region_views::Dirty::Queue, cx);
                        })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_albums();
                    this.selected_album = Some(open_key.clone());
                    this.invalidate(crate::region_views::Dirty::Nav, cx);
                })),
        )
        .child(div().mt(p.px(10.0)).text_size(p.text(14.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
        .child(div().mt(p.px(2.0)).text_size(p.text(12.6)).text_color(p.muted).truncate().child(lead.artist.clone()))
        .into_any_element()
}

fn shelf_col_count(total: usize, page_size: usize, rows: usize) -> usize {
    if total <= page_size * rows { total.min(page_size) } else { total.div_ceil(rows) }
}

fn shelf_col_range(col: usize, total: usize, page_size: usize, rows: usize) -> Vec<usize> {
    if total <= page_size * rows {
        (0..rows).filter_map(|r| (col + r * page_size < total).then_some(col + r * page_size)).collect()
    } else {
        let start = col * rows;
        (start..(start + rows).min(total)).collect()
    }
}

/// Pixels of horizontal swipe per one-card shift.
const PX_PER_CARD: f32 = 60.0;

/// Converts horizontal wheel pixels into card steps (swipe left = forward), keeping the remainder.
fn horizontal_steps(dx: f32, accum: &mut f32) -> isize {
    *accum -= dx;
    let n = (*accum / PX_PER_CARD).trunc();
    *accum -= n * PX_PER_CARD;
    n as isize
}
