use super::ai_model_state::AiModelMenuTarget;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

mod rows;
mod submenu;

pub fn render_ai_model_menu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let Some(target) = app.ai_ui.model_menu.open else {
        return div().into_any_element();
    };
    let entries = app.ai_ui.model_menu.current_entries();
    let title = match target {
        AiModelMenuTarget::Cli(k) => format!("Model · {}", k.label()),
        AiModelMenuTarget::Api(prov) => format!("Model · {}", prov.label()),
    };
    let (active_model_id, active_effort, active_family): (String, Option<String>, Option<String>) =
        match target {
            AiModelMenuTarget::Cli(k) => app
                .session
                .ai
                .cli_model(k)
                .map(|m| {
                    (
                        m.model_id.clone(),
                        m.effort.clone(),
                        Some(m.display_name.clone()),
                    )
                })
                .unwrap_or_default(),
            AiModelMenuTarget::Api(_) => (app.session.ai.effective_model().to_string(), None, None),
        };

    let hovered_entry = app
        .ai_ui
        .model_menu
        .hovered_family
        .as_deref()
        .and_then(|f| entries.iter().find(|e| e.family == f))
        .filter(|e| e.efforts.len() > 1);

    let rows = rows::render_family_rows(
        app,
        p,
        cx,
        target,
        entries,
        &active_model_id,
        &active_effort,
        &active_family,
    );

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
                .child(
                    div()
                        .text_size(p.text(11.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.muted)
                        .child(title),
                )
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
                        .child(if app.ai_ui.model_menu.loading {
                            "Loading..."
                        } else {
                            "Refresh"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match target {
                                AiModelMenuTarget::Cli(k) => this.open_cli_model_menu(k, true, cx),
                                AiModelMenuTarget::Api(prov) => {
                                    this.open_api_model_menu(prov, true, cx)
                                }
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
                    el.child(
                        div()
                            .px(p.px(10.0))
                            .py(p.px(14.0))
                            .text_size(p.text(12.2))
                            .text_color(p.muted)
                            .child("Fetching real models..."),
                    )
                })
                .when_some(app.ai_ui.model_menu.error.clone(), |el, err| {
                    el.child(
                        div()
                            .px(p.px(10.0))
                            .py(p.px(10.0))
                            .text_size(p.text(12.0))
                            .text_color(p.muted)
                            .child(err),
                    )
                })
                .children(rows),
        );

    let right_submenu = hovered_entry.map(|entry| {
        submenu::render_effort_submenu(
            p,
            cx,
            target,
            entry,
            &active_model_id,
            &active_effort,
            &active_family,
        )
    });

    div()
        .id("ai-model-menu-backdrop")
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
        .child(
            div()
                .flex()
                .items_start()
                .gap(p.px(8.0))
                .child(left_panel)
                .when_some(right_submenu, |el, sub| el.child(sub)),
        )
        .into_any_element()
}
