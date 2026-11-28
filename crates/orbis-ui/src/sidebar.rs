use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, Context, CursorStyle, Rgba, Transformation, point, radians, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgb,
    rgba,
};

pub fn render_sidebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let blur = app.session.slots.sidebar_blur;
    let card_bg = if blur { p.card_glass } else { p.card };
    let nav_btn = |id: &'static str,
                   icon: &'static str,
                   label: &'static str,
                   active: bool,
                   target_nav: ActiveNav,
                   target_modal: Option<ModalKind>,
                   cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .gap(px(12.0))
            .w_full()
            .min_h(px(39.0))
            .px(px(13.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .text_color(if active { p.accent } else { p.nav_ink })
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .when(active, |el| {
                el.child(div().absolute().left(px(1.0)).w(px(2.5)).h(px(18.0)).rounded(px(4.0)).bg(p.accent))
            })
            .child(icon_svg(icon, 18.0, if active { p.accent } else { p.nav_ink }))
            .child(div().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).child(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.nav = target_nav.clone();
                this.modal = target_modal.clone();
                this.album_filter_active = false;
                this.artists_view.filter_active = false;
                this.favorites_view.filter_active = false;
                this.history_view.close_menus();
                this.history_view.filter_active = false;
                this.listen_later_view.reset_transient();
                this.composers_view.reset_transient();
                this.compositions_view.reset_transient();
                this.radio_view.reset_transient();
                this.user_tags_view.reset_transient();
                this.playlist_view.reset_transient();
                this.compact_sidebar_open = false;
                this.queue_ui.close_menus();
                this.tracks_view.close_popovers();
                this.tracks_view.active_search = None;
                this.hovered_track_row = None;
                this.search_view.reset_transient();
                this.search_view.input_focused = target_nav == ActiveNav::Search;
                if target_nav == ActiveNav::Tracks {
                    this.tracks_view.selected_track = None;
                    this.tracks_view.detail_return_nav = None;
                }
                if target_nav == ActiveNav::Genres { this.selected_genre = None; }
                if target_nav == ActiveNav::Albums { this.selected_album = None; }
                if target_nav == ActiveNav::Composers { this.composers_view.selected = None; }
                if target_nav == ActiveNav::Tags { this.user_tags_view.selected_tag_id = None; this.refresh_user_tags(); }
                if target_nav == ActiveNav::Artists { this.artists_view.selected_artist = None; }
                cx.notify();
            }))
    };

    let section_label = |text: &'static str| {
        div().mx(px(13.0)).mb(px(8.0)).text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(text)
    };

    let mut playlists_ui = Vec::with_capacity(app.session.playlists.len());
    for (idx, pl) in app.session.playlists.iter().enumerate() {
        let key = pl.key.clone();
        let name = pl.name.clone();
        let active = app.nav == ActiveNav::Playlist(key.clone()) && app.modal.is_none();
        playlists_ui.push(
            div()
                .id(SharedString::from(format!("pl-nav-{key}")))
                .relative()
                .flex()
                .items_center()
                .gap(px(10.0))
                .w_full()
                .min_h(px(35.0))
                .px(px(13.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .bg(if active { p.active_glass } else { rgba(0x00000000) })
                .text_color(if active { p.accent } else { p.nav_ink })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .when(active, |el| {
                    el.child(div().absolute().left(px(1.0)).w(px(2.5)).h(px(16.0)).rounded(px(4.0)).bg(p.accent))
                })
                .child(
                    div()
                        .size(px(16.5))
                        .rounded(px(4.0))
                        .bg(if idx % 2 == 1 { rgb(0x416961) } else { rgb(0x504271) })
                        .border_1()
                        .border_color(rgb(0x6d5f8d)),
                )
                .child(div().text_size(px(13.2)).truncate().child(name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_playlist(key.clone());
                    cx.notify();
                }))
                .into_any_element(),
        );
    }

    div()
        .relative()
        .w(px(app.layout.sidebar_w))
        .h_full()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .bg(if blur { p.rail_glass } else { p.rail })
        .border_r_1()
        .border_color(if blur { p.hairline } else { p.edge })
        .child(
            div()
                .id("brand-home")
                .mt(px(42.0)).pt(px(10.0)).pb(px(12.0)).px(px(24.0))
                .flex().items_center().gap(px(10.0)).cursor_pointer()
                .child(render_logo(app, p))
                .child(div().text_size(px(19.5)).font_weight(FontWeight::BOLD).text_color(p.ink).child("O R B I S"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go_home();
                    cx.notify();
                })),
        )
        .child({
            let search_active = app.nav == ActiveNav::Search && app.modal.is_none();
            div()
                .id("sidebar-search")
                .mx(px(14.0)).mb(px(8.0)).h(px(32.0)).px(px(10.0)).rounded(px(9.0))
                .bg(if search_active { p.active_glass } else { card_bg })
                .border_1().border_color(if search_active { p.accent } else { p.edge })
                .flex().items_center().gap(px(8.0)).cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("search", 13.5, if search_active { p.accent } else { p.muted }))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(12.2)).text_color(if search_active { p.ink } else { p.muted }).truncate().child(t(loc, "topbar.search_placeholder")))
                .child(div().px(px(5.0)).py(px(1.0)).rounded(px(4.0)).border_1().border_color(p.edge).flex_shrink_0().text_size(px(10.0)).text_color(p.subtle).child("⌘ F"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_search(None, cx);
                    cx.notify();
                }))
        })
        .child(
            div()
                .id("sidebar-nav")
                .flex_1()
                .overflow_y_scroll()
                .px(px(14.0))
                .py(px(8.0))
                .flex()
                .flex_col()
                .gap(px(22.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(section_label(t(loc, "nav.discover")))
                        .child(nav_btn("nav-home", "house", t(loc, "nav.home"), app.nav == ActiveNav::Home && app.modal.is_none(), ActiveNav::Home, None, cx))
                        .child(nav_btn("nav-search", "search", t(loc, "nav.search"), app.nav == ActiveNav::Search && app.modal.is_none(), ActiveNav::Search, None, cx))
                        .child(nav_btn("nav-genres", "tag", t(loc, "nav.genres"), app.nav == ActiveNav::Genres && app.modal.is_none(), ActiveNav::Genres, None, cx))
                        .child(nav_btn("nav-listen-later", "clock-check", t(loc, "nav.listen_later"), app.nav == ActiveNav::ListenLater && app.modal.is_none(), ActiveNav::ListenLater, None, cx))
                        .child(nav_btn("nav-tags", "tag-fill", t(loc, "nav.tags"), app.nav == ActiveNav::Tags && app.modal.is_none(), ActiveNav::Tags, None, cx))
                        .child(nav_btn("nav-queue", "list-music", t(loc, "nav.queue"), app.nav == ActiveNav::Queue && app.modal.is_none(), ActiveNav::Queue, None, cx))
                        .child(nav_btn("nav-history", "history", t(loc, "nav.history"), app.nav == ActiveNav::History && app.modal.is_none(), ActiveNav::History, None, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(section_label(t(loc, "nav.library")))
                        .child(nav_btn("nav-albums", "disc-3", t(loc, "nav.albums"), app.nav == ActiveNav::Albums && app.modal.is_none(), ActiveNav::Albums, None, cx))
                        .child(nav_btn("nav-artists", "users", t(loc, "nav.artists"), app.nav == ActiveNav::Artists && app.modal.is_none(), ActiveNav::Artists, None, cx))
                        .child(nav_btn("nav-tracks", "music-2", t(loc, "nav.tracks"), app.nav == ActiveNav::Tracks && app.modal.is_none(), ActiveNav::Tracks, None, cx))
                        .child(nav_btn("nav-favs", "heart", t(loc, "nav.favorites"), app.nav == ActiveNav::Favorites && app.modal.is_none(), ActiveNav::Favorites, None, cx))
                        .child(nav_btn("nav-composers", "composer", t(loc, "nav.composers"), app.nav == ActiveNav::Composers && app.modal.is_none(), ActiveNav::Composers, None, cx))
                        .child(nav_btn("nav-compositions", "composition", t(loc, "nav.compositions"), app.nav == ActiveNav::Compositions && app.modal.is_none(), ActiveNav::Compositions, None, cx))
                        .child(nav_btn("nav-live-radio", "radio", t(loc, "nav.live_radio"), app.nav == ActiveNav::LiveRadio && app.modal.is_none(), ActiveNav::LiveRadio, None, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pr(px(8.0))
                                .child(section_label(t(loc, "nav.playlists")))
                                .child(
                                    div()
                                        .id("btn-new-playlist")
                                        .size(px(24.0))
                                        .rounded(px(6.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.active_glass))
                                        .child(icon_svg("plus", 14.0, p.muted))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.input_text.clear();
                                            this.modal = Some(ModalKind::NewPlaylist(None));
                                            cx.notify();
                                        })),
                                ),
                        )
                        .children(playlists_ui),
                ),
        )
        .child(div().h(px(70.0)).flex_shrink_0())
        .child(
            div()
                .id("sidebar-resize-handle")
                .absolute().top(px(42.0)).bottom_0().right_0().w(px(5.0))
                .cursor(CursorStyle::ResizeLeftRight)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.resizing_sidebar = true; cx.stop_propagation(); cx.notify(); })),
        )
        .into_any_element()
}

/// Brand mark; while playing (and `logo_pulse` on) it orbits, glows with the RMS level and emits a ripple ring.
fn render_logo(app: &OrbisApp, p: Palette) -> AnyElement {
    const SIZE: f32 = 34.0;
    if !(app.session.slots.logo_pulse && app.is_playing()) {
        return icon_svg("orbit", SIZE, p.accent).into_any_element();
    }
    let secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let m = app.audio.meter_snapshot();
    let level = ((m.rms_db[0].max(m.rms_db[1]) + 48.0) / 48.0).clamp(0.0, 1.0);
    let ripple = (secs / 2.4).fract();
    let ring = SIZE * (0.8 + ripple * 0.7);
    let centered = || div().absolute().inset_0().flex().items_center().justify_center();
    div()
        .relative().size(px(SIZE)).flex_shrink_0()
        .child(centered().child(
            div().size(px(SIZE * 0.6)).rounded_full().shadow(vec![BoxShadow {
                color: Rgba { a: 0.25 + 0.5 * level, ..p.accent }.into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(10.0 + 22.0 * level),
                spread_radius: px(2.0 + 6.0 * level),
            }]),
        ))
        .child(centered().child(
            div().size(px(ring)).flex_shrink_0().rounded_full().border_1().border_color(Rgba { a: 0.55 * (1.0 - ripple), ..p.accent }),
        ))
        .child(centered().child(
            icon_svg("orbit", SIZE * (1.0 + 0.06 * level), p.accent)
                .with_transformation(Transformation::rotate(radians(secs * std::f32::consts::TAU / 9.0))),
        ))
        .into_any_element()
}
