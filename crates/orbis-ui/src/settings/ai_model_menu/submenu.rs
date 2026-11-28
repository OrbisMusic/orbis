use super::super::ai_model_state::AiModelMenuTarget;
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_mcp::ai_models::AiModelEntry;

pub(super) fn render_effort_submenu(
    p: Palette,
    cx: &mut Context<OrbisApp>,
    target: AiModelMenuTarget,
    entry: &AiModelEntry,
    active_model_id: &str,
    active_effort: &Option<String>,
    active_family: &Option<String>,
) -> AnyElement {
    let fam = entry.family.clone();
    let eff_rows: Vec<AnyElement> = entry
        .efforts
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let sel = (active_family.as_deref() == Some(entry.family.as_str())
                && active_effort.as_deref() == Some(opt.effort_id.as_str()))
                || (active_model_id == opt.model_id
                    && active_effort.as_deref() == Some(opt.effort_id.as_str()));
            let (f_c, mid, eid) = (fam.clone(), opt.model_id.clone(), opt.effort_id.clone());
            div()
                .id(("ai-mm-eff", i))
                .w_full()
                .h(p.px(34.0))
                .px(p.px(10.0))
                .rounded(p.r(8.0))
                .bg(if sel {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(
                    div()
                        .text_size(p.text(12.6))
                        .font_weight(if sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(p.ink)
                        .child(opt.label.clone()),
                )
                .when(sel, |el| {
                    el.child(icon_svg("check", 13.5 * p.m.zoom, p.accent))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let AiModelMenuTarget::Cli(k) = target {
                        this.select_cli_model_choice(
                            k,
                            f_c.clone(),
                            mid.clone(),
                            Some(eid.clone()),
                        );
                        cx.notify();
                    }
                }))
                .into_any_element()
        })
        .collect();

    div()
        .id("ai-mm-right")
        .w(p.px(184.0))
        .mt(p.px(34.0))
        .rounded(p.r(14.0))
        .bg(p.modal)
        .border(p.bw())
        .border_color(p.edge)
        .shadow_lg()
        .p(p.px(8.0))
        .flex()
        .flex_col()
        .gap(p.px(2.0))
        .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .px(p.px(10.0))
                .py(p.px(5.0))
                .text_size(p.text(11.8))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .child("Thinking effort"),
        )
        .children(eff_rows)
        .into_any_element()
}
