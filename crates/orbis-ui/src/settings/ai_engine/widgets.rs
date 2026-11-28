use super::super::ai_state::AiInputField;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

pub(super) fn pill_btn(
    id: &'static str,
    label: String,
    primary: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .h(p.px(30.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .bg(if primary {
            p.primary_btn
        } else {
            rgba(0x00000000)
        })
        .border(p.bw())
        .border_color(if primary { p.primary_btn } else { p.edge })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| {
            if primary {
                s.opacity(0.9)
            } else {
                s.bg(p.active_glass).border_color(p.accent)
            }
        })
        .text_size(p.text(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if primary { p.primary_ink } else { p.ink })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub(super) fn editable_input(
    id: &'static str,
    field: AiInputField,
    value: String,
    placeholder: String,
    active: bool,
    masked: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let shown = if value.is_empty() {
        placeholder
    } else if masked {
        "•".repeat(value.chars().count().min(28))
    } else {
        value.clone()
    };
    div()
        .id(id)
        .w(p.px(236.0))
        .h(p.px(32.0))
        .px(p.px(10.0))
        .rounded(p.r(8.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .overflow_hidden()
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(
            div()
                .text_size(p.text(12.2))
                .text_color(if value.is_empty() { p.muted } else { p.ink })
                .truncate()
                .child(shown),
        )
        .when(active, |el| {
            el.child(
                div()
                    .ml(p.px(1.5))
                    .w(p.px(1.5))
                    .h(p.px(13.0))
                    .bg(p.accent)
                    .flex_shrink_0(),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.flush_ai_config();
            this.ai_ui.active_field = Some(field);
            cx.notify();
        }))
        .into_any_element()
}
