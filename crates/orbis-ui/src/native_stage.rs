//! Native `stage` slot: the active nav router (Home deck + library pages).

use crate::deck_materializer::render_deck_stage_widgets;
use crate::hero::render_hero;
use crate::shelf::render_shelf;
use crate::state::{ActiveNav, OrbisApp};
use crate::subpage_stage::render_subpage_stage;
use crate::theme::Palette;
use crate::topbar::render_topbar;
use crate::track_list::render_up_next;
use crate::vu_spectrum_canvas::render_spectrum_canvas;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_deck::SlotKind;
use orbis_types::MeterTapSnapshot;

/// Renders the stage for the current `app.nav`.
pub fn render_stage(
    app: &OrbisApp,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let nav = app.nav.clone();
    render_page(app, &nav, p, live_meter, cx)
}

/// Renders one nav page; used by `stage` and by the per-page native slots.
pub fn render_page(
    app: &OrbisApp,
    nav: &ActiveNav,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    match nav {
        ActiveNav::Home => render_home(app, p, live_meter, cx),
        _ => render_subpage_stage(app, nav, p, cx),
    }
}

fn render_home(
    app: &OrbisApp,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let slots = app.session.slots;
    let mut legacy = Vec::new();
    app.engine_ui
        .deck_bundle
        .layout
        .root
        .collect_visible_slots(&mut legacy);
    let extra_spec =
        (slots.show_vu_strip && !legacy.contains(&SlotKind::Spectrum)).then(|| live_meter.clone());
    let mut stack = Vec::new();
    if slots.show_hero {
        stack.push(render_hero(app, p, cx));
    }
    if slots.show_shelf {
        stack.push(render_shelf(app, p, cx));
    }
    if slots.show_up_next {
        stack.push(render_up_next(app, p, cx));
    }
    stack.extend(crate::home_modules::render_home_modules(app, p, cx));
    div()
        .id("main-scroll")
        .flex_1()
        .min_w(p.px(0.0))
        .h_full()
        .bg(p.canvas)
        .px(p.px(app.layout.main_pad_x))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(render_topbar(p, app.session.locale))
        .when_some(extra_spec, |el, snap| {
            el.child(
                div()
                    .mb(p.px(14.0))
                    .child(render_spectrum_canvas(snap, 48, p)),
            )
        })
        .children(render_deck_stage_widgets(app, live_meter, p, cx))
        .child(
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(p.px(14.0))
                .children(stack.into_iter().map(|el| div().w_full().flex_shrink_0().child(el))),
        )
        .into_any_element()
}
