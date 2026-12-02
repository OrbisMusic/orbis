use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{AvatarSubmenu, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::theme_metrics::parse_hex_rgba;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_deck::{SHIPPED_THEMES, ThemePack, shipped_bytes};
use orbis_types::DeckThemeId;

pub fn render_avatar_menu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let n = app.album_cache.groups(&app.tracks, app.tracks_rev).len().to_string();
    let active_sub = app.avatar_submenu;

    let submenu_row = |id: &'static str, ico: &'static str, label: &'static str, target: AvatarSubmenu, cx: &mut Context<OrbisApp>| {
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
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.avatar_submenu = Some(target);
                cx.notify();
            }))
    };

    let action_row =
        |id: &'static str, ico: &'static str, label: &'static str, on_press: fn(&mut OrbisApp, &mut Context<OrbisApp>), cx: &mut Context<OrbisApp>| {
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
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_avatar_menu();
                    on_press(this, cx);
                    cx.notify();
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
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if *hovered && this.avatar_submenu.is_some() {
                        this.avatar_submenu = None;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .bg(p.active_glass)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(p.text(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child("H"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t(loc, "modal.profile_title")),
                        )
                        .child(div().text_size(p.text(11.0)).text_color(p.muted).truncate().child(tf(loc, "modal.profile_subtitle", &[("n", &n)]))),
                ),
        )
        .child(submenu_row("av-theme", "palette", t(loc, "menu.theme"), AvatarSubmenu::Theme, cx))
        .child(submenu_row("av-layout", "layout", t(loc, "menu.layout"), AvatarSubmenu::Layout, cx))
        .child(action_row("av-settings", "settings", t(loc, "nav.settings"), |a, _| a.open_settings(), cx))
        .child(action_row("av-remote", "globe", t(loc, "menu.remote_pairing"), |a, _| a.open_remote_pair(), cx))
        .child(action_row("av-shortcuts", "terminal", t(loc, "modal.profile_shortcuts"), |a, _| a.modal = Some(ModalKind::Shortcuts), cx))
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
                cx.notify();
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
                        cx.notify();
                    }
                }))
                .when_some(active_sub, |el, sub| el.child(render_submenu(app, sub, p, cx)))
                .child(main_card),
        )
        .into_any_element()
}

fn render_submenu(app: &OrbisApp, sub: AvatarSubmenu, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let (offset_y, card) = match sub {
        AvatarSubmenu::Theme => (54.0, render_theme_submenu(app, p, cx)),
        AvatarSubmenu::Layout => (90.0, render_layout_submenu(app, p, cx)),
    };
    div()
        .id("avatar-submenu-zone")
        .pt(p.px(offset_y))
        .pr(p.px(8.0))
        .child(
            div()
                .id("avatar-submenu-card")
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
                .children(card),
        )
        .into_any_element()
}

fn render_theme_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let mode = app.session.color_mode;
    DeckThemeId::ALL
        .into_iter()
        .enumerate()
        .map(|(idx, th)| {
            let active = app.session.theme == th;
            div()
                .id(("sub-th", idx))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.5))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .when(active, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(div().size(p.px(10.0)).rounded(p.r(999.0)).bg(Palette::from_theme(th, mode).accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.ink).truncate().child(th.name()))
                .when(active, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session.theme = th;
                    this.persist();
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect()
}

/// Theme packs (Default, Classic Amp, user packs from the config home are in View ▸ Layout).
fn render_layout_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let cur = app.shell.workspace.theme.id.as_str();
    SHIPPED_THEMES
        .into_iter()
        .enumerate()
        .map(|(idx, id)| {
            let active = cur == id;
            let pack = shipped_bytes(&format!("themes/{id}.json")).and_then(|b| serde_json::from_slice::<ThemePack>(b).ok()).unwrap_or_default();
            let swatch = parse_hex_rgba(&pack.palette.resolve(pack.mode, false).accent).unwrap_or(p.accent);
            div()
                .id(("sub-layout", idx))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.5))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .when(active, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(div().size(p.px(10.0)).rounded(p.r(999.0)).bg(swatch).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.ink).truncate().child(pack.name))
                .when(active, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_ws_command("theme.switch", serde_json::json!({ "id": id }), cx);
                }))
                .into_any_element()
        })
        .collect()
}
