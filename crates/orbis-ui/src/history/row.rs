use super::state::{calc_played_pct, format_played_ago};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Rgba, SharedString, StatefulInteractiveElement, Styled, deferred, div, prelude::*, rgb,
    rgba,
};
use orbis_types::{PlayHistoryEntry, Track, format_clock};

const COL_PLAYED_W: f32 = 132.0;
const COL_COVER_SLOT_W: f32 = 66.0;
const COL_PROG_W: f32 = 104.0;
const COL_OPT_W: f32 = 44.0;

pub fn history_col_flags(content_w: f32) -> (bool, bool, f32, f32, f32) {
    let show_album = content_w >= 700.0;
    let show_artist = content_w >= 540.0;
    let played_w = if content_w >= 640.0 { COL_PLAYED_W } else { 104.0 };
    let prog_w = if content_w >= 640.0 { COL_PROG_W } else { 88.0 };
    let track_min = if content_w >= 820.0 { 180.0 } else { 136.0 };
    (show_artist, show_album, played_w, prog_w, track_min)
}

pub fn render_history_table_header(app: &OrbisApp, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    let (show_artist, show_album, played_w, prog_w, track_min) = history_col_flags(app.layout.content_w);

    let mut track_hdr = div()
        .flex_1().min_w(p.px(track_min)).pr(p.px(10.0)).overflow_hidden()
        .flex().items_center()
        .child(div().w(p.px(COL_COVER_SLOT_W)).flex_shrink_0())
        .child(div().min_w(p.px(0.0)).text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.muted).truncate().child(t(loc, "history.col_track")));
    track_hdr.style().flex_grow = Some(2.2);

    let mut artist_hdr = div()
        .flex_1().min_w(p.px(110.0)).px(p.px(10.0)).overflow_hidden()
        .text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.muted).truncate()
        .child(t(loc, "history.col_artist"));
    artist_hdr.style().flex_grow = Some(1.1);

    let mut album_hdr = div()
        .flex_1().min_w(p.px(120.0)).px(p.px(10.0)).overflow_hidden()
        .text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.muted).truncate()
        .child(t(loc, "history.col_album"));
    album_hdr.style().flex_grow = Some(1.3);

    div()
        .w_full().h(p.px(36.0)).border_b(p.bw()).border_color(p.edge)
        .flex().items_center()
        .child(div().w(p.px(played_w)).pl(p.px(14.0)).pr(p.px(10.0)).flex_shrink_0().overflow_hidden().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.muted).truncate().child(t(loc, "history.col_played")))
        .child(track_hdr)
        .child(div().w(p.px(prog_w)).flex_shrink_0())
        .when(show_artist, |el| el.child(artist_hdr))
        .when(show_album, |el| el.child(album_hdr))
        .child(div().w(p.px(COL_OPT_W)).flex_shrink_0())
        .into_any_element()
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
    let (show_artist, show_album, played_w, prog_w, track_min) = history_col_flags(app.layout.content_w);
    let entry_id = entry.id;
    let menu_open = app.history_view.row_menu_id == Some(entry_id);
    let live_pct = if is_active_entry {
        entry.played_pct.max(calc_played_pct(app.session.elapsed, tr.duration))
    } else {
        entry.played_pct
    };
    let played_label = if is_live_playing {
        t(loc, "history.playing_now").to_string()
    } else {
        format_played_ago(entry.played_at_unix, now_unix, loc)
    };
    let progress_text = format!("{live_pct}% / {}", format_clock(tr.duration));
    let (artist_filter, album_key) = (tr.artist.clone(), tr.cluster_key());
    let row_bg = if is_active_entry { Rgba { a: 0.11, ..p.accent } } else { rgba(0x00000000) };
    let hover_bg = Rgba { a: 0.07, ..p.accent };

    let mut track_cell = div()
        .flex_1().min_w(p.px(track_min)).pr(p.px(10.0)).overflow_hidden()
        .flex().items_center()
        .child(
            div()
                .w(p.px(COL_COVER_SLOT_W)).flex_shrink_0().flex().items_center()
                .child(
                    div()
                        .size(p.px(50.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.card).flex_shrink_0()
                        .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 22.0, p.r(6.0))),
                ),
        )
        .child(
            div()
                .flex_1().min_w(p.px(0.0)).max_h(p.px(42.0)).overflow_hidden()
                .text_size(p.text(13.8)).line_height(p.px(19.0))
                .font_weight(if is_active_entry { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if is_active_entry { p.accent } else { p.ink })
                .child(tr.title.clone()),
        );
    track_cell.style().flex_grow = Some(2.2);

    let mut artist_cell = div()
        .flex_1().min_w(p.px(110.0)).px(p.px(10.0)).overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("hist-art-{entry_id}")))
                .max_h(p.px(40.0)).overflow_hidden()
                .text_size(p.text(13.0)).line_height(p.px(18.0)).text_color(p.accent).cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(tr.artist.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.history_view.filter = artist_filter.clone();
                    this.history_view.filter_active = false;
                    cx.notify();
                })),
        );
    artist_cell.style().flex_grow = Some(1.1);

    let mut album_cell = div()
        .flex_1().min_w(p.px(120.0)).px(p.px(10.0)).overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("hist-alb-{entry_id}")))
                .max_h(p.px(40.0)).overflow_hidden()
                .text_size(p.text(13.0)).line_height(p.px(18.0)).text_color(p.accent).cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(tr.album.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_albums();
                    this.selected_album = Some(album_key.clone());
                    cx.notify();
                })),
        );
    album_cell.style().flex_grow = Some(1.3);

    div()
        .id(SharedString::from(format!("hist-row-{entry_id}")))
        .relative().w_full().h(p.px(68.0))
        .bg(row_bg).border_b(p.bw()).border_color(p.row_border)
        .flex().items_center().cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .w(p.px(played_w)).pl(p.px(14.0)).pr(p.px(10.0)).flex_shrink_0().overflow_hidden()
                .flex().items_center().gap(p.px(6.0))
                .when(is_live_playing, |el| el.child(icon_svg("audio-lines", 13.0 * p.m.zoom, p.accent)))
                .child(div().min_w(p.px(0.0)).text_size(p.text(12.2)).text_color(if is_live_playing { p.accent } else { p.muted }).truncate().child(played_label)),
        )
        .child(track_cell)
        .child(
            div()
                .w(p.px(prog_w)).px(p.px(8.0)).flex_shrink_0().overflow_hidden()
                .text_size(p.text(12.2)).text_color(p.subtle).truncate()
                .child(progress_text),
        )
        .when(show_artist, |el| el.child(artist_cell))
        .when(show_album, |el| el.child(album_cell))
        .child(
            div()
                .relative().w(p.px(COL_OPT_W)).flex_shrink_0().flex().items_center().justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("hist-opt-{entry_id}")))
                        .size(p.px(30.0)).rounded(p.r(999.0))
                        .bg(if menu_open { p.active_glass } else { rgba(0x00000000) })
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg("ellipsis", 16.0 * p.m.zoom, if menu_open { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.history_view.header_menu_open = false;
                            this.history_view.row_menu_id = if menu_open { None } else { Some(entry_id) };
                            cx.notify();
                        })),
                )
                .when(menu_open, |el| el.child(render_row_menu(app, entry_id, tr, p, cx))),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_from_history(entry_id);
            cx.notify();
        }))
        .into_any_element()
}

fn render_row_menu(
    app: &OrbisApp,
    entry_id: u64,
    tr: &Track,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let liked = app.session.liked.contains(&tr.id);
    let (id_q, id_like, id_pl, alb_key) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.cluster_key());

    let item = |id: String, ico: &'static str, lbl: &'static str, danger: bool, on_press: Box<dyn Fn(&mut OrbisApp)>, cx: &mut Context<OrbisApp>| {
        let tone = if danger { rgb(0xf87171) } else { p.ink };
        let ico_tone = if danger { rgb(0xf87171) } else { p.accent };
        div()
            .id(SharedString::from(id))
            .w_full().px(p.px(10.0)).py(p.px(7.5)).rounded(p.r(7.0))
            .flex().items_center().gap(p.px(9.0)).cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, 14.0 * p.m.zoom, ico_tone))
            .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(tone).truncate().child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.history_view.close_menus();
                on_press(this);
                cx.notify();
            }))
    };

    let card = div()
        .id(SharedString::from(format!("hist-row-pop-{entry_id}")))
        .absolute().top(p.px(34.0)).right_0().w(p.px(216.0)).p(p.px(6.0))
        .rounded(p.r(12.0)).bg(p.modal).border(p.bw()).border_color(p.edge).shadow_lg()
        .flex().flex_col().gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(item(format!("hm-play-{entry_id}"), "play-fill", t(loc, "hero.play"), false, Box::new(move |a| a.play_from_history(entry_id)), cx))
        .child(item(format!("hm-q-{entry_id}"), "list-music", t(loc, "modal.add_to_queue"), false, Box::new(move |a| a.enqueue(&id_q)), cx))
        .child(item(format!("hm-like-{entry_id}"), if liked { "heart-fill" } else { "heart" }, t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), false, Box::new(move |a| a.toggle_like(&id_like)), cx))
        .child(item(format!("hm-pl-{entry_id}"), "plus", t(loc, "modal.add_to_playlist"), false, Box::new(move |a| a.modal = Some(ModalKind::AddToPlaylist(id_pl.clone()))), cx))
        .child(item(format!("hm-alb-{entry_id}"), "disc-3", t(loc, "modal.view_album"), false, Box::new(move |a| { a.open_albums(); a.selected_album = Some(alb_key.clone()); }), cx))
        .child(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge))
        .child(item(format!("hm-rm-{entry_id}"), "trash-2", t(loc, "history.remove_entry"), true, Box::new(move |a| a.remove_history_entry(entry_id)), cx));
    deferred(card).with_priority(3).into_any_element()
}
