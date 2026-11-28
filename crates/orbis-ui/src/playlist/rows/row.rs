use super::cells::{render_album_cell, render_artist_cell, render_track_cell};
use super::popover::render_row_popover;
use super::{COL_HEART_W, COL_IDX_W, COL_LEN_W, COL_OPT_W};
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::{Playlist, Track, format_clock};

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
    let z = p.m.zoom;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let show_album = app.layout.content_w >= 660.0;
    let show_artist = app.layout.content_w >= 500.0;
    let menu_open = app.playlist_view.row_menu_idx == Some(song_idx);
    let (pl_key, tid_play, tid_like) = (pl.key.clone(), tr.id.clone(), tr.id.clone());
    let row_bg = if is_current {
        Rgba {
            a: 0.12,
            ..p.accent
        }
    } else {
        rgba(0x00000000)
    };
    let hover_bg = Rgba {
        a: 0.07,
        ..p.accent
    };
    let track_cell = render_track_cell(tr, is_current, p);
    let artist_cell = render_artist_cell(tr, song_idx, p, cx);
    let album_cell = render_album_cell(tr, song_idx, p, cx);

    div()
        .id(SharedString::from(format!("pl-row-{song_idx}-{}", tr.id)))
        .relative()
        .w_full()
        .h(p.px(62.0))
        .bg(row_bg)
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .relative()
                .w(p.px(COL_IDX_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .when(is_current, |c| {
                    c.child(
                        div()
                            .absolute()
                            .left(p.px(3.0))
                            .w(p.px(8.0))
                            .h(p.px(3.0))
                            .rounded(p.r(2.0))
                            .bg(p.accent),
                    )
                })
                .child(if is_playing {
                    icon_svg("audio-lines", 13.5 * z, p.accent).into_any_element()
                } else {
                    div()
                        .text_size(p.text(12.2))
                        .text_color(if is_current { p.accent } else { p.muted })
                        .child(display_num.to_string())
                        .into_any_element()
                }),
        )
        .child(track_cell)
        .child(
            div()
                .w(p.px(COL_HEART_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("pl-lk-{song_idx}-{}", tr.id)))
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(
                            if liked { "heart-fill" } else { "heart" },
                            15.0 * z,
                            if liked {
                                p.accent
                            } else {
                                Rgba {
                                    a: 0.48,
                                    ..p.accent
                                }
                            },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_like(&tid_like);
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .w(p.px(COL_LEN_W))
                .px(p.px(10.0))
                .flex_shrink_0()
                .font_family(mono)
                .text_size(p.text(12.2))
                .text_color(p.subtle)
                .child(format_clock(tr.duration)),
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
                        .id(SharedString::from(format!("pl-opt-{song_idx}-{}", tr.id)))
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
                            16.0 * z,
                            if menu_open { p.accent } else { p.subtle },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.playlist_view.header_menu_open = false;
                            this.playlist_view.row_menu_idx =
                                if menu_open { None } else { Some(song_idx) };
                            cx.notify();
                        })),
                )
                .when(menu_open, |el| {
                    el.child(render_row_popover(app, pl, song_idx, tr, p, cx))
                }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_playlist(&pl_key, Some(&tid_play), false);
            cx.notify();
        }))
        .into_any_element()
}
