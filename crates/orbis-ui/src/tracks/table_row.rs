use super::hover_actions::{bind_row_hover, row_hover_bar};
use super::state::{TableScope, format_spec_label};
use super::table_header::{
    COL_ALBUM_GROW, COL_ARTIST_GROW, COL_FMT_W, COL_GENRE_W, COL_HEART_W, COL_IDX_W, COL_LEN_W, COL_OPT_W, COL_PLAYS_W, COL_RATING_W, COL_TRACK_GROW,
};
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::t;
use crate::playlist::rows::{DraggedPlaylistRow, bind_playlist_drop, playlist_insert_line, render_row_popover};
use crate::playlist::state::drop_target;
use crate::rating::{render_rating, track_key};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, AppContext, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement,
    Styled, canvas, div, prelude::*, rgba,
};
use orbis_types::{ListenLaterKind, Track, format_clock};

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
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let cols = app.layout.tracks_visible_cols(app.table_view(scope).columns);
    let (track_min, artist_min, album_min) = app.layout.tracks_flex_mins();
    let (tid_play, tid_detail, tid_like, tid_later, tid_opt) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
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
    let open_row_menu = move |this: &mut OrbisApp, s: usize| {
        this.table_view_mut(scope).close_popovers();
        this.playlist_view.header_menu_open = false;
        this.playlist_view.row_menu_idx = Some(s);
    };
    let show_actions = app.table_view(scope).actions_row.as_deref() == Some(row_key.as_str());
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let (tid_ai, tid_spectro) = (tr.id.clone(), tr.id.clone());
    let has_ai = app.engine_ui.meta.track_meta.contains_key(&tr.id);
    let (artist_filter, album_key) = (tr.artist.clone(), tr.cluster_key());
    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let row_bg = if is_current { Rgba { a: 0.13, ..p.accent } } else { rgba(0x00000000) };
    let hover_bg = Rgba { a: 0.08, ..p.accent };

    let track_cell = div()
        .flex_1()
        .min_w(p.px(track_min))
        .px(p.px(10.0))
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .overflow_hidden()
        .child(div().size(p.px(44.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_track_cover(tr, p.r(6.0))))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .max_h(p.px(42.0))
                .overflow_hidden()
                .text_size(p.text(13.6))
                .line_height(p.px(19.0))
                .font_weight(if is_current { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if is_current { p.accent } else { p.ink })
                .child(tr.title.clone()),
        );

    let heart_cell = div().w(p.px(COL_HEART_W)).flex_shrink_0().flex().items_center().justify_center().child(
        div()
            .id(SharedString::from(format!("tr-like-{uid}")))
            .icon_tip(t(app.session.locale, "menu.bar.toggle_fav"), p)
            .size(p.px(30.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.5 * p.m.zoom, if liked { p.accent } else { Rgba { a: 0.48, ..p.accent } }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_like(&tid_like);
                cx.notify();
            })),
    );

    // Title + heart: one column (matches the header). Resting on it for 1s reveals the action bar beside it.
    let col_w = app.table_view(scope).title_col_w.clone();
    let hover_key = row_key.clone();
    let mut title_group = div()
        .id(SharedString::from(format!("tr-title-{uid}")))
        .relative()
        .flex_1()
        .flex_basis(p.px(COL_HEART_W))
        .min_w(p.px(track_min + COL_HEART_W))
        .h_full()
        .flex()
        .items_center()
        .child(canvas(move |b, _, _| col_w.set(f32::from(b.size.width)), |_, _, _, _| {}).absolute().size_full())
        .child(track_cell)
        // Every Favorites row is liked, so the heart says nothing there (unlike stays in the row menu).
        .when(scope != TableScope::Favorites, |d| d.child(heart_cell))
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if !*hovered {
                let tv = this.table_view_mut(scope);
                if tv.title_hover.as_deref() == Some(hover_key.as_str()) {
                    tv.title_hover = None;
                }
                return;
            }
            this.table_view_mut(scope).title_hover = Some(hover_key.clone());
            let key = hover_key.clone();
            cx.spawn(async move |this, cx| {
                gpui::Timer::after(std::time::Duration::from_secs(1)).await;
                let _ = this.update(cx, |app, cx| {
                    let tv = app.table_view_mut(scope);
                    if tv.title_hover.as_deref() == Some(key.as_str()) {
                        tv.actions_row = Some(key);
                        cx.notify();
                    }
                });
            })
            .detach();
        }));
    title_group.style().flex_grow = Some(COL_TRACK_GROW);
    let tv = app.table_view(scope);
    let after_title = if cols.index { p.px(COL_IDX_W) } else { gpui::px(0.0) } + gpui::px(tv.title_col_w.get()) + p.px(6.0);
    // Narrow rows: slide left so the bar ends before the options column (but never past the row start).
    let max_left = gpui::px(tv.row_w.get() - tv.bar_w.get()) - p.px(COL_OPT_W + 6.0);
    let bar_left = after_title.min(max_left).max(gpui::px(0.0));
    let (row_w, bar_w) = (tv.row_w.clone(), tv.bar_w.clone());

    let mut artist_cell = div().flex_1().min_w(p.px(artist_min)).px(p.px(10.0)).overflow_hidden().child(
        div()
            .id(SharedString::from(format!("tr-art-{uid}")))
            .max_h(p.px(40.0))
            .overflow_hidden()
            .text_size(p.text(13.0))
            .line_height(p.px(18.0))
            .text_color(p.accent)
            .cursor_pointer()
            .hover(|s| s.opacity(0.75))
            .child(tr.artist.clone())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let tv = this.table_view_mut(scope);
                tv.artist_query = artist_filter.clone();
                tv.active_search = None;
                cx.notify();
            })),
    );
    artist_cell.style().flex_grow = Some(COL_ARTIST_GROW);

    let mut album_cell = div().flex_1().min_w(p.px(album_min)).px(p.px(10.0)).overflow_hidden().child(
        div()
            .id(SharedString::from(format!("tr-alb-{uid}")))
            .max_h(p.px(40.0))
            .overflow_hidden()
            .text_size(p.text(13.0))
            .line_height(p.px(18.0))
            .text_color(p.accent)
            .cursor_pointer()
            .hover(|s| s.opacity(0.75))
            .child(tr.album.clone())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.open_albums();
                this.selected_album = Some(album_key.clone());
                cx.notify();
            })),
    );
    album_cell.style().flex_grow = Some(COL_ALBUM_GROW);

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
            el.child(
                div()
                    .w(p.px(COL_FMT_W))
                    .px(p.px(10.0))
                    .flex_shrink_0()
                    .flex()
                    .items_baseline()
                    .gap(p.px(5.0))
                    .overflow_hidden()
                    .child(div().flex_shrink_0().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(fmt_tag))
                    .child(div().min_w(p.px(0.0)).text_size(p.text(11.2)).text_color(p.muted).truncate().child(fmt_detail)),
            )
        })
        .when(cols.genre, |el| {
            el.child(
                div()
                    .w(p.px(COL_GENRE_W))
                    .px(p.px(10.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .text_size(p.text(12.2))
                    .text_color(p.subtle)
                    .truncate()
                    .child(resolve_track_genre(tr)),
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
        .child(
            div()
                .w(p.px(COL_OPT_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(p.px(4.0))
                // Hidden once the track has AI metadata; regenerate lives in the metadata modal.
                .when(!has_ai, |el| {
                    el.child(opt_icon_btn(format!("tr-ai-{uid}"), "sparkles", false, p).icon_tip(t(app.session.locale, "meta.ai_track_option"), p).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.generate_track_metadata_ai(tid_ai.clone(), true, cx);
                            cx.notify();
                        }),
                    ))
                })
                .child(
                    opt_icon_btn(
                        format!("tr-spectro-{uid}"),
                        "activity",
                        app.spectro_drawer.open && app.spectro_drawer.track_id.as_deref() == Some(tr.id.as_str()),
                        p,
                    )
                    .icon_tip(t(app.session.locale, "track.spectrogram"), p)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_spectrogram(&tid_spectro);
                        cx.notify();
                    })),
                )
                .child(opt_icon_btn(format!("tr-later-{uid}"), "clock-check", in_later, p).icon_tip(t(app.session.locale, "nav.listen_later"), p).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_listen_later_track(&tid_later);
                        cx.notify();
                    }),
                ))
                .child(
                    crate::popover_menu::ellipsis_btn(format!("tr-opt-{uid}"), 30.0, false, menu_open, p)
                        .icon_tip(t(app.session.locale, "tip.more"), p)
                        .when_some(slot.filter(|_| !menu_open), |el, s| {
                            el.on_hover(cx.listener(move |this, h: &bool, _, cx| {
                                if *h {
                                    open_row_menu(this, s);
                                    cx.notify();
                                }
                            }))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            match slot {
                                // Playlist rows keep their own menu (move up/down, remove from playlist).
                                Some(s) => open_row_menu(this, s),
                                None => {
                                    this.table_view_mut(scope).close_popovers();
                                    this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                                }
                            }
                            cx.notify();
                        })),
                )
                .when_some(pl.filter(|_| menu_open), |el, (s, pl)| el.relative().child(render_row_popover(app, pl, s, tr, p, cx))),
        )
        .when(line_top, |el| el.child(playlist_insert_line(true, p)))
        .when(line_bottom, |el| el.child(playlist_insert_line(false, p)))
        .when(show_actions && !menu_open && drag.is_none(), |el| {
            el.child(
                row_hover_bar(
                    &row_key,
                    &tr.id,
                    is_playing,
                    move |a| {
                        let tv = a.table_view_mut(scope);
                        tv.close_popovers();
                        tv.active_search = None;
                        match scope {
                            TableScope::Library => a.play_from_tracks_view(&tid_play),
                            TableScope::Favorites => a.play_from_favorites(&tid_play),
                            TableScope::Artist | TableScope::Album | TableScope::Genre => a.play_from_page_table(scope, &tid_play),
                            TableScope::Playlist => {
                                if let crate::state::ActiveNav::Playlist(k) = a.nav.clone() {
                                    a.play_playlist(&k, Some(&tid_play), false);
                                }
                            }
                            TableScope::Mix => a.play_mix_page(Some(&tid_play), false),
                        }
                    },
                    app,
                    p,
                    cx,
                )
                .left(bar_left)
                // First appearance is measured during paint; redraw once so the clamp above uses the real width.
                .child(
                    canvas(
                        move |b, window, _| {
                            let w = f32::from(b.size.width);
                            if bar_w.replace(w) != w {
                                window.refresh();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                ),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_track_detail(&tid_detail, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_empty_state(has_tracks: bool, p: Palette, app: &OrbisApp, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let msg = t(loc, if has_tracks { "tracks.empty_filtered" } else { "tracks.empty_library" });
    let btn_lbl = t(loc, if has_tracks { "tracks.clear_filters" } else { "nav.import_music" });

    div()
        .w_full()
        .py(p.px(56.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(icon_svg("music-2", 28.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(14.0)).text_color(p.subtle).child(msg))
        .child(
            div()
                .id("tracks-empty-cta")
                .h(p.px(34.0))
                .px(p.px(16.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(p.text(12.6))
                .font_weight(FontWeight::SEMIBOLD)
                .child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_tracks {
                        this.tracks_view.clear_filters();
                    } else {
                        this.import_library_folders(cx);
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}

/// "No tracks match" under a page table (Genre, Mix) whose column filters hide every row, with a clear button.
pub fn render_filtered_empty(scope: TableScope, app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full()
        .py(p.px(36.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(13.6)).text_color(p.muted).child(t(loc, "tracks.empty_filtered")))
        .child(
            div()
                .id(SharedString::from(format!("{scope:?}-empty-clear")))
                .h(p.px(30.0))
                .px(p.px(12.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(p.text(12.2))
                .text_color(p.ink)
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(t(loc, "albums.clear_filters"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.table_view_mut(scope).reset_page_transient();
                    cx.notify();
                })),
        )
        .into_any_element()
}

/// Round 30px icon button for the row's trailing options column.
fn opt_icon_btn(id: String, icon: &'static str, active: bool, p: Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id))
        .size(p.px(30.0))
        .rounded(p.r(999.0))
        .bg(if active { p.active_glass } else { rgba(0x00000000) })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(p.active_glass))
        .child(icon_svg(icon, 15.0 * p.m.zoom, if active { p.accent } else { p.subtle }))
}
