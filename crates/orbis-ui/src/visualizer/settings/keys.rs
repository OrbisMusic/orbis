use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::settings::keycap;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::visualizer::KEYS;
use gpui::{AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};

pub(super) fn key_rows(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let loc = app.session.locale;
    // The toggle chord is rebindable (Settings ▸ Shortcuts); the in-view keys are fixed.
    let toggle_caps: Vec<String> = app.shortcut_chord("app.visualizer").map(|c| crate::shortcuts::glyphs(&c)).unwrap_or_default();
    let key_row = |label: String, caps: Vec<String>, last: bool| {
        div()
            .w_full()
            .px(p.px(16.0))
            .py(p.px(10.0))
            .when(!last, |el| el.border_b(p.bw()).border_color(p.row_border))
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(12.0))
            .child(div().text_size(p.text(13.4)).text_color(p.ink).child(label))
            .child(div().flex().gap(p.px(3.0)).children(caps.into_iter().map(|g| keycap(g, false, p))))
            .into_any_element()
    };
    let mut key_rows = vec![
        div()
            .w_full()
            .px(p.px(16.0))
            .py(p.px(12.0))
            .border_b(p.bw())
            .border_color(p.row_border)
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "tip.visualizer")))
                    .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "viz.toggle_desc"))),
            )
            .child(
                div()
                    .id("set-viz-toggle-key")
                    .flex()
                    .items_center()
                    .gap(p.px(3.0))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .children(toggle_caps.into_iter().map(|g| keycap(g, false, p)))
                    .child(div().ml(p.px(6.0)).child(icon_svg("chevron-right", 12.0 * p.m.zoom, p.subtle)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_settings_tab(crate::state::SettingsTab::Shortcuts);
                        this.invalidate_each([Dirty::Nav, Dirty::Layer(LayerKind::SettingsModal), Dirty::Layer(LayerKind::VizOverlay)], cx);
                    })),
            )
            .into_any_element(),
    ];
    let last = KEYS.len() - 1;
    key_rows.extend(KEYS.iter().enumerate().map(|(i, (k, l))| key_row(t(loc, l).to_string(), vec![(*k).to_string()], i == last)));
    key_rows
}
