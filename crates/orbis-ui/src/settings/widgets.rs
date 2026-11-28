use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};

pub(crate) fn section_card(title: &str, rows: Vec<AnyElement>, p: Palette) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .child(
            div()
                .px(p.px(2.0))
                .text_size(p.text(11.2))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(title.to_string()),
        )
        .child(
            div()
                .w_full()
                .rounded(p.r(14.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .overflow_hidden()
                .flex()
                .flex_col()
                .children(rows),
        )
        .into_any_element()
}

pub(crate) fn setting_row(
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    control: AnyElement,
    is_last: bool,
    p: Palette,
) -> AnyElement {
    div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(13.0))
        .when(!is_last, |el| {
            el.border_b(p.bw()).border_color(p.row_border)
        })
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(180.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(p.text(13.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(title.into()),
                )
                .child(
                    div()
                        .mt(p.px(2.0))
                        .text_size(p.text(12.0))
                        .text_color(p.muted)
                        .child(desc.into()),
                ),
        )
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}

pub(crate) fn toggle_switch(
    id: impl Into<SharedString>,
    on: bool,
    p: Palette,
    on_toggle: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id.into())
        .w(p.px(40.0))
        .h(p.px(22.0))
        .p(p.px(3.0))
        .rounded(p.r(999.0))
        .bg(if on { p.accent } else { p.edge })
        .flex()
        .items_center()
        .when(on, |el| el.justify_end())
        .cursor_pointer()
        .child(div().size(p.px(16.0)).rounded(p.r(999.0)).bg(if on {
            p.primary_ink
        } else {
            p.subtle
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_toggle(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub(crate) fn segment_group(items: Vec<AnyElement>, p: Palette) -> AnyElement {
    div()
        .p(p.px(3.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(3.0))
        .children(items)
        .into_any_element()
}

pub(crate) fn segment_btn(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id.into())
        .h(p.px(28.0))
        .px(p.px(11.0))
        .rounded(p.r(7.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if active {
            p.active_bg
        } else {
            rgba(0x00000000)
        })
        .text_color(if active { p.accent } else { p.subtle })
        .hover(|s| s.text_color(p.ink))
        .text_size(p.text(12.2))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .child(label.into())
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this, cx);
            cx.notify();
        }))
        .into_any_element()
}
