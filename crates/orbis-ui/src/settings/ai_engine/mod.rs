use super::{section_card, segment_btn, segment_group, setting_row};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use orbis_types::AiEngineMode;

mod api;
mod cli;
mod status;
mod widgets;

pub fn render_ai_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cfg = &app.session.ai;
    let status_row = status::render_status_row(app, p, cx);
    let cli_rows = cli::render_cli_rows(app, p, cx);
    let api_rows = api::render_api_rows(app, p, cx);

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
        vec![
            status_row,
            setting_row(
                t(loc, "settings.ai_mode"),
                t(loc, "settings.ai_mode_desc"),
                mode_ctrl,
                true,
                p,
            ),
        ],
        p,
    );

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(status_card)
        .child(section_card(t(loc, "settings.sec.ai_clis"), cli_rows, p))
        .child(section_card(t(loc, "settings.sec.ai_api"), api_rows, p))
        .into_any_element()
}
