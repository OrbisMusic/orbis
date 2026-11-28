use super::widgets::pill_btn;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Rgba, Styled, div, prelude::*, px,
    rgb,
};
use orbis_mcp::ai_engine::ActiveBackend;
use orbis_mcp::ai_models::format_effort_label;

pub(super) fn render_status_row(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let cfg = &app.session.ai;
    let active = app.ai_ui.active_backend(cfg);
    let emerald = rgb(0x34d399);
    let amber = rgb(0xf59e0b);

    let (dot_col, status_title, status_sub) = match active {
        ActiveBackend::Cli(kind) => {
            let ver = app
                .ai_ui
                .clis
                .iter()
                .find(|c| c.kind == kind)
                .and_then(|c| c.version.clone())
                .unwrap_or_else(|| kind.binary().into());
            let mod_suf = cfg
                .cli_model(kind)
                .map(|m| match m.effort.as_deref() {
                    Some(e) if !e.is_empty() => {
                        format!(" · {} ({})", m.display_name, format_effort_label(e))
                    }
                    _ => format!(" · {}", m.display_name),
                })
                .unwrap_or_default();
            (
                emerald,
                tf(loc, "settings.ai_connected_cli", &[("name", kind.label())]),
                format!("{} · {ver}{mod_suf}", t(loc, "settings.ai_mode_cli")),
            )
        }
        ActiveBackend::Api(prov) => (
            emerald,
            tf(loc, "settings.ai_connected_api", &[("name", prov.label())]),
            format!(
                "{} · {}",
                t(loc, "settings.ai_mode_api"),
                cfg.effective_model()
            ),
        ),
        ActiveBackend::Offline => (
            if app.ai_ui.scanning { amber } else { p.muted },
            t(loc, "settings.ai_offline").to_string(),
            t(loc, "settings.ai_offline_desc").to_string(),
        ),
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
                        .bg(Rgba {
                            a: 0.14,
                            ..p.accent
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg("sparkles", 18.0 * z, p.accent)),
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
                                .gap(p.px(7.0))
                                .child(
                                    div()
                                        .size(p.px(8.0))
                                        .rounded(p.r(999.0))
                                        .bg(dot_col)
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .text_size(p.text(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.ink)
                                        .truncate()
                                        .child(status_title),
                                )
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
                        .child(
                            div()
                                .text_size(p.text(12.0))
                                .text_color(p.muted)
                                .truncate()
                                .child(status_sub),
                        )
                        .when_some(test_note, |el, (col, msg)| {
                            el.child(
                                div()
                                    .mt(p.px(2.0))
                                    .text_size(p.text(11.4))
                                    .text_color(col)
                                    .truncate()
                                    .child(msg),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(pill_btn(
                    "set-ai-rescan",
                    t(
                        loc,
                        if app.ai_ui.scanning {
                            "settings.ai_scanning"
                        } else {
                            "settings.ai_rescan"
                        },
                    )
                    .into(),
                    false,
                    p,
                    |a, cx| a.scan_ai_engines(true, cx),
                    cx,
                ))
                .child(pill_btn(
                    "set-ai-test",
                    t(
                        loc,
                        if app.ai_ui.testing {
                            "settings.ai_testing"
                        } else {
                            "settings.ai_test"
                        },
                    )
                    .into(),
                    true,
                    p,
                    |a, cx| a.test_ai_connection(cx),
                    cx,
                )),
        )
        .into_any_element();
    status_row
}
