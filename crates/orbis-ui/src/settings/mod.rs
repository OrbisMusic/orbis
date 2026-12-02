mod ai_engine;
pub mod ai_model_menu;
pub mod ai_model_state;
pub mod ai_state;
pub use ai_model_menu::render_ai_model_menu;
mod audio;
mod audio_hal;
mod audio_studio;
pub(crate) mod general;
pub(crate) mod headspace;
mod library;
mod shortcut_editor;
pub(crate) use shortcut_editor::keycap;
mod shortcuts;
mod themes_mods;
mod themes_mods_rows;

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{OrbisApp, SettingsTab};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px,
    rgba,
};

pub fn render_settings_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active_tab = app.settings_tab;
    let tabs: [(&'static str, &'static str, &'static str, SettingsTab); 8] = [
        ("set-tab-general", "layout", "settings.tab.general", SettingsTab::General),
        ("set-tab-themes", "palette", "settings.tab.themes_mods", SettingsTab::ThemesMods),
        ("set-tab-audio", "sliders", "settings.tab.audio", SettingsTab::Audio),
        ("set-tab-visualizer", "aperture", "settings.tab.visualizer", SettingsTab::Visualizer),
        ("set-tab-ai", "sparkles", "settings.tab.ai", SettingsTab::AiEngine),
        ("set-tab-library", "folder", "settings.tab.library", SettingsTab::Library),
        ("set-tab-shortcuts", "keyboard", "settings.tab.shortcuts", SettingsTab::Shortcuts),
        ("set-tab-about", "info", "settings.tab.about", SettingsTab::About),
    ];

    let stacked = app.layout.settings_stacked();
    let page_scroll = app.shell.scroll_handle("settings-pane");
    // GPUI has no `position: sticky`: the whole page scrolls (title leaves), and the tab column is pushed
    // down so it never rises above 56px from the viewport top (clear of the title-bar arrows). Its natural
    // top is the header height: 42 + 58 + 22.
    let scrolled = -f32::from(page_scroll.offset().y);
    let nav_pin = if stacked { 0.0 } else { (scrolled - (122.0 - 56.0) * p.m.zoom).max(0.0) };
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
                .bg(if active { p.active_glass } else { rgba(0x00000000) })
                .text_color(if active { p.accent } else { p.subtle })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .when(active && !stacked, |el| el.child(div().absolute().left(p.px(1.0)).w(p.px(2.5)).h(p.px(18.0)).rounded(p.r(4.0)).bg(p.accent)))
                .child(icon_svg(ico, 15.5 * p.m.zoom, if active { p.accent } else { p.subtle }))
                .child(div().text_size(p.text(13.2)).font_weight(FontWeight::MEDIUM).truncate().child(t(loc, key)))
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
        SettingsTab::Visualizer => crate::visualizer::render_settings_tab(app, p, cx),
        SettingsTab::AiEngine => ai_engine::render_ai_tab(app, p, cx),
        SettingsTab::Library => library::render_library_tab(app, p, cx),
        SettingsTab::Shortcuts => shortcut_editor::render_shortcuts_tab(app, p, cx),
        SettingsTab::About => shortcuts::render_about_tab(app, p),
    };

    div()
        .id("settings-page-scroll")
        .track_scroll(&page_scroll)
        .size_full()
        .overflow_y_scroll()
        // The offset changes on every wheel tick; re-render so the tab column follows.
        .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .child(
            div()
                .flex_shrink_0()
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
                        .child(div().text_size(p.text(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "settings.title")))
                        .child(div().text_size(p.text(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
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
                        .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.subtle))
                        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "topbar.title")))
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
                        .flex_shrink_0()
                        .when(stacked, |el| el.w_full().flex_wrap().gap(p.px(6.0)))
                        .when(!stacked, |el| el.relative().top(px(nav_pin)).w(p.px(196.0)).flex_col().gap(p.px(4.0)))
                        .children(nav_items),
                )
                .child(div().flex_1().min_w(p.px(0.0)).w_full().max_w(p.px(740.0)).flex().flex_col().gap(p.px(20.0)).child(pane)),
        )
        .into_any_element()
}

pub(crate) fn section_card(title: &str, rows: Vec<AnyElement>, p: Palette) -> AnyElement {
    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .child(div().px(p.px(2.0)).text_size(p.text(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(title.to_string()))
        .child(div().w_full().rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge).overflow_hidden().flex().flex_col().children(rows))
        .into_any_element()
}

pub(crate) fn setting_row(title: impl Into<SharedString>, desc: impl Into<SharedString>, control: AnyElement, is_last: bool, p: Palette) -> AnyElement {
    div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(13.0))
        .when(!is_last, |el| el.border_b(p.bw()).border_color(p.row_border))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(180.0))
                .flex()
                .flex_col()
                .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title.into()))
                .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).child(desc.into())),
        )
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}

pub(crate) fn toggle_switch(
    id: impl Into<SharedString>,
    on: bool,
    p: Palette,
    on_toggle: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id.into())
        .w(p.px(40.0))
        .h(p.px(22.0))
        .p(p.px(3.0))
        .rounded(p.r(999.0))
        .bg(if on { p.accent } else { p.edge })
        .flex()
        .items_center()
        .when(on, |el| el.justify_end())
        .cursor_pointer()
        .child(div().size(p.px(16.0)).rounded(p.r(999.0)).bg(if on { p.primary_ink } else { p.subtle }))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_toggle(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub(crate) fn segment_group(items: Vec<AnyElement>, p: Palette) -> AnyElement {
    div()
        .p(p.px(3.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(3.0))
        .children(items)
        .into_any_element()
}

pub(crate) fn segment_btn(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id.into())
        .h(p.px(28.0))
        .px(p.px(11.0))
        .rounded(p.r(7.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if active { p.active_bg } else { rgba(0x00000000) })
        .text_color(if active { p.accent } else { p.subtle })
        .hover(|s| s.text_color(p.ink))
        .text_size(p.text(12.2))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .child(label.into())
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this, cx);
            cx.notify();
        }))
        .into_any_element()
}
