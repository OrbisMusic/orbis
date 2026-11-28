mod cells;
mod header;
mod menu;

use super::state::{calc_played_pct, format_played_ago};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use cells::{album_cell, artist_cell, track_cell};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
pub use header::render_history_table_header;
use menu::render_row_menu;
use orbis_types::{PlayHistoryEntry, Track, format_clock};

const COL_PLAYED_W: f32 = 132.0;
const COL_COVER_SLOT_W: f32 = 66.0;
const COL_PROG_W: f32 = 104.0;
const COL_OPT_W: f32 = 44.0;

pub fn history_col_flags(content_w: f32) -> (bool, bool, f32, f32, f32) {
    let show_album = content_w >= 700.0;
    let show_artist = content_w >= 540.0;
    let played_w = if content_w >= 640.0 {
        COL_PLAYED_W
    } else {
        104.0
    };
    let prog_w = if content_w >= 640.0 { COL_PROG_W } else { 88.0 };
    let track_min = if content_w >= 820.0 { 180.0 } else { 136.0 };
    (show_artist, show_album, played_w, prog_w, track_min)
}

#[allow(clippy::too_many_arguments)]
pub fn render_history_row(
    entry: &PlayHistoryEntry,
    tr: &Track,
    is_active_entry: bool,
    is_live_playing: bool,
    now_unix: u64,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let (show_artist, show_album, played_w, prog_w, track_min) =
        history_col_flags(app.layout.content_w);
    let entry_id = entry.id;
    let menu_open = app.history_view.row_menu_id == Some(entry_id);
    let live_pct = if is_active_entry {
        entry
            .played_pct
            .max(calc_played_pct(app.session.elapsed, tr.duration))
    } else {
        entry.played_pct
    };
    let played_label = if is_live_playing {
        t(loc, "history.playing_now").to_string()
    } else {
        format_played_ago(entry.played_at_unix, now_unix, loc)
    };
    let progress_text = format!("{live_pct}% / {}", format_clock(tr.duration));
    let row_bg = if is_active_entry {
        Rgba {
            a: 0.11,
            ..p.accent
        }
    } else {
        rgba(0x00000000)
    };
    let hover_bg = Rgba {
        a: 0.07,
        ..p.accent
    };

    let track_cell = track_cell(tr, is_active_entry, track_min, p);
    let artist_cell = artist_cell(entry_id, tr, p, cx);
    let album_cell = album_cell(entry_id, tr, p, cx);

    div()
        .id(SharedString::from(format!("hist-row-{entry_id}")))
        .relative()
        .w_full()
        .h(p.px(68.0))
        .bg(row_bg)
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .w(p.px(played_w))
                .pr(p.px(10.0))
                .flex_shrink_0()
                .overflow_hidden()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .when(is_live_playing, |el| {
                    el.child(icon_svg("audio-lines", 13.0 * p.m.zoom, p.accent))
                })
                .child(
                    div()
                        .min_w(px(0.0))
                        .text_size(p.text(12.2))
                        .text_color(if is_live_playing { p.accent } else { p.muted })
                        .truncate()
                        .child(played_label),
                ),
        )
        .child(track_cell)
        .child(
            div()
                .w(p.px(prog_w))
                .px(p.px(8.0))
                .flex_shrink_0()
                .overflow_hidden()
                .font_family(app.engine_ui.theme_metrics.mono_font.clone())
                .text_size(p.text(12.2))
                .text_color(p.subtle)
                .truncate()
                .child(progress_text),
        )
        .when(show_artist, |el| el.child(artist_cell))
        .when(show_album, |el| el.child(album_cell))
        .child(
            div()
                .relative()
                .w(p.px(COL_OPT_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("hist-opt-{entry_id}")))
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .bg(if menu_open {
                            p.active_glass
                        } else {
                            rgba(0x00000000)
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg(
                            "ellipsis",
                            16.0 * p.m.zoom,
                            if menu_open { p.accent } else { p.subtle },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.history_view.header_menu_open = false;
                            this.history_view.row_menu_id =
                                if menu_open { None } else { Some(entry_id) };
                            cx.notify();
                        })),
                )
                .when(menu_open, |el| {
                    el.child(render_row_menu(app, entry_id, tr, p, cx))
                }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_from_history(entry_id);
            cx.notify();
        }))
        .into_any_element()
}
