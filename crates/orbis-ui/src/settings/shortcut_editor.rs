//! Settings ▸ Shortcuts: every catalog shortcut, click a keycap to record a new chord.
mod row;
pub(crate) use row::keycap;
use row::shortcut_row;

use super::section_card;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::shortcuts::{CATALOG, Group, Shortcut};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*};

pub fn render_shortcuts_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let any_custom = !app.shell.settings.shortcuts.is_empty();
    let reset_all = div()
        .id("sc-reset-all")
        .h(p.px(30.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .text_size(p.text(12.2))
        .font_weight(FontWeight::MEDIUM)
        .when(any_custom, |el| {
            el.cursor_pointer().text_color(p.ink).hover(|s| s.border_color(p.accent).bg(p.active_glass)).on_click(cx.listener(|this, _, _, cx| {
                this.reset_all_shortcuts();
                this.invalidate_each(crate::region_views::Dirty::settings(), cx);
            }))
        })
        .when(!any_custom, |el| el.text_color(p.dim))
        .child(icon_svg("undo-2", 13.0 * p.m.zoom, if any_custom { p.subtle } else { p.dim }))
        .child(t(loc, "shortcuts.reset_all"));

    let hero = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(16.0))
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .child(
            div().size(p.px(46.0)).rounded(p.r(12.0)).bg(Rgba { a: 0.14, ..p.accent }).flex().items_center().justify_center().flex_shrink_0().child(icon_svg(
                "keyboard",
                24.0 * p.m.zoom,
                p.accent,
            )),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "shortcuts.title")))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(5.0))
                        .text_size(p.text(12.2))
                        .text_color(p.muted)
                        .child(t(loc, "shortcuts.hint_hold"))
                        .child(keycap("⌘", false, p))
                        .child(t(loc, "shortcuts.hint_click")),
                ),
        )
        .child(reset_all)
        .into_any_element();

    let mut col = div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(div().w_full().rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge).overflow_hidden().child(hero));
    for group in Group::ALL {
        let items: Vec<&Shortcut> = CATALOG
            .iter()
            .filter(|s| s.group == group)
            // Playlist slots only for playlists that exist.
            .filter(|s| group != Group::Playlists || slot_of(s).is_some_and(|n| n <= app.session.playlists.len()))
            .collect();
        if items.is_empty() {
            continue;
        }
        let last = items.len() - 1;
        let rows = items.into_iter().enumerate().map(|(i, s)| shortcut_row(app, s, i == last, p, cx)).collect();
        col = col.child(section_card(t(loc, group.label_key()), rows, p));
    }
    if crate::visualizer::VisualizerState::AVAILABLE {
        let last = crate::visualizer::KEYS.len() - 1;
        let rows = crate::visualizer::KEYS
            .iter()
            .enumerate()
            .map(|(i, (k, l))| {
                div()
                    .w_full()
                    .px(p.px(16.0))
                    .py(p.px(10.0))
                    .when(i != last, |el| el.border_b(p.bw()).border_color(p.row_border))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(p.px(12.0))
                    .child(div().text_size(p.text(13.4)).text_color(p.ink).child(t(loc, l)))
                    .child(keycap(*k, false, p))
                    .into_any_element()
            })
            .collect();
        col = col.child(section_card(t(loc, "viz.keys_section"), rows, p));
    }
    col.into_any_element()
}

fn slot_of(s: &Shortcut) -> Option<usize> {
    s.id.strip_prefix("nav.playlist.")?.parse().ok()
}
