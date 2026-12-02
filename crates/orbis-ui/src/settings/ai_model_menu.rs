use super::ai_model_state::AiModelMenuTarget;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_mcp::ai_models::format_effort_label;

pub fn render_ai_model_menu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let Some(target) = app.ai_ui.model_menu.open else {
        return div().into_any_element();
    };
    let entries = app.ai_ui.model_menu.current_entries();
    let loc = app.session.locale;
    let title = match target {
        AiModelMenuTarget::Cli(k) => format!("{} · {}", t(loc, "settings.ai_model_short"), k.label()),
        AiModelMenuTarget::Api(prov) => format!("{} · {}", t(loc, "settings.ai_model_short"), prov.label()),
    };
    let (active_model_id, active_effort, active_family): (String, Option<String>, Option<String>) = match target {
        AiModelMenuTarget::Cli(k) => {
            app.session.ai.cli_model(k).map(|m| (m.model_id.clone(), m.effort.clone(), Some(m.display_name.clone()))).unwrap_or_default()
        }
        AiModelMenuTarget::Api(_) => (app.session.ai.effective_model().to_string(), None, None),
    };

    let hovered_entry = app.ai_ui.model_menu.hovered_family.as_deref().and_then(|f| entries.iter().find(|e| e.family == f)).filter(|e| e.efforts.len() > 1);

    let rows: Vec<AnyElement> = entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let is_selected = active_family.as_deref() == Some(entry.family.as_str())
                || active_model_id == entry.default_model_id
                || entry.efforts.iter().any(|o| o.model_id == active_model_id);
            let is_hovered = app.ai_ui.model_menu.hovered_family.as_deref() == Some(entry.family.as_str());
            let has_submenu = entry.efforts.len() > 1;
            let effort_hint =
                if is_selected && let Some(ref eff) = active_effort { Some(format_effort_label(eff)) } else { entry.efforts.first().map(|o| o.label.clone()) };
            let (fam_h, fam_c) = (entry.family.clone(), entry.family.clone());
            let def_id = entry.efforts.first().map(|o| o.model_id.clone()).unwrap_or_else(|| entry.default_model_id.clone());
            let def_eff = entry.efforts.first().map(|o| o.effort_id.clone());

            div()
                .id(("ai-mm-row", i))
                .w_full()
                .min_h(p.px(34.0))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(8.0))
                .bg(if is_hovered || is_selected { p.active_glass } else { rgba(0x00000000) })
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
                    } else if *hovered && !has_submenu && this.ai_ui.model_menu.hovered_family.is_some() {
                        this.ai_ui.model_menu.hovered_family = None;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    match target {
                        AiModelMenuTarget::Cli(k) => {
                            if has_submenu && this.ai_ui.model_menu.hovered_family.as_deref() != Some(fam_c.as_str()) {
                                this.ai_ui.model_menu.hovered_family = Some(fam_c.clone());
                            } else {
                                this.select_cli_model_choice(k, fam_c.clone(), def_id.clone(), def_eff.clone());
                            }
                        }
                        AiModelMenuTarget::Api(_) => this.select_api_model_choice(def_id.clone()),
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .child(
                            div()
                                .text_size(p.text(12.6))
                                .font_weight(if is_selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                .text_color(p.ink)
                                .truncate()
                                .child(entry.family.clone()),
                        )
                        .when_some(effort_hint, |el, eff| el.child(div().text_size(p.text(11.4)).text_color(p.muted).flex_shrink_0().child(eff)))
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
                        .when(is_selected, |el| el.child(icon_svg("check", 13.5 * p.m.zoom, p.accent)))
                        .when(has_submenu, |el| el.child(icon_svg("chevron-right", 13.0 * p.m.zoom, p.muted))),
                )
                .into_any_element()
        })
        .collect();

    let left_w = (app.layout.win_w - 48.0).clamp(240.0, 340.0);
    let scroll_max_h = (app.layout.win_h - 120.0).clamp(180.0, 360.0);
    let left_panel = div()
        .id("ai-mm-left")
        .w(p.px(left_w))
        .rounded(p.r(14.0))
        .bg(p.modal)
        .border(p.bw())
        .border_color(p.edge)
        .shadow_lg()
        .p(p.px(8.0))
        .flex()
        .flex_col()
        .gap(p.px(4.0))
        .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .px(p.px(8.0))
                .py(p.px(5.0))
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.muted).child(title))
                .child(
                    div()
                        .id("ai-mm-refresh")
                        .px(p.px(7.0))
                        .py(p.px(2.0))
                        .rounded(p.r(6.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .text_size(p.text(10.8))
                        .text_color(p.subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent).text_color(p.ink))
                        .child(if app.ai_ui.model_menu.loading { t(loc, "settings.ai_models_loading") } else { t(loc, "settings.ai_models_refresh") })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match target {
                                AiModelMenuTarget::Cli(k) => this.open_cli_model_menu(k, true, cx),
                                AiModelMenuTarget::Api(prov) => this.open_api_model_menu(prov, true, cx),
                            }
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .id("ai-mm-scroll")
                .max_h(p.px(scroll_max_h))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .when(app.ai_ui.model_menu.loading && rows.is_empty(), |el| {
                    el.child(div().px(p.px(10.0)).py(p.px(14.0)).text_size(p.text(12.2)).text_color(p.muted).child(t(loc, "settings.ai_models_fetching")))
                })
                .when_some(app.ai_ui.model_menu.error.clone(), |el, err| {
                    el.child(div().px(p.px(10.0)).py(p.px(10.0)).text_size(p.text(12.0)).text_color(p.muted).child(err))
                })
                .children(rows),
        );

    let right_submenu = hovered_entry.map(|entry| {
        let fam = entry.family.clone();
        let eff_rows: Vec<AnyElement> = entry
            .efforts
            .iter()
            .enumerate()
            .map(|(i, opt)| {
                let sel = (active_family.as_deref() == Some(entry.family.as_str()) && active_effort.as_deref() == Some(opt.effort_id.as_str()))
                    || (active_model_id == opt.model_id && active_effort.as_deref() == Some(opt.effort_id.as_str()));
                let (f_c, mid, eid) = (fam.clone(), opt.model_id.clone(), opt.effort_id.clone());
                div()
                    .id(("ai-mm-eff", i))
                    .w_full()
                    .h(p.px(34.0))
                    .px(p.px(10.0))
                    .rounded(p.r(8.0))
                    .bg(if sel { p.active_glass } else { rgba(0x00000000) })
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(
                        div()
                            .text_size(p.text(12.6))
                            .font_weight(if sel { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(p.ink)
                            .child(opt.label.clone()),
                    )
                    .when(sel, |el| el.child(icon_svg("check", 13.5 * p.m.zoom, p.accent)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let AiModelMenuTarget::Cli(k) = target {
                            this.select_cli_model_choice(k, f_c.clone(), mid.clone(), Some(eid.clone()));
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
                    .child(t(loc, "settings.ai_thinking_effort")),
            )
            .children(eff_rows)
    });

    div()
        .id("ai-model-menu-backdrop")
        .occlude()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000044))
        .flex()
        .items_center()
        .justify_center()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, _, cx| {
            this.ai_ui.model_menu.close();
            cx.notify();
        }))
        .child(div().flex().items_start().gap(p.px(8.0)).child(left_panel).when_some(right_submenu, |el, sub| el.child(sub)))
        .into_any_element()
}
