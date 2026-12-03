use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::hover_actions::row_hover_bar;
use crate::tracks::state::TableScope;
use crate::tracks::table_header::COL_OPT_W;
use gpui::{Context, InteractiveElement, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, canvas, div, prelude::*, rgba};
use orbis_types::{ListenLaterKind, Track};
use std::cell::Cell;
use std::rc::Rc;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_options_cell(
    scope: TableScope,
    tr: &Track,
    uid: &str,
    slot: Option<usize>,
    menu_open: bool,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Div {
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let (tid_ai, tid_spectro, tid_later, tid_opt) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
    let has_ai = app.engine_ui.meta.track_meta.contains_key(&tr.id);
    let open_row_menu = move |this: &mut OrbisApp, s: usize| {
        this.table_view_mut(scope).close_popovers();
        this.playlist_view.header_menu_open = false;
        this.playlist_view.row_menu_idx = Some(s);
    };

    div()
        .w(p.px(COL_OPT_W))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .gap(p.px(4.0))
        // Hidden once the track has AI metadata; regenerate lives in the metadata modal.
        .when(!has_ai && app.is_ai_configured(), |el| {
            el.child(opt_icon_btn(format!("tr-ai-{uid}"), "sparkles", false, p).icon_tip(t(app.session.locale, "meta.ai_track_option"), p).on_click(
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.generate_track_metadata_ai(tid_ai.clone(), true, cx);
                    this.invalidate_each(crate::region_views::Dirty::meta(), cx);
                }),
            ))
        })
        .child(
            opt_icon_btn(format!("tr-spectro-{uid}"), "activity", app.spectro_drawer.open && app.spectro_drawer.track_id.as_deref() == Some(tr.id.as_str()), p)
                .icon_tip(t(app.session.locale, "track.spectrogram"), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_spectrogram(&tid_spectro);
                    this.invalidate_each(
                        [crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::VizOverlay), crate::region_views::Dirty::player_right()],
                        cx,
                    );
                })),
        )
        .child(opt_icon_btn(format!("tr-later-{uid}"), "clock-check", in_later, p).icon_tip(t(app.session.locale, "nav.listen_later"), p).on_click(
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_listen_later_track(&tid_later);
                this.invalidate(crate::region_views::Dirty::Library, cx);
            }),
        ))
        .child(
            crate::popover_menu::ellipsis_btn(format!("tr-opt-{uid}"), 30.0, false, menu_open, p)
                .icon_tip(t(app.session.locale, "tip.more"), p)
                .when_some(slot.filter(|_| !menu_open), |el, s| {
                    el.on_hover(cx.listener(move |this, h: &bool, _, cx| {
                        if *h {
                            open_row_menu(this, s);
                            this.invalidate(crate::region_views::Dirty::Pages, cx);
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
                    this.invalidate(crate::region_views::Dirty::Pages, cx);
                })),
        )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_hover_bar_overlay(
    scope: TableScope,
    row_key: &str,
    track_id: &str,
    is_playing: bool,
    bar_left: Pixels,
    bar_w: Rc<Cell<f32>>,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Stateful<gpui::Div> {
    let tid_play = track_id.to_string();
    row_hover_bar(
        row_key,
        track_id,
        is_playing,
        move |a| {
            let tv = a.table_view_mut(scope);
            tv.close_popovers();
            tv.active_search = None;
            match scope {
                TableScope::Library => a.play_from_tracks_view(&tid_play),
                TableScope::Favorites => a.play_from_favorites(&tid_play),
                TableScope::Artist => a.play_from_artist_table(&tid_play),
                TableScope::Album => a.play_from_album_table(&tid_play),
                TableScope::Genre => a.play_from_genre_table(&tid_play),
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
                    // Only this row's view: a window refresh would re-render every cached view.
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full(),
    )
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
