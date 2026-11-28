use super::slot::render_slot;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    relative,
};
use orbis_deck::{DockSide, LayoutNode, SlotKind, SplitDir};
use orbis_types::MeterTapSnapshot;

pub(super) fn render_node(
    app: &OrbisApp,
    node: &LayoutNode,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    match node {
        LayoutNode::Slot { id, slot, visible } if *visible => {
            render_slot(app, id, slot, p, live_meter, cx)
        }
        LayoutNode::Dock {
            side,
            size_px,
            visible: true,
            child,
            ..
        } => {
            let inner = render_node(app, child, p, live_meter, cx)?;
            if matches!(
                child.as_ref(),
                LayoutNode::Slot {
                    slot: SlotKind::Sidebar,
                    ..
                }
            ) {
                return Some(inner);
            }
            let clamped_w = size_px.min((app.layout.win_w * 0.38).max(180.0));
            let box_el = match side {
                DockSide::Left | DockSide::Right => div()
                    .w(p.px(clamped_w))
                    .h_full()
                    .flex_shrink_0()
                    .child(inner),
                DockSide::Top | DockSide::Bottom => div()
                    .h(p.px(*size_px))
                    .w_full()
                    .flex_shrink_0()
                    .child(inner),
            };
            Some(box_el.into_any_element())
        }
        LayoutNode::Overlay {
            id,
            visible: true,
            child,
        } => {
            let inner = render_node(app, child, p, live_meter, cx)?;
            let max_w = (app.layout.win_w - 48.0).clamp(240.0, 360.0);
            Some(
                div()
                    .id(SharedString::from(format!("deck-ov-{id}")))
                    .absolute()
                    .bottom(p.px(96.0))
                    .right(p.px(24.0))
                    .max_w(p.px(max_w))
                    .rounded(p.r(12.0))
                    .bg(p.modal)
                    .border(p.bw())
                    .border_color(p.edge)
                    .shadow_lg()
                    .p(p.px(10.0))
                    .child(inner)
                    .into_any_element(),
            )
        }
        LayoutNode::Stack {
            visible: true,
            children,
            ..
        } => {
            let items: Vec<AnyElement> = children
                .iter()
                .filter_map(|c| render_node(app, c, p, live_meter, cx))
                .collect();
            (!items.is_empty()).then(|| {
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(14.0))
                    .children(items)
                    .into_any_element()
            })
        }
        LayoutNode::Split {
            direction,
            ratio,
            visible: true,
            children,
            ..
        } => {
            let items: Vec<AnyElement> = children
                .iter()
                .filter_map(|c| render_node(app, c, p, live_meter, cx))
                .collect();
            if items.is_empty() {
                return None;
            }
            match direction {
                SplitDir::Horizontal if items.len() == 2 && app.layout.content_w >= 680.0 => {
                    let mut it = items.into_iter();
                    let (a, b) = (it.next().unwrap(), it.next().unwrap());
                    Some(
                        div()
                            .w_full()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_row()
                            .gap(p.px(14.0))
                            .child(
                                div()
                                    .w(relative(ratio.clamp(0.15, 0.85)))
                                    .min_w(p.px(0.0))
                                    .child(a),
                            )
                            .child(div().flex_1().min_w(p.px(0.0)).child(b))
                            .into_any_element(),
                    )
                }
                SplitDir::Horizontal if app.layout.content_w >= 680.0 => Some(
                    div()
                        .w_full()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_row()
                        .gap(p.px(14.0))
                        .children(items)
                        .into_any_element(),
                ),
                SplitDir::Horizontal | SplitDir::Vertical => Some(
                    div()
                        .w_full()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(14.0))
                        .children(items)
                        .into_any_element(),
                ),
            }
        }
        _ => None,
    }
}
