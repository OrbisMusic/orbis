use super::super::ai_model_state::AiModelMenuTarget;
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use orbis_mcp::ai_models::AiModelEntry;
use orbis_mcp::ai_models::format_effort_label;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_family_rows(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
    target: AiModelMenuTarget,
    entries: &[AiModelEntry],
    active_model_id: &str,
    active_effort: &Option<String>,
    active_family: &Option<String>,
) -> Vec<AnyElement> {
    entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let is_selected = active_family.as_deref() == Some(entry.family.as_str())
                || active_model_id == entry.default_model_id
                || entry.efforts.iter().any(|o| o.model_id == active_model_id);
            let is_hovered =
                app.ai_ui.model_menu.hovered_family.as_deref() == Some(entry.family.as_str());
            let has_submenu = entry.efforts.len() > 1;
            let effort_hint = if is_selected && let Some(eff) = active_effort {
                Some(format_effort_label(eff))
            } else {
                entry.efforts.first().map(|o| o.label.clone())
            };
            let (fam_h, fam_c) = (entry.family.clone(), entry.family.clone());
            let def_id = entry
                .efforts
                .first()
                .map(|o| o.model_id.clone())
                .unwrap_or_else(|| entry.default_model_id.clone());
            let def_eff = entry.efforts.first().map(|o| o.effort_id.clone());

            div()
                .id(("ai-mm-row", i))
                .w_full()
                .min_h(p.px(34.0))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(8.0))
                .bg(if is_hovered || is_selected {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && has_submenu {
                        this.ai_ui.model_menu.hovered_family = Some(fam_h.clone());
                        cx.notify();
                    } else if *hovered
                        && !has_submenu
                        && this.ai_ui.model_menu.hovered_family.is_some()
                    {
                        this.ai_ui.model_menu.hovered_family = None;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    match target {
                        AiModelMenuTarget::Cli(k) => {
                            if has_submenu
                                && this.ai_ui.model_menu.hovered_family.as_deref()
                                    != Some(fam_c.as_str())
                            {
                                this.ai_ui.model_menu.hovered_family = Some(fam_c.clone());
                            } else {
                                this.select_cli_model_choice(
                                    k,
                                    fam_c.clone(),
                                    def_id.clone(),
                                    def_eff.clone(),
                                );
                            }
                        }
                        AiModelMenuTarget::Api(_) => this.select_api_model_choice(def_id.clone()),
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .child(
                            div()
                                .text_size(p.text(12.6))
                                .font_weight(if is_selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(p.ink)
                                .truncate()
                                .child(entry.family.clone()),
                        )
                        .when_some(effort_hint, |el, eff| {
                            el.child(
                                div()
                                    .text_size(p.text(11.4))
                                    .text_color(p.muted)
                                    .flex_shrink_0()
                                    .child(eff),
                            )
                        })
                        .when_some(entry.badge.clone(), |el, b| {
                            el.child(
                                div()
                                    .px(p.px(6.0))
                                    .py(p.px(1.0))
                                    .rounded(p.r(999.0))
                                    .border(p.bw())
                                    .border_color(p.edge)
                                    .text_size(p.text(10.0))
                                    .text_color(p.subtle)
                                    .flex_shrink_0()
                                    .child(b),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(p.px(4.0))
                        .when(is_selected, |el| {
                            el.child(icon_svg("check", 13.5 * p.m.zoom, p.accent))
                        })
                        .when(has_submenu, |el| {
                            el.child(icon_svg("chevron-right", 13.0 * p.m.zoom, p.muted))
                        }),
                )
                .into_any_element()
        })
        .collect()
}
