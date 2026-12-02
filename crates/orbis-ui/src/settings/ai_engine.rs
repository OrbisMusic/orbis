mod api;
mod cli;
mod status;

use super::ai_state::AiInputField;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};

pub(super) fn pill_btn(
    id: impl Into<gpui::ElementId>,
    label: String,
    primary: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<'_, OrbisApp>) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .h(p.px(30.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .bg(if primary { p.primary_btn } else { rgba(0x00000000) })
        .border(p.bw())
        .border_color(if primary { p.primary_btn } else { p.edge })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| if primary { s.opacity(0.9) } else { s.bg(p.active_glass).border_color(p.accent) })
        .text_size(p.text(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if primary { p.primary_ink } else { p.ink })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this, cx);
            this.invalidate_each(crate::region_views::Dirty::settings(), cx);
            this.invalidate(crate::region_views::Dirty::Toast, cx);
        }))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)] // GPUI render fn: view state passed explicitly
pub(super) fn editable_input(
    id: &'static str,
    field: AiInputField,
    value: String,
    placeholder: String,
    active: bool,
    masked: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let shown = if masked { "•".repeat(value.chars().count().min(28)) } else { value.clone() };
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
        // Masked: dots don't map to the key's byte offsets, so show them with a plain end caret (editing still works).
        .child(crate::text_field::field_text(&shown, &placeholder, active && (!masked || value.is_empty()), 13.0, p).text_size(p.text(12.2)))
        .when(active && masked && !value.is_empty(), |el| el.child(div().ml(p.px(1.0)).w(p.px(1.5)).h(p.px(13.0)).bg(p.accent).flex_shrink_0()))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.flush_ai_config();
            this.ai_ui.active_field = Some(field);
            this.invalidate_each(Dirty::settings(), cx);
        }))
        .into_any_element()
}

pub fn render_ai_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let active = app.ai_ui.active_backend(&app.session.ai);
    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(status::render_status_card(app, &active, p, cx))
        .child(cli::render_cli_card(app, &active, p, cx))
        .child(api::render_api_card(app, p, cx))
        .into_any_element()
}
