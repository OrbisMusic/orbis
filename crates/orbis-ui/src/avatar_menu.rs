use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::group_albums;
use crate::state::{AvatarSubmenu, ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{DeckThemeId, LayoutSlots};

pub fn render_avatar_menu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let n = group_albums(&app.tracks).len().to_string();
    let active_sub = app.avatar_submenu;

    let submenu_row = |id: &'static str,
                       ico: &'static str,
                       label: &'static str,
                       target: AvatarSubmenu,
                       cx: &mut Context<OrbisApp>| {
        let is_open = active_sub == Some(target);
        div()
            .id(id)
            .w_full().px(px(10.0)).py(px(8.5)).rounded(px(8.0))
            .flex().items_center().gap(px(10.0)).cursor_pointer()
            .when(is_open, |el| el.bg(p.active_glass))
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(ico, 15.5, p.accent))
            .child(div().flex_1().min_w(px(0.0)).text_size(px(13.0)).text_color(p.ink).truncate().child(label))
            .child(icon_svg("chevron-left", 13.5, if is_open { p.accent } else { p.muted }))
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

    let action_row = |id: &'static str,
                      ico: &'static str,
                      label: &'static str,
                      on_press: fn(&mut OrbisApp, &mut Context<OrbisApp>),
                      cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .w_full().px(px(10.0)).py(px(8.5)).rounded(px(8.0))
            .flex().items_center().gap(px(10.0)).cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(ico, 15.5, p.accent))
            .child(div().flex_1().min_w(px(0.0)).text_size(px(13.0)).text_color(p.ink).truncate().child(label))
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
        .w(px(276.0)).p(px(8.0)).rounded(px(14.0))
        .bg(p.modal).border_1().border_color(p.edge).shadow_lg()
        .flex().flex_col().gap(px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id("av-header")
                .px(px(10.0)).py(px(8.0)).mb(px(4.0))
                .border_b_1().border_color(p.edge)
                .flex().items_center().gap(px(10.0))
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if *hovered && this.avatar_submenu.is_some() {
                        this.avatar_submenu = None;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .size(px(30.0)).rounded(px(999.0)).bg(p.active_glass).border_1().border_color(p.badge_border)
                        .flex().items_center().justify_center().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("H"),
                )
                .child(
                    div()
                        .flex_1().min_w(px(0.0)).flex().flex_col()
                        .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t(loc, "modal.profile_title")))
                        .child(div().text_size(px(11.0)).text_color(p.muted).truncate().child(tf(loc, "modal.profile_subtitle", &[("n", &n)]))),
                ),
        )
        .child(submenu_row("av-theme", "palette", t(loc, "menu.theme"), AvatarSubmenu::Theme, cx))
        .child(submenu_row("av-deck", "sliders", "Orbis Decks", AvatarSubmenu::DeckPreset, cx))
        .child(submenu_row("av-surface", "sliders", t(loc, "menu.ui_surface"), AvatarSubmenu::UiSurface, cx))
        .child(action_row("av-settings", "settings", t(loc, "nav.settings"), |a, _| a.open_settings(), cx))
        .child(action_row("av-lens", "compass", "Facet Lens & Orbit Radio", |a, _| { a.refresh_lens(); a.modal = Some(ModalKind::FacetLens); }, cx))
        .child(action_row("av-remote", "globe", "Remote Pairing (QR / PIN)", |a, _| a.open_remote_pair(), cx))
        .child(action_row("av-fidelity", "audio-lines", t(loc, "modal.profile_fidelity"), |a, _| a.modal = Some(ModalKind::FidelityLedger), cx))
        .child(action_row("av-import", "folder", t(loc, "modal.profile_import"), OrbisApp::import_default_music_folder, cx))
        .child(action_row("av-shortcuts", "search", t(loc, "modal.profile_shortcuts"), |a, _| a.modal = Some(ModalKind::Shortcuts), cx));

    div()
        .id("avatar-menu-backdrop")
        .absolute().inset_0()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.close_avatar_menu();
            cx.notify();
        }))
        .child(
            div()
                .id("avatar-menu-shell")
                .absolute().top(px(46.0)).right(px(16.0))
                .flex().items_start()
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
    let offset_y = match sub {
        AvatarSubmenu::Theme => 54.0,
        AvatarSubmenu::DeckPreset => 90.0,
        AvatarSubmenu::UiSurface => 126.0,
    };
    let card = match sub {
        AvatarSubmenu::Theme => render_theme_submenu(app, p, cx),
        AvatarSubmenu::DeckPreset => crate::deck_materializer::render_deck_submenu(app, p, cx),
        AvatarSubmenu::UiSurface => render_surface_submenu(app, p, cx),
    };
    div()
        .id("avatar-submenu-zone")
        .pt(px(offset_y)).pr(px(8.0))
        .child(
            div()
                .id("avatar-submenu-card")
                .w(px(276.0)).p(px(8.0)).rounded(px(14.0))
                .bg(p.modal).border_1().border_color(p.edge).shadow_lg()
                .flex().flex_col().gap(px(2.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(card),
        )
        .into_any_element()
}

fn render_theme_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let mode = app.session.color_mode;
    let cur = app.session.theme;
    DeckThemeId::ALL
        .into_iter()
        .enumerate()
        .map(|(idx, th)| {
            let active = cur == th;
            let swatch = Palette::from_theme(th, mode).accent;
            div()
                .id(("sub-th", idx))
                .w_full().px(px(10.0)).py(px(8.5)).rounded(px(8.0))
                .flex().items_center().gap(px(10.0)).cursor_pointer()
                .when(active, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(div().size(px(10.0)).rounded(px(999.0)).bg(swatch).flex_shrink_0())
                .child(div().flex_1().min_w(px(0.0)).text_size(px(13.0)).text_color(p.ink).truncate().child(th.name()))
                .when(active, |el| el.child(icon_svg("check", 14.0, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session.theme = th;
                    this.persist();
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect()
}

type SlotEntry = (&'static str, &'static str, bool, fn(&mut LayoutSlots));

fn render_surface_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let (loc, slots) = (app.session.locale, app.session.slots);
    let entries: [SlotEntry; 7] = [
        ("sub-sl-side", "modal.slot_sidebar", slots.show_sidebar, |s| s.show_sidebar = !s.show_sidebar),
        ("sub-sl-blur", "modal.slot_sidebar_blur", slots.sidebar_blur, |s| s.sidebar_blur = !s.sidebar_blur),
        ("sub-sl-menubar", "modal.slot_menubar", slots.show_menubar_marquee, |s| s.show_menubar_marquee = !s.show_menubar_marquee),
        ("sub-sl-vu", "modal.slot_vu", slots.show_vu_strip, |s| s.show_vu_strip = !s.show_vu_strip),
        ("sub-sl-hero", "modal.slot_hero", slots.show_hero, |s| s.show_hero = !s.show_hero),
        ("sub-sl-shelf", "modal.slot_shelf", slots.show_shelf, |s| s.show_shelf = !s.show_shelf),
        ("sub-sl-next", "modal.slot_up_next", slots.show_up_next, |s| s.show_up_next = !s.show_up_next),
    ];

    let mut rows: Vec<AnyElement> = entries
        .into_iter()
        .map(|(id, key, on, toggle)| {
            div()
                .id(id)
                .w_full().px(px(10.0)).py(px(8.5)).rounded(px(8.0))
                .flex().items_center().gap(px(10.0)).cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(
                    div()
                        .size(px(15.5)).flex_shrink_0().flex().items_center().justify_center()
                        .when(on, |el| el.child(icon_svg("check", 14.5, p.accent))),
                )
                .child(div().flex_1().min_w(px(0.0)).text_size(px(13.0)).text_color(if on { p.ink } else { p.subtle }).truncate().child(t(loc, key)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(&mut this.session.slots);
                    this.sync_menubar();
                    this.persist();
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    rows.push(div().h(px(1.0)).my(px(4.0)).bg(p.edge).into_any_element());
    rows.push(
        div()
            .id("sub-sl-reset")
            .w_full().px(px(10.0)).py(px(8.5)).rounded(px(8.0))
            .flex().items_center().gap(px(10.0)).cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg("repeat", 14.5, p.muted))
            .child(div().flex_1().min_w(px(0.0)).text_size(px(13.0)).text_color(p.subtle).truncate().child(t(loc, "modal.slot_reset")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_deck_safe();
                cx.notify();
            }))
            .into_any_element(),
    );
    rows
}
