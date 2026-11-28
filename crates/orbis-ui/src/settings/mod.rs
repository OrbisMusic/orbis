mod ai_engine;
pub mod ai_model_menu;
pub mod ai_model_state;
pub mod ai_state;
pub use ai_model_menu::render_ai_model_menu;
mod audio;
mod audio_hal;
pub(crate) mod general;
mod layout_slots;
mod library;
mod shortcuts;
mod themes_mods;
mod themes_mods_rows;
mod widgets;

pub(crate) use widgets::{section_card, segment_btn, segment_group, setting_row, toggle_switch};

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{OrbisApp, SettingsTab};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};

pub fn render_settings_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active_tab = app.settings_tab;
    let tabs: [(&'static str, &'static str, &'static str, SettingsTab); 6] = [
        (
            "set-tab-general",
            "palette",
            "settings.tab.general",
            SettingsTab::General,
        ),
        (
            "set-tab-themes",
            "sparkles",
            "settings.tab.themes_mods",
            SettingsTab::ThemesMods,
        ),
        (
            "set-tab-audio",
            "sliders",
            "settings.tab.audio",
            SettingsTab::Audio,
        ),
        (
            "set-tab-ai",
            "sparkles",
            "settings.tab.ai",
            SettingsTab::AiEngine,
        ),
        (
            "set-tab-library",
            "folder",
            "settings.tab.library",
            SettingsTab::Library,
        ),
        (
            "set-tab-about",
            "info",
            "settings.tab.about",
            SettingsTab::About,
        ),
    ];

    let z = p.m.zoom;
    let stacked = app.layout.settings_stacked();
    let nav_items: Vec<_> = tabs
        .into_iter()
        .map(|(id, ico, key, tab)| {
            let active = active_tab == tab;
            div()
                .id(id)
                .relative()
                .when(!stacked, |el| el.w_full())
                .min_h(p.px(36.0))
                .px(p.px(12.0))
                .py(p.px(7.0))
                .rounded(p.r(9.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .bg(if active {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .text_color(if active { p.accent } else { p.subtle })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .when(active && !stacked, |el| {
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
                    ico,
                    15.5 * z,
                    if active { p.accent } else { p.subtle },
                ))
                .child(
                    div()
                        .text_size(p.text(13.2))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(t(loc, key)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.flush_ai_config();
                    this.settings_tab = tab;
                    this.ai_ui.active_field = None;
                    if tab == SettingsTab::AiEngine && !this.ai_ui.scanned_once {
                        this.scan_ai_engines(false, cx);
                    }
                    cx.notify();
                }))
        })
        .collect();

    let pane = match active_tab {
        SettingsTab::General => general::render_general_tab(app, p, cx),
        SettingsTab::ThemesMods => themes_mods::render_themes_mods_tab(app, p, cx),
        SettingsTab::Audio => audio::render_audio_tab(app, p, cx),
        SettingsTab::AiEngine => ai_engine::render_ai_tab(app, p, cx),
        SettingsTab::Library => library::render_library_tab(app, p, cx),
        SettingsTab::About => shortcuts::render_about_tab(app, p),
    };

    div()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .min_h(p.px(58.0))
                .pt(p.px(8.0))
                .mb(p.px(22.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(16.0))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "settings.title")),
                        )
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child("."),
                        ),
                )
                .child(
                    div()
                        .id("settings-back-home")
                        .h(p.px(32.0))
                        .pl(p.px(9.0))
                        .pr(p.px(12.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("chevron-left", 14.0 * z, p.subtle))
                        .child(
                            div()
                                .text_size(p.text(12.2))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(t(loc, "topbar.title")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.go_home();
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .when(stacked, |el| el.flex_col().gap(p.px(16.0)))
                .when(!stacked, |el| el.items_start().gap(p.px(24.0)))
                .child(
                    div()
                        .flex()
                        .when(stacked, |el| el.w_full().flex_wrap().gap(p.px(6.0)))
                        .when(!stacked, |el| {
                            el.w(p.px(196.0)).flex_shrink_0().flex_col().gap(p.px(4.0))
                        })
                        .children(nav_items),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .w_full()
                        .max_w(p.px(740.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(20.0))
                        .child(pane),
                ),
        )
        .into_any_element()
}
