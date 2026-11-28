use super::node::render_node;
use super::subpage::render_subpage_stage;
use crate::deck_materializer::render_sandboxed_widget;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::topbar::render_topbar;
use crate::vu_spectrum_canvas::render_spectrum_canvas;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_deck::{DockSide, LayoutNode, SlotKind};
use orbis_types::MeterTapSnapshot;

pub(super) fn render_vertical_shell(
    app: &OrbisApp,
    children: &[LayoutNode],
    p: Palette,
    live_meter: &MeterTapSnapshot,
    extra_spec: Option<MeterTapSnapshot>,
    trailing_js: Option<&str>,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (mut top_b, mut left_d, mut right_d, mut centers, mut bot_b, mut overlays) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    for ch in children {
        match ch {
            LayoutNode::Dock {
                side: DockSide::Left,
                visible: true,
                ..
            } => {
                if let Some(e) = render_node(app, ch, p, live_meter, cx) {
                    left_d.push(e);
                }
            }
            LayoutNode::Dock {
                side: DockSide::Right,
                visible: true,
                ..
            } => {
                if let Some(e) = render_node(app, ch, p, live_meter, cx) {
                    right_d.push(e);
                }
            }
            LayoutNode::Dock {
                side: DockSide::Top,
                visible: true,
                ..
            } => {
                if let Some(e) = render_node(app, ch, p, live_meter, cx) {
                    top_b.push(e);
                }
            }
            LayoutNode::Dock {
                side: DockSide::Bottom,
                visible: true,
                ..
            } => {
                if let Some(e) = render_node(app, ch, p, live_meter, cx) {
                    bot_b.push(e);
                }
            }
            LayoutNode::Overlay { visible: true, .. } => {
                if let Some(e) = render_node(app, ch, p, live_meter, cx) {
                    overlays.push(e);
                }
            }
            LayoutNode::Slot {
                slot: SlotKind::PlayerBar,
                ..
            } => {
                if let Some(e) = render_node(app, ch, p, live_meter, cx) {
                    if centers.is_empty() {
                        top_b.push(e);
                    } else {
                        bot_b.push(e);
                    }
                }
            }
            node => centers.push(node),
        }
    }
    let center = if app.nav == ActiveNav::Home {
        let mut content: Vec<AnyElement> = centers
            .into_iter()
            .filter_map(|n| render_node(app, n, p, live_meter, cx))
            .collect();
        if let Some(js) = trailing_js {
            content.push(render_sandboxed_widget(app, js, live_meter, p, cx));
        }
        div()
            .id("main-scroll")
            .flex_1()
            .min_w(p.px(0.0))
            .h_full()
            .bg(p.canvas)
            .px(p.px(app.layout.main_pad_x))
            .overflow_y_scroll()
            .child(render_topbar(p, app.session.locale))
            .when_some(extra_spec, |el, snap| {
                el.child(
                    div()
                        .mb(p.px(14.0))
                        .child(render_spectrum_canvas(snap, 48, p)),
                )
            })
            .children(content)
            .into_any_element()
    } else {
        render_subpage_stage(app, p, cx)
    };
    div()
        .relative()
        .flex_1()
        .min_h(p.px(0.0))
        .w_full()
        .flex()
        .flex_col()
        .children(top_b)
        .child(
            div()
                .flex_1()
                .min_h(p.px(0.0))
                .w_full()
                .flex()
                .flex_row()
                .children(left_d)
                .child(center)
                .children(right_d),
        )
        .children(bot_b)
        .children(overlays)
        .into_any_element()
}
