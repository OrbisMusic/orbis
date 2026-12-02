use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_spectrum_canvas};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, rgb};
use orbis_deck::VirtualNode;
use orbis_types::{LocaleId, MeterTapSnapshot};

const MAX_RENDER_DEPTH: usize = 16;
const MAX_RENDER_NODES: usize = 128;

/// Materializes a QuickJS `VirtualNode` tree directly into 100% native 120Hz GPUI elements (zero WebView).
pub fn materialize_virtual_node(
    node: &VirtualNode,
    path: &str,
    snap: &MeterTapSnapshot,
    p: Palette,
    loc: LocaleId,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let mut budget = MAX_RENDER_NODES;
    materialize_inner(node, path, 0, &mut budget, snap, p, loc, cx)
}

#[allow(clippy::too_many_arguments)]
fn materialize_inner(
    node: &VirtualNode,
    path: &str,
    depth: usize,
    budget: &mut usize,
    snap: &MeterTapSnapshot,
    p: Palette,
    loc: LocaleId,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    if depth > MAX_RENDER_DEPTH || *budget == 0 {
        return div().into_any_element();
    }
    *budget -= 1;
    match node {
        VirtualNode::Flex { direction, gap, children } => {
            let g = if gap.is_finite() { gap.clamp(0.0, 48.0) } else { 8.0 };
            let mut el = div().flex().gap(p.px(g));
            el = if direction.eq_ignore_ascii_case("row") { el.flex_row().items_center() } else { el.flex_col() };
            for (i, child) in children.iter().enumerate() {
                if *budget == 0 {
                    break;
                }
                el = el.child(materialize_inner(child, &format!("{path}-{i}"), depth + 1, budget, snap, p, loc, cx));
            }
            el.into_any_element()
        }
        VirtualNode::Text { value, size, accent } => {
            let sz = if size.is_finite() { size.clamp(9.0, 36.0) } else { 13.0 };
            div().text_size(p.text(sz)).text_color(if *accent { p.accent } else { p.ink }).child(value.clone()).into_any_element()
        }
        VirtualNode::VirtualList { items, row_height } => {
            let h = if row_height.is_finite() { row_height.clamp(20.0, 64.0) } else { 28.0 };
            div()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .children(items.iter().take(24).map(|item| {
                    div()
                        .h(p.px(h))
                        .px(p.px(8.0))
                        .rounded(p.r(6.0))
                        .bg(p.canvas)
                        .flex()
                        .items_center()
                        .text_size(p.text(12.5))
                        .text_color(p.ink)
                        .child(item.clone())
                }))
                .into_any_element()
        }
        VirtualNode::Slider { label, value, min, max, command } => {
            let span = (max - min).abs().max(1e-3);
            let raw = (value - min) / span;
            let frac = if raw.is_finite() { raw.clamp(0.0, 1.0) } else { 0.0 };
            let cmd = command.clone();
            div()
                .id(SharedString::from(format!("deck-sl-{path}")))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .child(div().text_size(p.text(12.0)).text_color(p.subtle).child(label.clone()))
                .child(
                    div().flex_1().h(p.px(6.0)).rounded(p.r(999.0)).bg(p.canvas).child(div().h_full().w(gpui::relative(frac)).rounded(p.r(999.0)).bg(p.accent)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_widget_command(&cmd, cx);
                    this.invalidate(crate::region_views::Dirty::All, cx);
                }))
                .into_any_element()
        }
        VirtualNode::RotaryKnob { label, value, unit, command } => {
            let cmd = command.clone();
            let v = if value.is_finite() { *value } else { 0.0 };
            div()
                .id(SharedString::from(format!("deck-knob-{path}")))
                .px(p.px(12.0))
                .py(p.px(8.0))
                .rounded(p.r(10.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .items_center()
                .gap(p.px(3.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(div().text_size(p.text(10.5)).text_color(p.muted).child(label.clone()))
                .child(div().text_size(p.text(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(format!("{v:.1}{unit}")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_widget_command(&cmd, cx);
                    this.invalidate(crate::region_views::Dirty::All, cx);
                }))
                .into_any_element()
        }
        VirtualNode::VuMeter { label } => render_analog_vu_card(if label.is_empty() { "VU METER" } else { label }, snap, p, loc),
        VirtualNode::SpectrumBar { bins } => render_spectrum_canvas(snap.clone(), usize::from((*bins).clamp(4, 64)), p),
        VirtualNode::ActionButton { label, command } => {
            let cmd = command.clone();
            div()
                .id(SharedString::from(format!("deck-btn-{path}")))
                .h(p.px(30.0))
                .px(p.px(13.0))
                .rounded(p.r(999.0))
                .bg(p.active_bg)
                .border(p.bw())
                .border_color(p.accent)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(p.text(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent)
                .child(label.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_widget_command(&cmd, cx);
                    this.invalidate(crate::region_views::Dirty::All, cx);
                }))
                .into_any_element()
        }
        VirtualNode::ErrorCard { title, detail } => div()
            .p(p.px(10.0))
            .rounded(p.r(8.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(rgb(0xf87171))
            .flex()
            .flex_col()
            .gap(p.px(4.0))
            .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf87171)).child(title.clone()))
            .child(div().text_size(p.text(11.4)).text_color(p.muted).child(detail.clone()))
            .into_any_element(),
    }
}
