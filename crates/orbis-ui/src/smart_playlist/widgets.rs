use super::{Focus, SmartEditor};
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder,
};
use std::rc::Rc;

pub(super) type Pick = Rc<dyn Fn(&mut SmartEditor)>;

pub(super) fn edit(
    f: impl Fn(&mut SmartEditor) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        if let Some(ed) = this.smart_editor_mut() {
            f(ed);
        }
        this.invalidate(crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), cx);
    })
}

/// Dropdown: the trigger shows `label`, clicking it lists `opts` (label, selected, apply).
pub(super) fn select(
    id: String,
    label: &'static str,
    w: Option<f32>,
    opts: Vec<(&'static str, bool, Pick)>,
    ed: &SmartEditor,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let open = ed.open_select.as_deref() == Some(id.as_str());
    let toggle_id = id.clone();
    let trigger = div()
        .id(SharedString::from(id.clone()))
        .h(p.px(32.0))
        .px(p.px(10.0))
        .rounded(p.r(7.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if open { p.accent } else { p.edge })
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label))
        .child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
        .on_click(edit(move |ed| ed.open_select = (ed.open_select.as_deref() != Some(toggle_id.as_str())).then(|| toggle_id.clone()), cx));
    let wrap = div().relative().min_w(p.px(0.0)).when_some(w, |el, w| el.w(p.px(w)).flex_shrink_0()).when(w.is_none(), |el| el.flex_1());
    wrap.child(trigger)
        .when(open, |el| {
            let items = opts
                .into_iter()
                .enumerate()
                .map(|(i, (lbl, on, pick))| {
                    let close = Rc::new(move |ed: &mut SmartEditor| {
                        pick(ed);
                        ed.open_select = None;
                    });
                    div()
                        .id(SharedString::from(format!("{id}-opt-{i}")))
                        .w_full()
                        .px(p.px(10.0))
                        .py(p.px(7.0))
                        .rounded(p.r(7.0))
                        .flex()
                        .items_center()
                        .gap(p.px(9.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(div().size(p.px(14.0)).flex_shrink_0().when(on, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent))))
                        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(if on { p.accent } else { p.ink }).truncate().child(lbl))
                        .on_click(edit(move |ed| close(ed), cx))
                })
                .collect::<Vec<_>>();
            let card = crate::popover_menu::plain_menu_card(SharedString::from(format!("{id}-menu")), p, cx).w(p.px(220.0)).children(items);
            el.child(crate::popover_menu::anchored_menu(32.0, card, p))
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn input(
    id: String,
    value: &str,
    placeholder: &str,
    active: bool,
    focus: Focus,
    h: f32,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .h(p.px(h))
        .px(p.px(10.0))
        .rounded(p.r(7.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .overflow_hidden()
        .cursor_text()
        .text_size(p.text(12.8))
        .child(crate::text_field::field_text(value, placeholder, active, 15.0, p))
        .on_click(edit(move |ed| ed.focus = focus.clone(), cx))
}

pub(super) fn link(
    id: String,
    ico: &'static str,
    label: &'static str,
    p: Palette,
    f: impl Fn(&mut SmartEditor) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .text_size(p.text(12.0))
        .text_color(p.subtle)
        .hover(|s| s.text_color(p.ink))
        .child(icon_svg(ico, 12.0 * p.m.zoom, p.subtle))
        .child(label)
        .on_click(edit(f, cx))
        .into_any_element()
}

pub(super) fn x_btn(id: String, p: Palette, f: impl Fn(&mut SmartEditor) + 'static, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .size(p.px(26.0))
        .flex_shrink_0()
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg("x", 13.0 * p.m.zoom, p.subtle))
        .on_click(edit(f, cx))
        .into_any_element()
}

pub(super) fn section_label(text: &'static str, p: Palette) -> Div {
    div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(text.to_uppercase())
}

pub(super) fn divider(p: Palette) -> Div {
    div().h(p.px(1.0)).w_full().bg(p.edge)
}
