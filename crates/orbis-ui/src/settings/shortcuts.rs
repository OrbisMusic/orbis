use super::section_card;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Rgba, Styled, div, prelude::*, px};

pub fn render_about_tab(app: &OrbisApp, p: Palette) -> AnyElement {
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let loc = app.session.locale;
    let shortcuts = [
        ("shortcut.settings", "⌘ ,"),
        ("shortcut.search", "⌘ K"),
        ("shortcut.play", "Space"),
        ("shortcut.seek", "← / →"),
        ("shortcut.mute", "M"),
        ("shortcut.mini_player", "⌘ ⇧ M"),
        ("shortcut.reset", "⌘ ⇧ R"),
        ("shortcut.close", "Esc"),
    ];
    let last_sc = shortcuts.len() - 1;
    let sc_rows: Vec<AnyElement> = shortcuts
        .into_iter()
        .enumerate()
        .map(|(i, (key, kbd))| {
            div()
                .w_full()
                .px(p.px(16.0))
                .py(p.px(11.0))
                .when(i != last_sc, |el| {
                    el.border_b(p.bw()).border_color(p.row_border)
                })
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(p.text(13.4))
                        .text_color(p.ink)
                        .child(t(loc, key)),
                )
                .child(
                    div()
                        .px(p.px(8.0))
                        .py(p.px(3.0))
                        .rounded(p.r(6.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.edge)
                        .font_family(mono.clone())
                        .text_size(p.text(11.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.subtle)
                        .child(kbd),
                )
                .into_any_element()
        })
        .collect();

    let cmds = [
        "/peq warm",
        "/peq bypass",
        "/theme",
        "/mode",
        "/lang",
        "/vu",
        "/mini",
        "/import",
        "/settings",
    ];
    let cmd_chips = cmds.into_iter().map(|c| {
        div()
            .px(p.px(9.0))
            .py(p.px(5.0))
            .rounded(p.r(7.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .font_family(mono.clone())
            .text_size(p.text(11.6))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.accent)
            .child(c)
    });

    let cmd_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .text_size(p.text(12.2))
                .text_color(p.muted)
                .child(t(loc, "settings.cmd_hint")),
        )
        .child(div().flex().flex_wrap().gap(p.px(8.0)).children(cmd_chips))
        .into_any_element();

    let brand_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(16.0))
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .child(
            div()
                .size(p.px(46.0))
                .rounded(p.r(12.0))
                .bg(Rgba {
                    a: 0.14,
                    ..p.accent
                })
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon_svg("orbit", 26.0 * p.m.zoom, p.accent)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(p.px(8.0))
                        .child(
                            div()
                                .text_size(p.text(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child("Orbis Music"),
                        )
                        .child(
                            div()
                                .font_family(mono)
                                .text_size(p.text(11.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.accent)
                                .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                        ),
                )
                .child(
                    div()
                        .mt(p.px(3.0))
                        .text_size(p.text(12.2))
                        .text_color(p.muted)
                        .child(t(loc, "settings.about_engine")),
                ),
        )
        .into_any_element();

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(section_card(
            t(loc, "settings.sec.about"),
            vec![brand_row],
            p,
        ))
        .child(section_card(t(loc, "settings.sec.shortcuts"), sc_rows, p))
        .child(section_card(
            t(loc, "settings.sec.commands"),
            vec![cmd_row],
            p,
        ))
        .into_any_element()
}
