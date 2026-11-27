mod ai_engine;
pub mod ai_model_menu;
pub mod ai_model_state;
pub mod ai_state;
pub use ai_model_menu::render_ai_model_menu;
mod audio;
mod audio_hal;
mod audio_studio;
pub(crate) mod general;
mod library;
mod shortcuts;

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{OrbisApp, SettingsTab};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};

pub fn render_settings_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active_tab = app.settings_tab;
    let tabs: [(&'static str, &'static str, &'static str, SettingsTab); 5] = [
        ("set-tab-general", "palette", "settings.tab.general", SettingsTab::General),
        ("set-tab-audio", "sliders", "settings.tab.audio", SettingsTab::Audio),
        ("set-tab-ai", "sparkles", "settings.tab.ai", SettingsTab::AiEngine),
        ("set-tab-library", "folder", "settings.tab.library", SettingsTab::Library),
        ("set-tab-about", "info", "settings.tab.about", SettingsTab::About),
    ];

    let stacked = app.layout.settings_stacked();
    let nav_items: Vec<_> = tabs
        .into_iter()
        .map(|(id, ico, key, tab)| {
            let active = active_tab == tab;
            div()
                .id(id)
                .relative()
                .when(!stacked, |el| el.w_full())
                .min_h(px(36.0))
                .px(px(12.0))
                .py(px(7.0))
                .rounded(px(9.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .bg(if active { p.active_glass } else { rgba(0x00000000) })
                .text_color(if active { p.accent } else { p.subtle })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .when(active && !stacked, |el| {
                    el.child(div().absolute().left(px(1.0)).w(px(2.5)).h(px(18.0)).rounded(px(4.0)).bg(p.accent))
                })
                .child(icon_svg(ico, 15.5, if active { p.accent } else { p.subtle }))
                .child(div().text_size(px(13.2)).font_weight(FontWeight::MEDIUM).truncate().child(t(loc, key)))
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
        SettingsTab::Audio => audio::render_audio_tab(app, p, cx),
        SettingsTab::AiEngine => ai_engine::render_ai_tab(app, p, cx),
        SettingsTab::Library => library::render_library_tab(app, p, cx),
        SettingsTab::About => shortcuts::render_about_tab(app, p),
    };

    div()
        .w_full()
        .pb(px(36.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mt(px(42.0))
                .min_h(px(58.0))
                .pt(px(8.0))
                .mb(px(22.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "settings.title")))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(
                    div()
                        .id("settings-back-home")
                        .h(px(32.0)).pl(px(9.0)).pr(px(12.0)).rounded(px(999.0))
                        .border_1().border_color(p.edge)
                        .flex().items_center().gap(px(5.0)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("chevron-left", 14.0, p.subtle))
                        .child(div().text_size(px(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "topbar.title")))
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
                .when(stacked, |el| el.flex_col().gap(px(16.0)))
                .when(!stacked, |el| el.items_start().gap(px(24.0)))
                .child(
                    div()
                        .flex()
                        .when(stacked, |el| el.w_full().flex_wrap().gap(px(6.0)))
                        .when(!stacked, |el| el.w(px(196.0)).flex_shrink_0().flex_col().gap(px(4.0)))
                        .children(nav_items),
                )
                .child(div().flex_1().min_w(px(0.0)).w_full().max_w(px(740.0)).flex().flex_col().gap(px(20.0)).child(pane)),
        )
        .into_any_element()
}

pub(crate) fn section_card(title: &str, rows: Vec<AnyElement>, p: Palette) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().px(px(2.0)).text_size(px(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(title.to_string()))
        .child(div().w_full().rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge).overflow_hidden().flex().flex_col().children(rows))
        .into_any_element()
}

pub(crate) fn setting_row(
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    control: AnyElement,
    is_last: bool,
    p: Palette,
) -> AnyElement {
    div()
        .w_full()
        .px(px(16.0))
        .py(px(13.0))
        .when(!is_last, |el| el.border_b_1().border_color(p.row_border))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(px(180.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title.into()))
                .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(p.muted).child(desc.into())),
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
        .w(px(40.0))
        .h(px(22.0))
        .p(px(3.0))
        .rounded(px(999.0))
        .bg(if on { p.accent } else { p.edge })
        .flex()
        .items_center()
        .when(on, |el| el.justify_end())
        .cursor_pointer()
        .child(div().size(px(16.0)).rounded(px(999.0)).bg(if on { p.primary_ink } else { p.subtle }))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_toggle(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub(crate) fn segment_group(items: Vec<AnyElement>, p: Palette) -> AnyElement {
    div()
        .p(px(3.0))
        .rounded(px(10.0))
        .bg(p.canvas)
        .border_1()
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(px(3.0))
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
        .h(px(28.0))
        .px(px(11.0))
        .rounded(px(7.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if active { p.active_bg } else { rgba(0x00000000) })
        .text_color(if active { p.accent } else { p.subtle })
        .hover(|s| s.text_color(p.ink))
        .text_size(px(12.2))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .child(label.into())
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this, cx);
            cx.notify();
        }))
        .into_any_element()
}
