use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::library_query::{LibraryQuery, Listing, QuerySort};
use orbis_types::{Playlist, Track, format_clock};
use std::collections::HashSet;

/// Matches the drawer looks through for the tracks not in the playlist yet; it lists eight.
const CANDIDATE_WINDOW: u64 = 256;
const SHOWN: usize = 8;

pub fn render_add_tracks_panel(app: &OrbisApp, pl: &Playlist, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let q = &app.playlist_view.add_query;
    let src = &app.pages.user.picker;
    let window = src.total().unwrap_or(0).min(CANDIDATE_WINDOW);
    let listing = Listing::Tracks(LibraryQuery { any_q: q.trim().to_lowercase(), sort: QuerySort::Index, ..LibraryQuery::default() });
    after_render(cx, move |pages, cx| {
        pages.user.picker.set_listing(listing);
        pages.user.picker.want(0..window, cx);
    });
    // New tracks first, then the ones already in the playlist, both in library order.
    let in_pl: HashSet<&str> = pl.songs.iter().map(String::as_str).collect();
    type PickerTrack<'a> = (&'a Track, bool);
    let (mut fresh, mut already): (Vec<PickerTrack<'_>>, Vec<PickerTrack<'_>>) = (Vec::new(), Vec::new());
    for tr in (0..window).map_while(|n| src.row(n)) {
        if fresh.len() == SHOWN {
            break;
        }
        if !in_pl.contains(tr.id.as_str()) {
            fresh.push((tr, false));
        } else if already.len() < SHOWN {
            already.push((tr, true));
        }
    }
    fresh.extend(already);
    fresh.truncate(SHOWN);
    let cands = fresh;
    let pl_key = pl.key.clone();

    let rows: Vec<AnyElement> = cands
        .iter()
        .map(|&(tr, already)| {
            let (tid, key_add) = (tr.id.clone(), pl_key.clone());
            div()
                .id(SharedString::from(format!("pl-cand-{}", tr.id)))
                .w_full()
                .h(p.px(48.0))
                .px(p.px(10.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .hover(|s| s.bg(gpui::Rgba { a: 0.08, ..p.accent }))
                .child(div().size(p.px(34.0)).rounded(p.r(5.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_track_cover(tr, p.r(5.0))))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                        .child(div().text_size(p.text(11.4)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                )
                .child(div().text_size(p.text(11.6)).text_color(p.muted).flex_shrink_0().child(format_clock(tr.duration)))
                .child(
                    div()
                        .id(SharedString::from(format!("pl-cand-add-{}", tr.id)))
                        .h(p.px(28.0))
                        .px(p.px(11.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .bg(if already { p.active_glass } else { p.primary_btn })
                        .border(p.bw())
                        .border_color(if already { p.badge_border } else { rgba(0x00000000) })
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .child(icon_svg(if already { "check" } else { "plus" }, 12.5 * p.m.zoom, if already { p.accent } else { p.primary_ink }))
                        .child(
                            div()
                                .text_size(p.text(11.6))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if already { p.accent } else { p.primary_ink })
                                .child(t(loc, if already { "playlist.added_btn" } else { "playlist.add_btn" })),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !already {
                                this.add_track_to_playlist(&key_add, &tid);
                                this.invalidate_each(
                                    [
                                        crate::region_views::Dirty::Library,
                                        crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)),
                                    ],
                                    cx,
                                );
                            }
                        })),
                )
                .into_any_element()
        })
        .collect();

    div()
        .w_full()
        .mb(p.px(18.0))
        .p(p.px(14.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex_1()
                        .h(p.px(34.0))
                        .px(p.px(11.0))
                        .rounded(p.r(9.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.accent)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(icon_svg("search", 13.5 * p.m.zoom, p.accent))
                        .child(crate::text_field::field_text(q, t(loc, "playlist.add_placeholder"), true, 13.0, p).text_size(p.text(12.6)))
                        .when(!q.is_empty(), |el| {
                            el.child(
                                div()
                                    .id("pl-add-q-clr")
                                    .icon_tip(t(loc, "tip.clear"), p)
                                    .size(p.px(18.0))
                                    .rounded(p.r(999.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.playlist_view.add_query.clear();
                                        this.invalidate(
                                            crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)),
                                            cx,
                                        );
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .id("pl-add-close")
                        .icon_tip(t(loc, "tip.close"), p)
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 15.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.playlist_view.add_drawer_open = false;
                            this.playlist_view.add_query.clear();
                            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)), cx);
                        })),
                ),
        )
        .when(rows.is_empty(), |el| el.child(div().py(p.px(14.0)).text_size(p.text(12.6)).text_color(p.muted).child(t(loc, "playlist.no_candidates"))))
        .when(!rows.is_empty(), |el| el.child(div().flex().flex_col().gap(p.px(2.0)).children(rows)))
        .into_any_element()
}
