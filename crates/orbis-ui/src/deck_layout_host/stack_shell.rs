use super::node::render_node;
use super::subpage::render_subpage_stage;
use crate::deck_materializer::render_sandboxed_widget;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_deck::{LayoutNode, SlotKind};
use orbis_types::MeterTapSnapshot;

pub(super) fn render_stack_shell(
    app: &OrbisApp,
    children: &[LayoutNode],
    p: Palette,
    live_meter: &MeterTapSnapshot,
    trailing_js: Option<&str>,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (mut top_bars, mut stage, mut bottom_bars) = (Vec::new(), Vec::new(), Vec::new());
    for ch in children {
        if let Some(el) = render_node(app, ch, p, live_meter, cx) {
            if matches!(
                ch,
                LayoutNode::Slot {
                    slot: SlotKind::PlayerBar,
                    ..
                }
            ) {
                if stage.is_empty() && app.nav == ActiveNav::Home {
                    top_bars.push(el);
                } else {
                    bottom_bars.push(el);
                }
            } else {
                stage.push(el);
            }
        }
    }
    if let Some(js) = trailing_js {
        stage.push(render_sandboxed_widget(app, js, live_meter, p, cx));
    }
    let center = if app.nav == ActiveNav::Home {
        div()
            .id("deck-stack-stage")
            .flex_1()
            .min_h(p.px(0.0))
            .w_full()
            .bg(p.canvas)
            .px(p.px(app.layout.main_pad_x))
            .pt(p.px(52.0))
            .pb(p.px(16.0))
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(14.0))
                    .children(stage),
            )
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
        .children(top_bars)
        .child(center)
        .children(bottom_bars)
        .into_any_element()
}
