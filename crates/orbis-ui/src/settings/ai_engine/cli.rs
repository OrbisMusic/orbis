use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgb,
};
use orbis_mcp::ai_engine::ActiveBackend;
use orbis_mcp::ai_models::format_effort_label;
use orbis_mcp::ai_runtime::build_mcp_register_command;

pub(super) fn render_cli_rows(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let z = p.m.zoom;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let loc = app.session.locale;
    let cfg = &app.session.ai;
    let active = app.ai_ui.active_backend(cfg);
    let emerald = rgb(0x34d399);
    let cli_count = app.ai_ui.clis.len();
    let cli_rows: Vec<AnyElement> = app
        .ai_ui
        .clis
        .iter()
        .enumerate()
        .map(|(i, cli)| {
            let is_active = active == ActiveBackend::Cli(cli.kind);
            let kind = cli.kind;
            let detail = if let Some(path) = cli.binary_path.as_ref() {
                let short = path.display().to_string();
                match cli.version.as_deref() {
                    Some(v) => format!("{v} · {short}"),
                    None => short,
                }
            } else {
                tf(loc, "settings.ai_cli_hint", &[("bin", kind.binary())])
            };
            let badge_txt = if is_active {
                t(loc, "settings.ai_cli_connected")
            } else if cli.installed {
                t(loc, "settings.ai_cli_detected")
            } else {
                t(loc, "settings.ai_cli_missing")
            };
            let badge_col = if is_active {
                emerald
            } else if cli.installed {
                p.accent
            } else {
                p.muted
            };
            let can_mcp = cli.installed
                && cli
                    .binary_path
                    .as_deref()
                    .and_then(|b| build_mcp_register_command(kind, b, b))
                    .is_some();
            let chosen_model_lbl = cfg
                .cli_model(kind)
                .map(|m| match m.effort.as_deref() {
                    Some(e) if !e.is_empty() => {
                        format!("{} · {}", m.display_name, format_effort_label(e))
                    }
                    _ => m.display_name.clone(),
                })
                .unwrap_or_else(|| "Model".into());
            let right_actions = div()
                .flex_shrink_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(6.0))
                .when(cli.installed, |el| {
                    el.child(
                        div()
                            .id(SharedString::from(format!("set-ai-mod-{}", kind.id())))
                            .h(p.px(28.0))
                            .max_w(p.px(190.0))
                            .px(p.px(10.0))
                            .rounded(p.r(999.0))
                            .border(p.bw())
                            .border_color(p.edge)
                            .bg(p.canvas)
                            .flex()
                            .items_center()
                            .gap(p.px(5.0))
                            .cursor_pointer()
                            .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                            .child(
                                div()
                                    .text_size(p.text(11.4))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(chosen_model_lbl),
                            )
                            .child(icon_svg("chevron-down", 12.0 * z, p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_cli_model_menu(kind, false, cx);
                                cx.notify();
                            })),
                    )
                })
                .when(can_mcp, |el| {
                    el.child(
                        div()
                            .id(SharedString::from(format!("set-ai-mcp-{}", kind.id())))
                            .h(p.px(28.0))
                            .px(p.px(10.0))
                            .rounded(p.r(999.0))
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .bg(p.badge_bg)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.border_color(p.accent))
                            .text_size(p.text(11.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child(t(loc, "settings.ai_connect_mcp"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connect_cli_mcp(kind, cx);
                                cx.notify();
                            })),
                    )
                })
                .when(is_active, |el| {
                    el.child(icon_svg("check", 16.0 * z, p.accent))
                })
                .when(cli.installed && !is_active, |el| {
                    el.child(
                        div()
                            .id(SharedString::from(format!("set-ai-use-{}", kind.id())))
                            .h(p.px(28.0))
                            .px(p.px(12.0))
                            .rounded(p.r(999.0))
                            .border(p.bw())
                            .border_color(p.edge)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                            .text_size(p.text(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .child(t(loc, "settings.ai_cli_use"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_ai_cli(kind);
                                cx.notify();
                            })),
                    )
                });
            div()
                .id(SharedString::from(format!("set-ai-cli-{}", kind.id())))
                .w_full()
                .px(p.px(16.0))
                .py(p.px(12.0))
                .when(i + 1 < cli_count, |el| {
                    el.border_b(p.bw()).border_color(p.row_border)
                })
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .opacity(if cli.installed { 1.0 } else { 0.58 })
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(180.0))
                        .flex()
                        .items_center()
                        .gap(p.px(11.0))
                        .child(
                            div()
                                .size(p.px(32.0))
                                .rounded(p.r(8.0))
                                .bg(if is_active { p.active_glass } else { p.canvas })
                                .border(p.bw())
                                .border_color(if is_active { p.accent } else { p.edge })
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(icon_svg(
                                    "terminal",
                                    15.5 * z,
                                    if is_active { p.accent } else { p.subtle },
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .gap(p.px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(p.px(8.0))
                                        .child(
                                            div()
                                                .text_size(p.text(13.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.ink)
                                                .child(kind.label()),
                                        )
                                        .child(
                                            div()
                                                .px(p.px(7.0))
                                                .py(p.px(1.5))
                                                .rounded(p.r(999.0))
                                                .bg(Rgba {
                                                    a: 0.14,
                                                    ..badge_col
                                                })
                                                .text_size(p.text(10.2))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(badge_col)
                                                .child(badge_txt),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_size(p.text(11.6))
                                        .text_color(p.muted)
                                        .truncate()
                                        .child(detail),
                                ),
                        ),
                )
                .child(right_actions)
                .into_any_element()
        })
        .collect();
    cli_rows
}
