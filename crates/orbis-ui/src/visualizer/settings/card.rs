use crate::assets::{icon_svg, render_spinner};
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::visualizer::presets::{self, State};
use gpui::{AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};

pub(super) fn group_card(app: &OrbisApp, p: Palette, cx: &gpui::Context<'_, OrbisApp>, spin: f32, i: usize, g: &presets::Group, st: State) -> AnyElement {
    let loc = app.session.locale;
    let name = g.name;
    let on = st != State::Absent;
    let browsing = app.visualizer.browse == Some(name);
    let badge: AnyElement = match st {
        State::Installing => render_spinner(14.0 * p.m.zoom, spin, Rgba { a: 0.25, ..p.accent }, p.accent),
        State::Installed => div()
            .size(p.px(20.0))
            .rounded(p.r(999.0))
            .bg(p.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("check", 12.0 * p.m.zoom, p.primary_ink))
            .into_any_element(),
        State::Absent => div()
            .size(p.px(20.0))
            .rounded(p.r(999.0))
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("plus", 12.0 * p.m.zoom, p.subtle))
            .into_any_element(),
    };
    div()
        .id(("set-viz-group", i))
        .flex_1()
        .min_w(p.px(200.0))
        .p(p.px(12.0))
        .rounded(p.r(12.0))
        .bg(if on { p.active_bg } else { p.canvas })
        .border(p.px(if browsing { 2.0 } else { 1.0 }))
        .border_color(if on { p.accent } else { p.edge })
        .flex()
        .flex_col()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .active(|s| s.opacity(0.8))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(9.0))
                .child(div().size(p.px(20.0)).flex().items_center().justify_center().child(badge))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(name))
                .child(div().text_size(p.text(11.2)).text_color(p.subtle).child(format!("{}.{} MB", g.tenth_mb / 10, g.tenth_mb % 10))),
        )
        .child(div().text_size(p.text(11.8)).text_color(p.muted).child(t(loc, g.desc_key)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(div().text_size(p.text(11.2)).text_color(if st == State::Installing { p.accent } else { p.subtle }).child(match st {
                    State::Installing => t(loc, "viz.installing").to_string(),
                    _ => format!("{} {}", g.count, t(loc, "viz.presets")),
                }))
                .when(st == State::Installed, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(p.px(4.0))
                            .child(
                                div()
                                    .text_size(p.text(11.2))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.accent)
                                    .child(t(loc, if browsing { "viz.hide" } else { "viz.browse" })),
                            )
                            .child(
                                div()
                                    .id(("set-viz-remove", i))
                                    .icon_tip(t(loc, "viz.remove"), p)
                                    .size(p.px(24.0))
                                    .rounded(p.r(999.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(gpui::rgba(0xef444426)))
                                    .child(icon_svg("trash-2", 12.5 * p.m.zoom, p.subtle))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        presets::remove(name);
                                        // A lock on a preset that no longer exists would leave the visualizer on its idle scene.
                                        if this.session.visualizer_locked.as_deref().is_some_and(|l| l.starts_with(&format!("{name}/"))) {
                                            this.session.visualizer_locked = None;
                                            this.persist();
                                        }
                                        if this.visualizer.browse == Some(name) {
                                            this.viz_browse(name, cx);
                                        }
                                        this.invalidate_each(Dirty::settings(), cx);
                                    })),
                            ),
                    )
                }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            match presets::state(name) {
                State::Installed => this.viz_browse(name, cx),
                State::Absent => {
                    if presets::add(name) {
                        cx.spawn(async move |this, cx| {
                            cx.background_executor().spawn(async { presets::run_pending() }).await;
                            let _ = this.update(cx, |app, cx| app.invalidate_each(Dirty::settings(), cx));
                        })
                        .detach();
                    }
                }
                State::Installing => {}
            }
            this.invalidate_each(Dirty::settings(), cx);
        }))
        .into_any_element()
}
