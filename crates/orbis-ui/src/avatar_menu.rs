use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{AvatarSubmenu, ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use submenu::render_submenu;

mod submenu;

pub fn render_avatar_menu(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let n = app.pages.facets().map_or(0, |f| f.albums).to_string();
    crate::library_view::after_render(cx, |pages, cx| pages.want_facets(cx));
    let active_sub = app.avatar_submenu;

    let submenu_row = |id: &'static str, ico: &'static str, label: &'static str, target: AvatarSubmenu, cx: &mut Context<'_, OrbisApp>| {
        let is_open = active_sub == Some(target);
        div()
            .id(id)
            .w_full()
            .px(p.px(10.0))
            .py(p.px(8.5))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .cursor_pointer()
            .when(is_open, |el| el.bg(p.active_glass))
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(ico, 15.5 * p.m.zoom, p.accent))
            .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.ink).truncate().child(label))
            .child(icon_svg("chevron-left", 13.5 * p.m.zoom, if is_open { p.accent } else { p.muted }))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered && this.avatar_submenu != Some(target) {
                    this.avatar_submenu = Some(target);
                    this.invalidate(Dirty::Layer(LayerKind::Menus), cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.avatar_submenu = Some(target);
                this.invalidate(Dirty::Layer(LayerKind::Menus), cx);
            }))
    };

    let action_row =
        |id: &'static str, ico: &'static str, label: &'static str, on_press: fn(&mut OrbisApp, &mut Context<'_, OrbisApp>), cx: &mut Context<'_, OrbisApp>| {
            div()
                .id(id)
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.5))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(ico, 15.5 * p.m.zoom, p.accent))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.ink).truncate().child(label))
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if *hovered && this.avatar_submenu.is_some() {
                        this.avatar_submenu = None;
                        this.invalidate(Dirty::Layer(LayerKind::Menus), cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_avatar_menu();
                    on_press(this, cx);
                    this.invalidate(Dirty::All, cx);
                }))
        };

    let main_card = div()
        .id("avatar-menu-card")
        .w(p.px(276.0))
        .p(p.px(8.0))
        .rounded(p.r(14.0))
        .bg(p.modal)
        .border(p.bw())
        .border_color(p.edge)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id("av-header")
                .px(p.px(10.0))
                .py(p.px(8.0))
                .mb(p.px(4.0))
                .border_b(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if *hovered && this.avatar_submenu.is_some() {
                        this.avatar_submenu = None;
                        this.invalidate(Dirty::Layer(LayerKind::Menus), cx);
                    }
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_avatar_menu();
                    this.wizard.name_buf = this.user_profile.display_name.clone();
                    this.wizard.avatar = this.user_profile.avatar.clone();
                    this.wizard.name_focused = true;
                    this.modal = Some(ModalKind::ProfileEdit);
                    this.invalidate(Dirty::All, cx);
                }))
                .child(crate::wizard::avatar_view::render_avatar_badge(&app.user_profile, 30.0, p))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child({
                            let name = app.user_profile.display_name.trim();
                            if name.is_empty() { t(loc, "modal.profile_title").to_string() } else { name.to_string() }
                        }))
                        .child(div().text_size(p.text(11.0)).text_color(p.muted).truncate().child(tf(loc, "modal.profile_subtitle", &[("n", &n)]))),
                ),
        )
        .child(submenu_row("av-theme", "palette", t(loc, "menu.theme"), AvatarSubmenu::Theme, cx))
        .child(submenu_row("av-layout", "layout", t(loc, "menu.layout"), AvatarSubmenu::Layout, cx))
        .child(action_row("av-settings", "settings", t(loc, "nav.settings"), |a, _| a.open_settings(), cx))
        .child(action_row("av-remote", "globe", t(loc, "menu.remote_pairing"), |a, _| a.open_remote_pair(), cx))
        .child(action_row("av-shortcuts", "terminal", t(loc, "modal.profile_shortcuts"), |a, _| a.modal = Some(ModalKind::Shortcuts), cx))
        .child(action_row("av-wizard", "compass", t(loc, "wizard.reopen"), |a, cx| a.open_wizard_reopened(cx), cx))
        .child(div().h(p.px(1.0)).mx(p.px(10.0)).my(p.px(4.0)).bg(p.edge))
        .child(action_row("av-about", "info", t(loc, "menu.bar.about"), |a, _| a.open_about_modal(), cx))
        .child(action_row("av-update", "download", t(loc, "menu.bar.check_updates"), |a, cx| a.check_for_updates(true, cx), cx));

    div()
        .id("avatar-menu-backdrop")
        .block_mouse_except_scroll()
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_avatar_menu();
                this.invalidate_each([Dirty::Layer(LayerKind::Menus), Dirty::Toast], cx);
            }),
        )
        .child(
            div()
                .id("avatar-menu-shell")
                .absolute()
                .top(p.px(46.0))
                .right(p.px(16.0))
                .flex()
                .items_start()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if !*hovered && this.avatar_submenu.is_some() {
                        this.avatar_submenu = None;
                        this.invalidate(Dirty::Layer(LayerKind::Menus), cx);
                    }
                }))
                .when_some(active_sub, |el, sub| el.child(render_submenu(app, sub, p, cx)))
                .child(main_card),
        )
        .into_any_element()
}
