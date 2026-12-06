mod cells;
mod empty;
mod empty_library;
mod options;

pub use empty::{render_empty_state, render_filtered_empty};
pub(crate) use empty_library::{action, orbit};
pub use empty_library::{render_empty_library_card, render_empty_library_skeleton};

use super::hover_actions::bind_row_hover;
use super::state::{TableScope, format_spec_label};
use super::table_header::{COL_FMT_W, COL_GENRE_W, COL_IDX_W, COL_LEN_W, COL_PLAYS_W, COL_RATING_W};
use crate::assets::icon_svg;
use crate::genre_catalog::resolve_track_genre;
use crate::playlist::rows::{DraggedPlaylistRow, bind_playlist_drop, playlist_insert_line, render_row_popover};
use crate::playlist::state::drop_target;
use crate::rating::{render_rating, track_key};
use crate::state::OrbisApp;
use crate::theme::Palette;
pub(crate) use cells::{FilterLinkStyle, render_filter_link_cell};
use cells::{render_album_cell, render_artist_cell, render_title_group};
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled,
    canvas, div, prelude::*, rgba,
};
use options::{render_hover_bar_overlay, render_options_cell};
use orbis_types::{Track, format_clock};

#[allow(clippy::too_many_arguments)]
pub fn render_track_table_row(
    scope: TableScope,
    tr: &Track,
    row_num: usize,
    // Position in the open playlist (Playlist scope only): duplicates get their own row, drag and menu.
    slot: Option<usize>,
    is_current: bool,
    is_playing: bool,
    liked: bool,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let cols = app.layout.tracks_visible_cols(app.table_view(scope).columns);
    let (track_min, artist_min, album_min) = app.layout.tracks_flex_mins();
    let tid_detail = tr.id.clone();
    let (tid_row_sel, tid_idx_sel) = (tr.id.clone(), tr.id.clone());
    let row_idx = row_num.saturating_sub(1);
    let inspector_open = app.engine_ui.tag_inspector.open;
    let is_selected = inspector_open && app.engine_ui.tag_inspector.selection.is_selected(&tr.id);
    let uid = slot.map_or_else(|| tr.id.clone(), |s| format!("{s}-{}", tr.id));
    let row_key = format!("tracks-row-{uid}");
    let pl = slot.zip(match &app.nav {
        crate::state::ActiveNav::Playlist(k) => app.session.playlists.iter().find(|x| &x.key == k),
        _ => None,
    });
    let can_reorder = pl.is_some_and(|(_, pl)| pl.smart.is_none()) && app.table_view(scope).custom_order();
    let drag = app.playlist_view.drag.filter(|_| pl.is_some() && cx.has_active_drag());
    let is_drag_src = drag.is_some_and(|(from, _)| Some(from) == slot);
    // Only draw the insertion line where dropping would actually move the row.
    let line_gap = drag.and_then(|(from, gap)| drop_target(from, gap).map(|_| gap));
    let (line_top, line_bottom) = pl.map_or((false, false), |(s, pl)| (line_gap == Some(s), s + 1 == pl.songs.len() && line_gap == Some(s + 1)));
    let row_hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
    let show_grip = can_reorder && if drag.is_some() { is_drag_src } else { row_hovered };
    let menu_open = slot.is_some() && app.playlist_view.row_menu_idx == slot;
    let show_actions = app.table_view(scope).actions_row.as_deref() == Some(row_key.as_str());
    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let row_bg = if is_selected {
        Rgba { a: 0.16, ..p.accent }
    } else if is_current {
        Rgba { a: 0.13, ..p.accent }
    } else {
        rgba(0x00000000)
    };
    let hover_bg = Rgba { a: 0.08, ..p.accent };

    let flash = app.alpha_flash_for_track(scope, row_idx);
    let f_str = |col| flash.filter(|(c, _)| *c == col).map(|(_, s)| s);
    let (title_group, bar_left, row_w, bar_w) = render_title_group(scope, tr, &uid, &row_key, track_min, is_current, liked, cols.index, app, p, cx);
    let artist_cell = crate::alpha_bar::flash_cell(
        render_artist_cell(scope, tr, &uid, artist_min, app.session.locale, p, cx),
        f_str(super::state::TrackSortColumn::Artist),
        p,
    );
    let album_cell =
        crate::alpha_bar::flash_cell(render_album_cell(scope, tr, &uid, album_min, app.session.locale, p, cx), f_str(super::state::TrackSortColumn::Album), p);
    let title_group = crate::alpha_bar::flash_cell(title_group, f_str(super::state::TrackSortColumn::Title), p);
    let opt_cell = render_options_cell(scope, tr, &uid, slot, menu_open, app, p, cx);

    div()
        .id(SharedString::from(row_key.clone()))
        .relative()
        .w_full()
        .h(p.px(62.0))
        .py(p.px(8.0))
        .bg(row_bg)
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .cursor_pointer()
        .when(drag.is_none(), |el| el.hover(move |s| s.bg(hover_bg)))
        .when(is_drag_src, |el| el.opacity(0.35))
        .on_hover(bind_row_hover(row_key.clone(), cx))
        .when_some(pl.filter(|_| can_reorder), |el, (s, pl)| bind_playlist_drop(el, pl.key.clone(), s, cx))
        .child(canvas(move |b, _, _| row_w.set(f32::from(b.size.width)), |_, _, _, _| {}).absolute().size_full())
        .when(is_current && !cols.index, |el| el.child(div().absolute().left_0().w(p.px(3.0)).h(p.px(28.0)).rounded_r(p.r(3.0)).bg(p.accent)))
        .when(cols.index, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("tr-idx-{uid}")))
                    .w(p.px(COL_IDX_W))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(slot.filter(|_| can_reorder), |el, s| {
                        el.cursor(CursorStyle::OpenHand).on_drag(DraggedPlaylistRow::new(s, tr, p), |d, _, _, cx| cx.new(|_| d.clone()))
                    })
                    .when(inspector_open, |el| {
                        el.cursor_pointer().on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.toggle_tag_row_selection(scope, row_idx, tid_idx_sel.clone(), ev.modifiers(), cx);
                        }))
                    })
                    .child(if show_grip {
                        div()
                            .size(p.px(26.0))
                            .rounded(p.r(7.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if is_drag_src { p.active_glass } else { rgba(0x00000000) })
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("grip-vertical", 15.0 * p.m.zoom, if is_drag_src { p.accent } else { p.subtle }))
                            .into_any_element()
                    } else if inspector_open {
                        div()
                            .size(p.px(18.0))
                            .rounded(p.r(5.0))
                            .border(p.bw())
                            .border_color(if is_selected { p.accent } else { p.edge })
                            .bg(if is_selected { p.accent } else { rgba(0x00000000) })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(is_selected, |b| b.child(icon_svg("check", 12.0 * p.m.zoom, p.primary_ink)))
                            .into_any_element()
                    } else if is_playing {
                        icon_svg("audio-lines", 13.5 * p.m.zoom, p.accent).into_any_element()
                    } else {
                        div().text_size(p.text(12.4)).text_color(if is_current { p.accent } else { p.muted }).child(row_num.to_string()).into_any_element()
                    }),
            )
        })
        .child(title_group)
        .when(cols.length, |el| {
            el.child(
                div()
                    .w(p.px(COL_LEN_W))
                    .px(p.px(10.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .text_size(p.text(12.4))
                    .text_color(p.subtle)
                    .truncate()
                    .child(format_clock(tr.duration)),
            )
        })
        .when(cols.artist, |el| el.child(artist_cell))
        .when(cols.album, |el| el.child(album_cell))
        .when(cols.format, |el| {
            let fmt_filter = tr.format.clone();
            el.child(
                crate::alpha_bar::flash_cell(
                    div().id(SharedString::from(format!("tr-fmt-{uid}"))).w(p.px(COL_FMT_W)).px(p.px(10.0)).flex_shrink_0(),
                    f_str(super::state::TrackSortColumn::Format),
                    p,
                )
                .gap(p.px(5.0))
                .overflow_hidden()
                .cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(div().flex_shrink_0().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(fmt_tag))
                .child(div().min_w(p.px(0.0)).text_size(p.text(11.2)).text_color(p.muted).truncate().child(fmt_detail))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let tv = this.table_view_mut(scope);
                    tv.focus_format = Some(fmt_filter.clone());
                    tv.active_search = None;
                    this.invalidate(crate::region_views::Dirty::Pages, cx);
                })),
            )
        })
        .when(cols.genre, |el| {
            el.child(
                crate::alpha_bar::flash_cell(div().w(p.px(COL_GENRE_W)).px(p.px(10.0)).flex_shrink_0(), f_str(super::state::TrackSortColumn::Genre), p)
                    .overflow_hidden()
                    .child(div().min_w(p.px(0.0)).text_size(p.text(12.2)).text_color(p.subtle).truncate().child(resolve_track_genre(tr))),
            )
        })
        .when(cols.rating, |el| el.child(div().w(p.px(COL_RATING_W)).px(p.px(8.0)).flex_shrink_0().child(render_rating(app, track_key(&tr.id), 11.0, p, cx))))
        .when(cols.plays, |el| {
            let n = crate::tracks::play_count(&app.session.play_counts, tr);
            el.child(
                div()
                    .w(p.px(COL_PLAYS_W))
                    .px(p.px(10.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(p.text(12.2))
                    .text_color(p.muted)
                    .when(n > 0, |el| el.child(n.to_string())),
            )
        })
        .child(opt_cell.when_some(pl.filter(|_| menu_open), |el, (s, pl)| el.relative().child(render_row_popover(app, pl, s, tr, p, cx))))
        .when(line_top, |el| el.child(playlist_insert_line(true, p)))
        .when(line_bottom, |el| el.child(playlist_insert_line(false, p)))
        .when(show_actions && !menu_open && drag.is_none(), |el| {
            el.child(render_hover_bar_overlay(scope, &row_key, &tr.id, is_playing, bar_left, bar_w, app, p, cx))
        })
        .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
            if this.engine_ui.tag_inspector.open && (ev.modifiers().platform || ev.modifiers().shift) {
                this.toggle_tag_row_selection(scope, row_idx, tid_row_sel.clone(), ev.modifiers(), cx);
                return;
            }
            this.open_track_detail(&tid_detail, cx);
            this.invalidate(crate::region_views::Dirty::Nav, cx);
        }))
        .into_any_element()
}
