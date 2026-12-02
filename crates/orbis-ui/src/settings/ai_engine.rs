use super::ai_state::AiInputField;
use super::{section_card, segment_btn, segment_group, setting_row};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgb, rgba,
};
use orbis_mcp::ai_engine::{ActiveBackend, ApiKeySource};
use orbis_mcp::ai_models::format_effort_label;
use orbis_mcp::ai_runtime::build_mcp_register_command;
use orbis_types::{AiApiProvider, AiEngineMode};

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
            cx.notify();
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
    cx: &mut Context<OrbisApp>,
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
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_ai_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cfg = &app.session.ai;
    let active = app.ai_ui.active_backend(cfg);
    let emerald = rgb(0x34d399);
    let amber = rgb(0xf59e0b);

    let (dot_col, status_title, status_sub) = match active {
        ActiveBackend::Cli(kind) => {
            let ver = app.ai_ui.clis.iter().find(|c| c.kind == kind).and_then(|c| c.version.clone()).unwrap_or_else(|| kind.binary().into());
            let mod_suf = cfg
                .cli_model(kind)
                .map(|m| match m.effort.as_deref() {
                    Some(e) if !e.is_empty() => format!(" · {} ({})", m.display_name, format_effort_label(e)),
                    _ => format!(" · {}", m.display_name),
                })
                .unwrap_or_default();
            (emerald, tf(loc, "settings.ai_connected_cli", &[("name", kind.label())]), format!("{} · {ver}{mod_suf}", t(loc, "settings.ai_mode_cli")))
        }
        ActiveBackend::Api(prov) => (
            emerald,
            tf(loc, "settings.ai_connected_api", &[("name", prov.label())]),
            format!("{} · {}", t(loc, "settings.ai_mode_api"), cfg.effective_model()),
        ),
        ActiveBackend::Offline => {
            (if app.ai_ui.scanning { amber } else { p.muted }, t(loc, "settings.ai_offline").to_string(), t(loc, "settings.ai_offline_desc").to_string())
        }
    };

    let test_note = app.ai_ui.last_test.as_ref().map(|r| match r {
        Ok(m) => (emerald, m.clone()),
        Err(e) => (rgb(0xf87171), e.clone()),
    });

    let status_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(200.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .child(
                    div()
                        .size(p.px(36.0))
                        .rounded(p.r(10.0))
                        .bg(Rgba { a: 0.14, ..p.accent })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg("sparkles", 18.0 * p.m.zoom, p.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(7.0))
                                .child(div().size(p.px(8.0)).rounded(p.r(999.0)).bg(dot_col).flex_shrink_0())
                                .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(status_title))
                                .when(app.remote_bridge.uds_active(), |el| {
                                    el.child(
                                        div()
                                            .px(p.px(6.5))
                                            .py(p.px(1.5))
                                            .rounded(p.r(999.0))
                                            .bg(Rgba { a: 0.14, ..emerald })
                                            .text_size(p.text(10.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(emerald)
                                            .child(t(loc, "settings.ai_mcp_live")),
                                    )
                                }),
                        )
                        .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(status_sub))
                        .when_some(test_note, |el, (col, msg)| el.child(div().mt(p.px(2.0)).text_size(p.text(11.4)).text_color(col).truncate().child(msg))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(pill_btn(
                    "set-ai-rescan",
                    t(loc, if app.ai_ui.scanning { "settings.ai_scanning" } else { "settings.ai_rescan" }).into(),
                    false,
                    p,
                    |a, cx| a.scan_ai_engines(true, cx),
                    cx,
                ))
                .child(pill_btn(
                    "set-ai-test",
                    t(loc, if app.ai_ui.testing { "settings.ai_testing" } else { "settings.ai_test" }).into(),
                    true,
                    p,
                    |a, cx| a.test_ai_connection(cx),
                    cx,
                )),
        )
        .into_any_element();

    let mode_ctrl = segment_group(
        vec![
            segment_btn(
                "set-ai-m-auto",
                t(loc, "settings.ai_mode_auto"),
                cfg.mode == AiEngineMode::Auto,
                p,
                |a, _| {
                    a.session.ai.mode = AiEngineMode::Auto;
                    a.ai_ui.last_test = None;
                    a.persist();
                },
                cx,
            ),
            segment_btn(
                "set-ai-m-cli",
                t(loc, "settings.ai_mode_cli"),
                cfg.mode == AiEngineMode::Cli,
                p,
                |a, _| {
                    a.session.ai.mode = AiEngineMode::Cli;
                    a.ai_ui.last_test = None;
                    a.persist();
                },
                cx,
            ),
            segment_btn(
                "set-ai-m-api",
                t(loc, "settings.ai_mode_api"),
                cfg.mode == AiEngineMode::Api,
                p,
                |a, _| {
                    a.session.ai.mode = AiEngineMode::Api;
                    a.ai_ui.last_test = None;
                    a.persist();
                },
                cx,
            ),
        ],
        p,
    );

    let status_card = section_card(
        t(loc, "settings.sec.ai_status"),
        vec![status_row, setting_row(t(loc, "settings.ai_mode"), t(loc, "settings.ai_mode_desc"), mode_ctrl, true, p)],
        p,
    );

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
            let can_mcp = cli.installed && cli.binary_path.as_deref().and_then(|b| build_mcp_register_command(kind, b, b)).is_some();
            let chosen_model_lbl = cfg
                .cli_model(kind)
                .map(|m| match m.effort.as_deref() {
                    Some(e) if !e.is_empty() => format!("{} · {}", m.display_name, format_effort_label(e)),
                    _ => m.display_name.clone(),
                })
                .unwrap_or_else(|| t(loc, "settings.ai_model_short").into());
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
                            .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(chosen_model_lbl))
                            .child(icon_svg("chevron-down", 12.0 * p.m.zoom, p.muted))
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
                .when(is_active, |el| el.child(icon_svg("check", 16.0 * p.m.zoom, p.accent)))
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
                .when(i + 1 < cli_count, |el| el.border_b(p.bw()).border_color(p.row_border))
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
                                .child(icon_svg("terminal", 15.5 * p.m.zoom, if is_active { p.accent } else { p.subtle })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(p.px(0.0))
                                .flex()
                                .flex_col()
                                .gap(p.px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(p.px(8.0))
                                        .child(div().text_size(p.text(13.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(kind.label()))
                                        .child(
                                            div()
                                                .px(p.px(7.0))
                                                .py(p.px(1.5))
                                                .rounded(p.r(999.0))
                                                .bg(Rgba { a: 0.14, ..badge_col })
                                                .text_size(p.text(10.2))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(badge_col)
                                                .child(badge_txt),
                                        ),
                                )
                                .child(div().text_size(p.text(11.6)).text_color(p.muted).truncate().child(detail)),
                        ),
                )
                .child(right_actions)
                .into_any_element()
        })
        .collect();

    let prov_chips: Vec<AnyElement> = AiApiProvider::ALL
        .into_iter()
        .map(|prov| {
            let sel = cfg.api_provider == prov;
            let has_key = app.ai_ui.key_source(prov).is_configured();
            div()
                .id(SharedString::from(format!("set-ai-prov-{}", prov.id())))
                .h(p.px(34.0))
                .px(p.px(12.0))
                .rounded(p.r(9.0))
                .bg(if sel { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if sel { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .when(has_key, |el| el.child(div().size(p.px(6.5)).rounded(p.r(999.0)).bg(emerald)))
                .child(
                    div()
                        .text_size(p.text(12.2))
                        .font_weight(if sel { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if sel { p.ink } else { p.subtle })
                        .child(prov.label()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.session.ai.api_provider != prov {
                        this.session.ai.api_provider = prov;
                        this.session.ai.api_endpoint.clear();
                        this.session.ai.api_model.clear();
                        this.ai_ui.key_draft.clear();
                        this.ai_ui.config_dirty = false;
                        this.ai_ui.last_test = None;
                        this.persist();
                    }
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let prov_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(13.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "settings.ai_provider")))
                .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "settings.ai_provider_desc"))),
        )
        .child(div().flex().flex_wrap().gap(p.px(8.0)).children(prov_chips))
        .into_any_element();

    let key_src = app.ai_ui.key_source(cfg.api_provider);
    let key_badge_txt = match key_src {
        ApiKeySource::Keychain { masked } => tf(loc, "settings.ai_key_saved", &[("mask", masked)]),
        ApiKeySource::Env { var, masked } => tf(loc, "settings.ai_key_env", &[("var", var), ("mask", masked)]),
        ApiKeySource::Missing => t(loc, "settings.ai_key_missing").to_string(),
    };
    let key_controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(6.0))
        .child(editable_input(
            "set-ai-key-input",
            AiInputField::ApiKey,
            app.ai_ui.key_draft.clone(),
            t(loc, "settings.ai_api_key_placeholder").into(),
            app.ai_ui.active_field == Some(AiInputField::ApiKey),
            true,
            p,
            cx,
        ))
        .child(pill_btn(
            "set-ai-key-paste",
            t(loc, "settings.ai_paste").into(),
            false,
            p,
            |a, cx| {
                a.ai_ui.active_field = Some(AiInputField::ApiKey);
                a.paste_into_ai_field(AiInputField::ApiKey, cx);
            },
            cx,
        ))
        .child(pill_btn("set-ai-key-save", t(loc, "settings.ai_save").into(), true, p, |a, cx| a.save_ai_api_key(cx), cx))
        .when(matches!(key_src, ApiKeySource::Keychain { .. }), |el| {
            el.child(pill_btn("set-ai-key-clear", t(loc, "settings.ai_clear").into(), false, p, |a, cx| a.clear_ai_api_key(cx), cx))
        })
        .into_any_element();

    let key_row = setting_row(format!("{} · {key_badge_txt}", t(loc, "settings.ai_api_key")), t(loc, "settings.ai_api_key_desc"), key_controls, false, p);
    let ep_ctrl = if cfg.api_provider == AiApiProvider::Custom {
        editable_input(
            "set-ai-ep-input",
            AiInputField::Endpoint,
            cfg.api_endpoint.clone(),
            cfg.api_provider.default_endpoint().into(),
            app.ai_ui.active_field == Some(AiInputField::Endpoint),
            false,
            p,
            cx,
        )
    } else {
        div()
            .w(p.px(236.0))
            .h(p.px(32.0))
            .px(p.px(10.0))
            .rounded(p.r(8.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .opacity(0.75)
            .flex()
            .items_center()
            .overflow_hidden()
            .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(cfg.api_provider.default_endpoint()))
            .into_any_element()
    };
    let ep_row = setting_row(t(loc, "settings.ai_endpoint"), t(loc, "settings.ai_endpoint_desc"), ep_ctrl, false, p);
    let cur_prov = cfg.api_provider;
    let model_ctrl = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(6.0))
        .child(editable_input(
            "set-ai-model-input",
            AiInputField::Model,
            cfg.api_model.clone(),
            cur_prov.default_model().into(),
            app.ai_ui.active_field == Some(AiInputField::Model),
            false,
            p,
            cx,
        ))
        .child(pill_btn("set-ai-api-models", t(loc, "settings.ai_models").into(), false, p, move |a, cx| a.open_api_model_menu(cur_prov, false, cx), cx))
        .into_any_element();
    let model_row = setting_row(t(loc, "settings.ai_model"), t(loc, "settings.ai_model_desc"), model_ctrl, true, p);

    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(status_card)
        .child(section_card(t(loc, "settings.sec.ai_clis"), cli_rows, p))
        .child(section_card(t(loc, "settings.sec.ai_api"), vec![prov_row, key_row, ep_row, model_row], p))
        .into_any_element()
}
