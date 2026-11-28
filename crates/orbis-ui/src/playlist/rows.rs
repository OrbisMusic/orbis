use super::state::{PlaylistSort, drop_target};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::rating::{render_rating, track_key};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use gpui::{
    AnyElement, Context, CursorStyle, DragMoveEvent, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, Rgba, SharedString, StatefulInteractiveElement, Styled,
    Window, deferred, div, prelude::*, rgb, rgba,
};
use orbis_types::{Playlist, Track, format_clock};
use std::path::PathBuf;

const COL_IDX_W: f32 = 46.0;
const COL_HEART_W: f32 = 40.0;
const COL_LEN_W: f32 = 76.0;
const COL_OPT_W: f32 = 42.0;
const COL_RATING_W: f32 = 96.0;
const SHOW_RATING_W: f32 = 760.0;

/// Drag payload + floating preview for reordering a playlist row by its `#` handle.
#[derive(Clone)]
pub struct DraggedPlaylistRow {
    from: usize,
    title: SharedString,
    artist: SharedString,
    cover: Option<PathBuf>,
    seed: String,
    p: Palette,
}

impl Render for DraggedPlaylistRow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        div()
            .w(p.px(300.0)).pl(p.px(8.0)).pr(p.px(14.0)).py(p.px(7.0)).rounded(p.r(12.0))
            .bg(p.modal).border(p.bw()).border_color(Rgba { a: 0.55, ..p.accent }).shadow_lg()
            .flex().items_center().gap(p.px(10.0))
            .child(icon_svg("grip-vertical", 14.0 * p.m.zoom, p.accent))
            .child(div().size(p.px(36.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(self.cover.as_deref(), &self.seed, 16.0, p.r(6.0))))
            .child(
                div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(1.0))
                    .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(self.title.clone()))
                    .child(div().text_size(p.text(11.4)).text_color(p.muted).truncate().child(self.artist.clone())),
            )
    }
}

pub fn render_playlist_table_header(app: &OrbisApp, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    let show_album = app.layout.content_w >= 660.0;
    let show_artist = app.layout.content_w >= 500.0;

    let mut tr_hdr = div().flex_1().min_w(p.px(160.0)).px(p.px(10.0)).overflow_hidden().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.muted).truncate().child(t(loc, "tracks.col_track"));
    tr_hdr.style().flex_grow = Some(2.2);
    let mut art_hdr = div().flex_1().min_w(p.px(100.0)).px(p.px(10.0)).overflow_hidden().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.muted).truncate().child(t(loc, "history.col_artist"));
    art_hdr.style().flex_grow = Some(1.1);
    let mut alb_hdr = div().flex_1().min_w(p.px(110.0)).px(p.px(10.0)).overflow_hidden().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.muted).truncate().child(t(loc, "tracks.col_album"));
    alb_hdr.style().flex_grow = Some(1.25);

    div()
        .w_full().h(p.px(34.0)).border_b(p.bw()).border_color(p.edge)
        .flex().items_center()
        .child(div().w(p.px(COL_IDX_W)).flex_shrink_0().flex().justify_center().text_size(p.text(12.0)).text_color(p.muted).child("#"))
        .child(tr_hdr)
        .child(div().w(p.px(COL_HEART_W)).flex_shrink_0())
        .child(div().w(p.px(COL_LEN_W)).px(p.px(10.0)).flex_shrink_0().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.muted).child(t(loc, "tracks.col_length")))
        .when(show_artist, |el| el.child(art_hdr))
        .when(show_album, |el| el.child(alb_hdr))
        .when(app.layout.content_w >= SHOW_RATING_W, |el| el.child(div().w(p.px(COL_RATING_W)).px(p.px(10.0)).flex_shrink_0().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.muted).child(t(loc, "tracks.col_rating"))))
        .child(div().w(p.px(COL_OPT_W)).flex_shrink_0())
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub fn render_playlist_row(
    pl: &Playlist,
    song_idx: usize,
    display_num: usize,
    tr: &Track,
    is_current: bool,
    is_playing: bool,
    liked: bool,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let show_album = app.layout.content_w >= 660.0;
    let show_artist = app.layout.content_w >= 500.0;
    let menu_open = app.playlist_view.row_menu_idx == Some(song_idx);
    let (pl_key, tid_play, tid_detail, tid_like) = (pl.key.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
    let row_key = format!("pl-row-{song_idx}-{}", tr.id);
    let is_hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
    let (artist_q, album_key) = (tr.artist.clone(), tr.cluster_key());
    let row_bg = if is_current { Rgba { a: 0.12, ..p.accent } } else { rgba(0x00000000) };
    let hover_bg = Rgba { a: 0.07, ..p.accent };
    let can_reorder = app.playlist_view.sort == PlaylistSort::Custom && app.playlist_view.filter.trim().is_empty();
    let drag = app.playlist_view.drag.filter(|_| cx.has_active_drag());
    let is_drag_src = drag.is_some_and(|(from, _)| from == song_idx);
    // Only draw the insertion line where dropping would actually move the row.
    let line_gap = drag.and_then(|(from, gap)| drop_target(from, gap).map(|_| gap));
    let line_top = line_gap == Some(song_idx);
    let line_bottom = song_idx + 1 == pl.songs.len() && line_gap == Some(song_idx + 1);
    let show_grip = can_reorder && if drag.is_some() { is_drag_src } else { is_hovered };
    let pl_key_drop = pl.key.clone();
    let drag_val = DraggedPlaylistRow {
        from: song_idx,
        title: SharedString::from(tr.title.clone()),
        artist: SharedString::from(tr.artist.clone()),
        cover: tr.cover_path.clone(),
        seed: tr.id.clone(),
        p,
    };
    let insert_line = |top: bool| {
        div()
            .absolute().left(p.px(COL_IDX_W - 10.0)).right(p.px(4.0))
            .when(top, |el| el.top(p.px(-5.0))).when(!top, |el| el.bottom(p.px(-5.0)))
            .h(p.px(10.0)).flex().items_center()
            .child(div().size(p.px(10.0)).rounded(p.r(999.0)).border_2().border_color(p.accent).bg(p.canvas).flex_shrink_0())
            .child(div().flex_1().h(p.px(2.0)).rounded(p.r(999.0)).bg(p.accent))
    };

    let mut track_cell = div()
        .flex_1().min_w(p.px(160.0)).px(p.px(10.0)).overflow_hidden()
        .flex().items_center().gap(p.px(12.0))
        .child(div().size(p.px(44.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 20.0, p.r(6.0))))
        .child(div().flex_1().min_w(p.px(0.0)).max_h(p.px(42.0)).overflow_hidden().text_size(p.text(13.6)).line_height(p.px(19.0)).font_weight(if is_current { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(if is_current { p.accent } else { p.ink }).child(tr.title.clone()));
    track_cell.style().flex_grow = Some(2.2);

    let mut artist_cell = div()
        .flex_1().min_w(p.px(100.0)).px(p.px(10.0)).overflow_hidden()
        .child(
            div().id(SharedString::from(format!("pl-art-{song_idx}-{}", tr.id))).max_h(p.px(40.0)).overflow_hidden().text_size(p.text(12.8)).line_height(p.px(18.0)).text_color(p.accent).cursor_pointer().hover(|s| s.opacity(0.75))
                .child(tr.artist.clone())
                .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.playlist_view.filter = artist_q.clone(); this.playlist_view.filter_active = false; cx.notify(); })),
        );
    artist_cell.style().flex_grow = Some(1.1);

    let mut album_cell = div()
        .flex_1().min_w(p.px(110.0)).px(p.px(10.0)).overflow_hidden()
        .child(
            div().id(SharedString::from(format!("pl-alb-{song_idx}-{}", tr.id))).max_h(p.px(40.0)).overflow_hidden().text_size(p.text(12.8)).line_height(p.px(18.0)).text_color(p.accent).cursor_pointer().hover(|s| s.opacity(0.75))
                .child(tr.album.clone())
                .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.open_albums(); this.selected_album = Some(album_key.clone()); cx.notify(); })),
        );
    album_cell.style().flex_grow = Some(1.25);

    div()
        .id(SharedString::from(row_key.clone()))
        .relative().w_full().h(p.px(62.0))
        .bg(row_bg).border_b(p.bw()).border_color(p.row_border)
        .flex().items_center().cursor_pointer()
        .when(drag.is_none(), |el| el.hover(move |s| s.bg(hover_bg)))
        .when(is_drag_src, |el| el.opacity(0.35))
        .on_hover(bind_row_hover(row_key.clone(), cx))
        .when(can_reorder, |el| {
            el.on_drag_move(cx.listener(move |this, ev: &DragMoveEvent<DraggedPlaylistRow>, _, cx| {
                if !ev.bounds.contains(&ev.event.position) { return; }
                let from = ev.drag(cx).from;
                let gap = song_idx + usize::from(ev.event.position.y > ev.bounds.center().y);
                if this.playlist_view.drag != Some((from, gap)) {
                    this.playlist_view.drag = Some((from, gap));
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(move |this, dragged: &DraggedPlaylistRow, _, cx| {
                if let Some(to) = this.playlist_view.drag.take().and_then(|(_, gap)| drop_target(dragged.from, gap)) {
                    this.move_playlist_track(&pl_key_drop, dragged.from, to);
                }
                cx.notify();
            }))
        })
        .child(
            div().id(SharedString::from(format!("pl-grip-{song_idx}-{}", tr.id)))
                .relative().w(p.px(COL_IDX_W)).h_full().flex_shrink_0().flex().items_center().justify_center()
                .when(is_current, |c| c.child(div().absolute().left(p.px(3.0)).w(p.px(8.0)).h(p.px(3.0)).rounded(p.r(2.0)).bg(p.accent)))
                .child(if show_grip {
                    div().size(p.px(26.0)).rounded(p.r(7.0)).flex().items_center().justify_center()
                        .bg(if is_drag_src { p.active_glass } else { rgba(0x00000000) })
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("grip-vertical", 15.0 * p.m.zoom, if is_drag_src { p.accent } else { p.subtle }))
                        .into_any_element()
                } else if is_playing {
                    icon_svg("audio-lines", 13.5 * p.m.zoom, p.accent).into_any_element()
                } else {
                    div().text_size(p.text(12.2)).text_color(if is_current { p.accent } else { p.muted }).child(display_num.to_string()).into_any_element()
                })
                .when(can_reorder, |el| {
                    el.cursor(CursorStyle::OpenHand)
                        .on_drag(drag_val, |d, _, _, cx| cx.new(|_| d.clone()))
                }),
        )
        .child(track_cell)
        .child(
            div().w(p.px(COL_HEART_W)).flex_shrink_0().flex().items_center().justify_center()
                .child(
                    div().id(SharedString::from(format!("pl-lk-{song_idx}-{}", tr.id))).size(p.px(30.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.0 * p.m.zoom, if liked { p.accent } else { Rgba { a: 0.48, ..p.accent } }))
                        .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.toggle_like(&tid_like); cx.notify(); })),
                ),
        )
        .child(div().w(p.px(COL_LEN_W)).px(p.px(10.0)).flex_shrink_0().text_size(p.text(12.2)).text_color(p.subtle).child(format_clock(tr.duration)))
        .when(show_artist, |el| el.child(artist_cell))
        .when(show_album, |el| el.child(album_cell))
        .when(app.layout.content_w >= SHOW_RATING_W, |el| el.child(div().w(p.px(COL_RATING_W)).px(p.px(8.0)).flex_shrink_0().child(render_rating(app, track_key(&tr.id), 11.0, p, cx))))
        .child(
            div().relative().w(p.px(COL_OPT_W)).flex_shrink_0().flex().items_center().justify_center()
                .child(
                    div().id(SharedString::from(format!("pl-opt-{song_idx}-{}", tr.id))).size(p.px(30.0)).rounded(p.r(999.0))
                        .bg(if menu_open { p.active_glass } else { rgba(0x00000000) })
                        .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg("ellipsis", 16.0 * p.m.zoom, if menu_open { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.playlist_view.header_menu_open = false;
                            this.playlist_view.row_menu_idx = if menu_open { None } else { Some(song_idx) };
                            cx.notify();
                        })),
                )
                .when(menu_open, |el| el.child(render_row_popover(app, pl, song_idx, tr, p, cx))),
        )
        .when(line_top, |el| el.child(insert_line(true)))
        .when(line_bottom, |el| el.child(insert_line(false)))
        .when(is_hovered && !menu_open && drag.is_none(), |el| {
            el.child(render_row_hover_actions(
                &row_key, &tr.id, is_playing, COL_OPT_W + 6.0,
                move |a| a.play_playlist(&pl_key, Some(&tid_play), false),
                app, p, cx,
            ))
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_track_detail(&tid_detail, cx);
            cx.notify();
        }))
        .into_any_element()
}

fn render_row_popover(app: &OrbisApp, pl: &Playlist, idx: usize, tr: &Track, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let can_reorder = app.playlist_view.sort == PlaylistSort::Custom && app.playlist_view.filter.trim().is_empty();
    let liked = app.session.liked.contains(&tr.id);
    let (k1, k_up, k_dn, k_rm) = (pl.key.clone(), pl.key.clone(), pl.key.clone(), pl.key.clone());
    let (t_play, t_next, t_q, t_lk, t_pl, alb_k) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.cluster_key());

    let item = |id: String, ico: &'static str, lbl: &'static str, danger: bool, action: Box<dyn Fn(&mut OrbisApp)>, cx: &mut Context<OrbisApp>| {
        let tone = if danger { rgb(0xf87171) } else { p.ink };
        div()
            .id(SharedString::from(id)).w_full().px(p.px(10.0)).py(p.px(7.5)).rounded(p.r(7.0))
            .flex().items_center().gap(p.px(9.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, 14.0 * p.m.zoom, if danger { rgb(0xf87171) } else { p.accent }))
            .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(tone).truncate().child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.playlist_view.close_menus(); action(this); cx.notify(); }))
            .into_any_element()
    };

    let mut items = vec![
        item(format!("prm-p-{idx}"), "play-fill", t(loc, "hero.play"), false, Box::new(move |a| a.play_playlist(&k1, Some(&t_play), false)), cx),
        item(format!("prm-n-{idx}"), "list-music", t(loc, "queue.play_next"), false, Box::new(move |a| a.play_track_next(&t_next)), cx),
        item(format!("prm-q-{idx}"), "plus", t(loc, "modal.add_to_queue"), false, Box::new(move |a| a.enqueue(&t_q)), cx),
    ];
    if can_reorder && idx > 0 {
        items.push(item(format!("prm-u-{idx}"), "arrow-up", t(loc, "queue.move_up"), false, Box::new(move |a| a.move_playlist_track(&k_up, idx, idx - 1)), cx));
    }
    if can_reorder && idx + 1 < pl.songs.len() {
        items.push(item(format!("prm-d-{idx}"), "arrow-down", t(loc, "queue.move_down"), false, Box::new(move |a| a.move_playlist_track(&k_dn, idx, idx + 1)), cx));
    }
    items.push(item(format!("prm-l-{idx}"), if liked { "heart-fill" } else { "heart" }, t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), false, Box::new(move |a| a.toggle_like(&t_lk)), cx));
    items.push(item(format!("prm-pl-{idx}"), "plus", t(loc, "modal.add_to_playlist"), false, Box::new(move |a| a.modal = Some(ModalKind::AddToPlaylist(t_pl.clone()))), cx));
    items.push(item(format!("prm-al-{idx}"), "disc-3", t(loc, "modal.view_album"), false, Box::new(move |a| { a.open_albums(); a.selected_album = Some(alb_k.clone()); }), cx));
    items.push(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge).into_any_element());
    items.push(item(format!("prm-rm-{idx}"), "trash-2", t(loc, "playlist.remove_track"), true, Box::new(move |a| a.remove_track_from_playlist(&k_rm, idx)), cx));

    let card = div()
        .id(SharedString::from(format!("pl-row-pop-{idx}")))
        .absolute().top(p.px(34.0)).right_0().w(p.px(218.0)).p(p.px(6.0))
        .rounded(p.r(12.0)).bg(p.modal).border(p.bw()).border_color(p.edge).shadow_lg()
        .flex().flex_col().gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(items);
    deferred(card).with_priority(3).into_any_element()
}
