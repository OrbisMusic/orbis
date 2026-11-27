use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgb,
    rgba,
};

pub fn render_sidebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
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
        let active = app.nav == ActiveNav::Playlist(key.clone());
        playlists_ui.push(
            div()
                .id(SharedString::from(format!("pl-nav-{key}")))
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
                    this.nav = ActiveNav::Playlist(key.clone());
                    this.modal = Some(ModalKind::PlaylistDetail(key.clone()));
                    cx.notify();
                }))
                .into_any_element(),
        );
    }

    div()
        .relative()
        .w(px(app.sidebar_width))
        .h_full()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .bg(p.rail_glass)
        .border_r_1()
        .border_color(p.hairline)
        .child(
            div()
                .id("brand-home")
                .mt(px(42.0)).pt(px(10.0)).pb(px(12.0)).px(px(24.0))
                .flex().items_center().gap(px(10.0)).cursor_pointer()
                .child(icon_svg("orbit", 34.0, p.accent))
                .child(div().text_size(px(19.5)).font_weight(FontWeight::BOLD).text_color(p.ink).child("O R B I S"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.nav = ActiveNav::Home;
                    this.modal = None;
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("sidebar-search")
                .mx(px(14.0)).mb(px(8.0)).h(px(32.0)).px(px(10.0)).rounded(px(9.0))
                .bg(p.card_glass).border_1().border_color(p.edge)
                .flex().items_center().gap(px(8.0)).cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("search", 13.5, p.muted))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(12.2)).text_color(p.muted).truncate().child(t(loc, "topbar.search_placeholder")))
                .child(div().px(px(5.0)).py(px(1.0)).rounded(px(4.0)).border_1().border_color(p.edge).flex_shrink_0().text_size(px(10.0)).text_color(p.subtle).child("⌘ K"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.avatar_menu_open = false;
                    this.input_text.clear();
                    this.modal = Some(ModalKind::Search);
                    cx.notify();
                })),
        )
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
                        .child(nav_btn("nav-mixes", "compass", t(loc, "nav.mixes"), app.nav == ActiveNav::Mixes, ActiveNav::Mixes, Some(ModalKind::Mixes), cx))
                        .child(nav_btn("nav-queue", "list-music", t(loc, "nav.queue"), app.nav == ActiveNav::Queue, ActiveNav::Queue, Some(ModalKind::Queue), cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(section_label(t(loc, "nav.library")))
                        .child(nav_btn("nav-albums", "disc-3", t(loc, "nav.albums"), app.nav == ActiveNav::Albums, ActiveNav::Albums, Some(ModalKind::Albums), cx))
                        .child(nav_btn("nav-tracks", "music-2", t(loc, "nav.tracks"), app.nav == ActiveNav::Tracks, ActiveNav::Tracks, Some(ModalKind::Tracks), cx))
                        .child(nav_btn("nav-favs", "heart", t(loc, "nav.favorites"), app.nav == ActiveNav::Favorites, ActiveNav::Favorites, Some(ModalKind::Favorites), cx))
                        .child(
                            div()
                                .id("nav-import")
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .w_full()
                                .min_h(px(37.0))
                                .px(px(13.0))
                                .py(px(7.0))
                                .rounded(px(8.0))
                                .cursor_pointer()
                                .text_color(p.muted)
                                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                .child(icon_svg("folder", 17.0, p.muted))
                                .child(div().text_size(px(13.2)).child(t(loc, "nav.import_music")))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.import_default_music_folder();
                                    cx.notify();
                                })),
                        ),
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
        .child(
            div()
                .id("zone-card")
                .mx(px(14.0))
                .mb(px(14.0))
                .p(px(11.0))
                .rounded(px(12.0))
                .bg(p.card_glass)
                .border_1()
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(div().size(px(32.0)).rounded(px(8.0)).bg(p.active_glass).flex().items_center().justify_center().child(icon_svg("speaker", 17.0, p.accent)))
                .child(
                    div()
                        .flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0))
                        .child(div().text_size(px(10.8)).text_color(p.muted).child(t(loc, "nav.audio_output")))
                        .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(app.audio.device_name.clone())),
                )
                .child(icon_svg("chevron-up", 14.0, p.muted))
                .on_click(cx.listener(|this, _, _, cx| { this.modal = Some(ModalKind::FidelityLedger); cx.notify(); })),
        )
        .child(
            div()
                .id("sidebar-resize-handle")
                .absolute().top(px(42.0)).bottom_0().right_0().w(px(5.0))
                .cursor(CursorStyle::ResizeLeftRight)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { this.resizing_sidebar = true; cx.stop_propagation(); cx.notify(); })),
        )
        .into_any_element()
}
