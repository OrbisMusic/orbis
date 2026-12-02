use super::card::group_card;
use crate::assets::{icon_svg, render_spinner};
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::visualizer::VisualizerState;
use crate::visualizer::browser::render_browser;
use crate::visualizer::presets::{self, State};
use gpui::{AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};

pub(super) fn library(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<'_, OrbisApp>, spin: f32) -> AnyElement {
    let loc = app.session.locale;
    let states: Vec<State> = presets::GROUPS.iter().map(|g| presets::state(g.name)).collect();
    let (n_on, mb_on) = presets::GROUPS
        .iter()
        .zip(&states)
        .filter(|(_, s)| **s == State::Installed)
        .fold((0_u32, 0_u32), |(n, mb), (g, _)| (n + u32::from(g.count), mb + u32::from(g.tenth_mb)));
    let busy = presets::busy();
    let error = presets::last_error();
    let cards = presets::GROUPS.iter().zip(states).enumerate().map(|(i, (g, st))| group_card(app, p, cx, spin, i, g, st));

    let summary = format!("{} {} · {}.{} MB", n_on, t(loc, "viz.presets"), mb_on / 10, mb_on % 10);
    div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "viz.library")))
                        .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "viz.library_desc"))),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .h(p.px(28.0))
                        .px(p.px(11.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .when(busy, |el| el.child(render_spinner(11.0 * p.m.zoom, spin, Rgba { a: 0.25, ..p.accent }, p.accent)))
                        .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(summary)),
                ),
        )
        .when_some(error, |el, e| {
            el.child(
                div()
                    .px(p.px(10.0))
                    .py(p.px(8.0))
                    .rounded(p.r(9.0))
                    .bg(gpui::rgba(0xef44441f))
                    .border(p.bw())
                    .border_color(gpui::rgba(0xef444466))
                    .text_size(p.text(11.8))
                    .text_color(gpui::rgba(0xf87171ff))
                    .child(format!("{} {e}", t(loc, "viz.error"))),
            )
        })
        .child(
            div().flex().child(
                div()
                    .id("set-viz-favs")
                    .h(p.px(30.0))
                    .px(p.px(12.0))
                    .rounded(p.r(999.0))
                    .flex_shrink_0()
                    .bg(if app.visualizer.browse == Some(VisualizerState::FAVORITES) { p.active_bg } else { p.canvas })
                    .border(p.bw())
                    .border_color(if app.visualizer.browse == Some(VisualizerState::FAVORITES) { p.accent } else { p.edge })
                    .flex()
                    .items_center()
                    .gap(p.px(7.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("heart-fill", 12.5 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(format!(
                        "{} ({})",
                        t(loc, "viz.favorites"),
                        app.session.visualizer_favorites.len()
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viz_browse(VisualizerState::FAVORITES, cx);
                        this.invalidate_each(Dirty::settings(), cx);
                    })),
            ),
        )
        .child(div().flex().flex_wrap().gap(p.px(10.0)).children(cards))
        .children(render_browser(app, p, cx))
        .child(div().text_size(p.text(11.2)).text_color(p.subtle).child(t(loc, "viz.footnote")))
        .into_any_element()
}
