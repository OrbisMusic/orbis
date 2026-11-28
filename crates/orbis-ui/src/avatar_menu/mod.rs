use crate::i18n::{t, tf};
use crate::library_logic::group_albums;
use crate::state::{AvatarSubmenu, ModalKind, OrbisApp, SettingsTab};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};

mod rows;
mod submenu;

use submenu::render_submenu;

pub fn render_avatar_menu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let (loc, active_sub) = (app.session.locale, app.avatar_submenu);
    let n = group_albums(&app.tracks).len().to_string();

    let submenu_row = |id: &'static str,
                       ico: &'static str,
                       label: &'static str,
                       target: AvatarSubmenu,
                       cx: &mut Context<OrbisApp>| {
        rows::submenu_row(p, active_sub, id, ico, label, target, cx)
    };
    let action_row =
        |id: &'static str,
         ico: &'static str,
         label: &'static str,
         on_press: fn(&mut OrbisApp, &mut Context<OrbisApp>),
         cx: &mut Context<OrbisApp>| rows::action_row(p, id, ico, label, on_press, cx);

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
                            div()
                                .text_size(p.text(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .truncate()
                                .child(t(loc, "modal.profile_title")),
                        )
                        .child(
                            div()
                                .text_size(p.text(11.0))
                                .text_color(p.muted)
                                .truncate()
                                .child(tf(loc, "modal.profile_subtitle", &[("n", &n)])),
                        ),
                ),
        )
        .child(submenu_row(
            "av-theme",
            "palette",
            t(loc, "menu.theme"),
            AvatarSubmenu::Theme,
            cx,
        ))
        .child(submenu_row(
            "av-deck",
            "sliders",
            t(loc, "menu.decks"),
            AvatarSubmenu::DeckPreset,
            cx,
        ))
        .child(submenu_row(
            "av-surface",
            "sliders",
            t(loc, "menu.ui_surface"),
            AvatarSubmenu::UiSurface,
            cx,
        ))
        .child(action_row(
            "av-themes-mods",
            "palette",
            t(loc, "settings.tab.themes_mods"),
            |a, _| a.open_settings_tab(SettingsTab::ThemesMods),
            cx,
        ))
        .child(action_row(
            "av-settings",
            "settings",
            t(loc, "nav.settings"),
            |a, _| a.open_settings(),
            cx,
        ))
        .child(action_row(
            "av-lens",
            "compass",
            t(loc, "menu.lens_radio"),
            |a, _| {
                a.refresh_lens();
                a.modal = Some(ModalKind::FacetLens);
            },
            cx,
        ))
        .child(action_row(
            "av-remote",
            "globe",
            t(loc, "menu.remote_pairing"),
            |a, _| a.open_remote_pair(),
            cx,
        ))
        .child(action_row(
            "av-fidelity",
            "audio-lines",
            t(loc, "modal.profile_fidelity"),
            |a, _| a.modal = Some(ModalKind::FidelityLedger),
            cx,
        ))
        .child(action_row(
            "av-import",
            "folder",
            t(loc, "modal.profile_import"),
            OrbisApp::import_default_music_folder,
            cx,
        ))
        .child(action_row(
            "av-shortcuts",
            "search",
            t(loc, "modal.profile_shortcuts"),
            |a, _| a.modal = Some(ModalKind::Shortcuts),
            cx,
        ));

    div()
        .id("avatar-menu-backdrop")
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
                .when_some(active_sub, |el, sub| {
                    el.child(render_submenu(app, sub, p, cx))
                })
                .child(main_card),
        )
        .into_any_element()
}
