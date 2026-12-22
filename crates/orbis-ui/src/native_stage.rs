//! Native `stage` slot: the active nav router (Home deck + library pages).

use crate::deck_materializer::render_deck_stage_widgets;
use crate::hero::render_hero;
use crate::shelf::render_shelf;
use crate::state::{ActiveNav, OrbisApp};
use crate::subpage_stage::render_subpage_stage;
use crate::theme::Palette;
use crate::topbar::render_topbar;
use crate::track_list::render_up_next;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::MeterTapSnapshot;

/// Renders the stage for the current `app.nav`.
pub fn render_stage(app: &OrbisApp, p: Palette, live_meter: &MeterTapSnapshot, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let nav = app.nav.clone();
    render_page(app, &nav, p, live_meter, cx)
}

/// Renders one nav page; used by `stage` and by the per-page native slots.
pub fn render_page(app: &OrbisApp, nav: &ActiveNav, p: Palette, live_meter: &MeterTapSnapshot, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    match nav {
        ActiveNav::Home => render_home(app, p, live_meter, cx),
        _ => render_subpage_stage(app, nav, p, cx),
    }
}

fn render_home(app: &OrbisApp, p: Palette, live_meter: &MeterTapSnapshot, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let slots = app.session.slots;
    let title_on_hero = app.hero_behind_title();
    let mut stack = Vec::new();
    if slots.show_hero {
        stack.push(if app.pages.shelf.is_empty() {
            crate::home_empty::render_welcome(app, p, cx)
        } else {
            div().mx(p.px(-app.layout.main_pad_x)).child(render_hero(app, title_on_hero, p, cx)).into_any_element()
        });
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
        .when(app.nav == ActiveNav::Home, |el| el.track_scroll(&app.nav_history.current_scroll()))
        .flex()
        .flex_col()
        .when(!title_on_hero, |el| el.child(render_topbar(p, app.session.locale)))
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
