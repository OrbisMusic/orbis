use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_spectrum_canvas};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, rgb,
};
use orbis_deck::VirtualNode;
use orbis_types::MeterTapSnapshot;

/// Materializes sandboxed QuickJS `VirtualNode` trees directly into 100% native GPUI Metal elements (zero WebView).
pub fn materialize_virtual_node(
    node: &VirtualNode,
    meter: &MeterTapSnapshot,
    p: Palette,
    id_prefix: &str,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    match node {
        VirtualNode::Flex { direction, gap, children } => {
            let mut el = div().flex().gap(px(gap.clamp(0.0, 48.0)));
            el = if direction.eq_ignore_ascii_case("row") { el.flex_row().items_center() } else { el.flex_col() };
            let rendered: Vec<AnyElement> = children
                .iter()
                .enumerate()
                .map(|(i, c)| materialize_virtual_node(c, meter, p, &format!("{id_prefix}-{i}"), cx))
                .collect();
            el.children(rendered).into_any_element()
        }
        VirtualNode::Text { value, size, accent } => div()
            .text_size(px(size.clamp(9.0, 42.0)))
            .text_color(if *accent { p.accent } else { p.ink })
            .child(value.clone())
            .into_any_element(),
        VirtualNode::VirtualList { items, row_height } => {
            let h = row_height.clamp(22.0, 64.0);
            let rows = items.iter().take(25).map(|item| {
                div()
                    .h(px(h)).px(px(10.0)).border_b_1().border_color(p.edge)
                    .flex().items_center().text_size(px(12.6)).text_color(p.ink)
                    .child(item.clone())
            });
            div().w_full().rounded(px(10.0)).bg(p.card).border_1().border_color(p.edge).flex().flex_col().children(rows).into_any_element()
        }
        VirtualNode::Slider { label, value, min, max, .. } => {
            let frac = ((*value - *min) / (*max - *min).max(1e-4)).clamp(0.0, 1.0);
            div()
                .w_full().flex().flex_col().gap(px(4.0))
                .child(div().flex().justify_between().text_size(px(11.6)).text_color(p.subtle).child(label.clone()).child(format!("{value:.1}")))
                .child(div().w_full().h(px(6.0)).rounded(px(999.0)).bg(p.edge).child(div().h_full().w(gpui::relative(frac)).rounded(px(999.0)).bg(p.accent)))
                .into_any_element()
        }
        VirtualNode::RotaryKnob { label, value, unit, .. } => div()
            .px(px(12.0)).py(px(8.0)).rounded(px(10.0)).bg(p.card).border_1().border_color(p.edge)
            .flex().flex_col().items_center().gap(px(2.0))
            .child(div().text_size(px(10.5)).text_color(p.muted).child(label.clone()))
            .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(format!("{value:.1}{unit}")))
            .into_any_element(),
        VirtualNode::VuMeter { label } => {
            let lbl = if label.is_empty() { "VU METER" } else { label.as_str() };
            render_analog_vu_card(lbl, meter, p)
        }
        VirtualNode::SpectrumBar { bins } => render_spectrum_canvas(meter.clone(), usize::from(*bins), p),
        VirtualNode::ActionButton { label, command } => {
            let cmd_copy = command.clone();
            div()
                .id(SharedString::from(format!("vbtn-{id_prefix}")))
                .h(px(32.0)).px(px(14.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().justify_center().cursor_pointer()
                .text_size(px(12.4)).font_weight(FontWeight::SEMIBOLD)
                .child(label.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_slash_or_action(&cmd_copy, cx);
                    cx.notify();
                }))
                .into_any_element()
        }
        VirtualNode::ErrorCard { title, detail } => div()
            .w_full().p(px(12.0)).rounded(px(10.0)).bg(p.card).border_1().border_color(rgb(0xf87171))
            .flex().flex_col().gap(px(4.0))
            .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf87171)).child(title.clone()))
            .child(div().text_size(px(11.5)).text_color(p.muted).child(detail.clone()))
            .into_any_element(),
    }
}
