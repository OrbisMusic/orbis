use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};
use orbis_deck::{DeckLayout, LayoutNode, SlotKind, SplitDir};
use orbis_types::MeterTapSnapshot;

mod node;
mod slot;
mod stack_shell;
mod subpage;
mod vertical_shell;

use node::render_node;
use stack_shell::render_stack_shell;
use vertical_shell::render_vertical_shell;

/// Returns whether the active `DeckLayout` tree exposes a visible `Sidebar` slot.
pub fn layout_has_sidebar(layout: &DeckLayout) -> bool {
    let mut slots = Vec::new();
    layout.root.collect_visible_slots(&mut slots);
    slots.iter().any(|s| matches!(s, SlotKind::Sidebar))
}

/// Recursively renders the entire GPUI window shell from `DeckLayout` (`Split`, `Stack`, `Dock`, `Overlay`, `Slot`).
pub fn render_deck_window(
    app: &OrbisApp,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    meter_snap: Option<MeterTapSnapshot>,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let bundle = &app.engine_ui.deck_bundle;
    let mut slots = Vec::new();
    bundle.layout.root.collect_visible_slots(&mut slots);
    let extra_spec = meter_snap.filter(|_| !slots.iter().any(|s| matches!(s, SlotKind::Spectrum)));
    let trailing_js = bundle
        .widget_js
        .as_deref()
        .filter(|_| !slots.iter().any(|s| matches!(s, SlotKind::JsWidget(_))));

    match &bundle.layout.root {
        LayoutNode::Split {
            direction: SplitDir::Vertical,
            visible: true,
            children,
            ..
        } => render_vertical_shell(app, children, p, live_meter, extra_spec, trailing_js, cx),
        LayoutNode::Stack {
            visible: true,
            children,
            ..
        } => render_stack_shell(app, children, p, live_meter, trailing_js, cx),
        other => {
            let body = render_node(app, other, p, live_meter, cx)
                .unwrap_or_else(|| div().flex_1().bg(p.canvas).into_any_element());
            div()
                .relative()
                .flex_1()
                .min_h(p.px(0.0))
                .w_full()
                .flex()
                .flex_col()
                .child(body)
                .into_any_element()
        }
    }
}
