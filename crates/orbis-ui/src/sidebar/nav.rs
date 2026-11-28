use super::playlists::render_playlist_rows;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::*, rgba,
};

pub(super) fn render_nav(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> gpui::Stateful<gpui::Div> {
    let loc = app.session.locale;
    let z = p.m.zoom;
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
            .gap(p.px(12.0))
            .w_full()
            .min_h(p.px(39.0))
            .px(p.px(13.0))
            .py(p.px(8.0))
            .rounded(p.r(8.0))
            .cursor_pointer()
            .bg(if active {
                p.active_glass
            } else {
                rgba(0x00000000)
            })
            .text_color(if active { p.accent } else { p.nav_ink })
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .when(active, |el| {
                el.child(
                    div()
                        .absolute()
                        .left(p.px(1.0))
                        .w(p.px(2.5))
                        .h(p.px(18.0))
                        .rounded(p.r(4.0))
                        .bg(p.accent),
                )
            })
            .child(icon_svg(
                icon,
                18.0 * z,
                if active { p.accent } else { p.nav_ink },
            ))
            .child(
                div()
                    .text_size(p.text(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.nav = target_nav.clone();
                this.modal = target_modal.clone();
                this.album_filter_active = false;
                this.favorites_view.filter_active = false;
                this.history_view.close_menus();
                this.history_view.filter_active = false;
                this.listen_later_view.reset_transient();
                this.playlist_view.reset_transient();
                this.compact_sidebar_open = false;
                this.queue_ui.close_menus();
                this.tracks_view.close_popovers();
                this.tracks_view.active_search = None;
                if target_nav == ActiveNav::Genres {
                    this.selected_genre = None;
                }
                if target_nav == ActiveNav::Albums {
                    this.selected_album = None;
                }
                cx.notify();
            }))
    };

    let section_label = |text: &'static str| {
        div()
            .mx(p.px(13.0))
            .mb(p.px(8.0))
            .text_size(p.text(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted)
            .child(text)
    };

    let playlists_ui = render_playlist_rows(app, p, cx);

    div()
        .id("sidebar-nav")
        .flex_1()
        .overflow_y_scroll()
        .px(p.px(14.0))
        .py(p.px(8.0))
        .flex()
        .flex_col()
        .gap(p.px(22.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(section_label(t(loc, "nav.discover")))
                .child(nav_btn(
                    "nav-home",
                    "house",
                    t(loc, "nav.home"),
                    app.nav == ActiveNav::Home && app.modal.is_none(),
                    ActiveNav::Home,
                    None,
                    cx,
                ))
                .child(nav_btn(
                    "nav-genres",
                    "tag",
                    t(loc, "nav.genres"),
                    app.nav == ActiveNav::Genres && app.modal.is_none(),
                    ActiveNav::Genres,
                    None,
                    cx,
                ))
                .child(nav_btn(
                    "nav-listen-later",
                    "clock-check",
                    t(loc, "nav.listen_later"),
                    app.nav == ActiveNav::ListenLater && app.modal.is_none(),
                    ActiveNav::ListenLater,
                    None,
                    cx,
                ))
                .child(nav_btn(
                    "nav-queue",
                    "list-music",
                    t(loc, "nav.queue"),
                    app.nav == ActiveNav::Queue && app.modal.is_none(),
                    ActiveNav::Queue,
                    None,
                    cx,
                ))
                .child(nav_btn(
                    "nav-history",
                    "history",
                    t(loc, "nav.history"),
                    app.nav == ActiveNav::History && app.modal.is_none(),
                    ActiveNav::History,
                    None,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(section_label(t(loc, "nav.library")))
                .child(nav_btn(
                    "nav-albums",
                    "disc-3",
                    t(loc, "nav.albums"),
                    app.nav == ActiveNav::Albums && app.modal.is_none(),
                    ActiveNav::Albums,
                    None,
                    cx,
                ))
                .child(nav_btn(
                    "nav-tracks",
                    "music-2",
                    t(loc, "nav.tracks"),
                    app.nav == ActiveNav::Tracks && app.modal.is_none(),
                    ActiveNav::Tracks,
                    None,
                    cx,
                ))
                .child(nav_btn(
                    "nav-favs",
                    "heart",
                    t(loc, "nav.favorites"),
                    app.nav == ActiveNav::Favorites && app.modal.is_none(),
                    ActiveNav::Favorites,
                    None,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pr(p.px(8.0))
                        .child(section_label(t(loc, "nav.playlists")))
                        .child(
                            div()
                                .id("btn-new-playlist")
                                .size(p.px(24.0))
                                .rounded(p.r(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg("plus", 14.0 * z, p.muted))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.input_text.clear();
                                    this.modal = Some(ModalKind::NewPlaylist(None));
                                    cx.notify();
                                })),
                        ),
                )
                .children(playlists_ui),
        )
}
