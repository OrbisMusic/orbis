use super::super::ai_state::AiInputField;
use super::super::setting_row;
use super::widgets::{editable_input, pill_btn};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, rgb,
};
use orbis_mcp::ai_engine::ApiKeySource;
use orbis_types::AiApiProvider;

pub(super) fn render_api_rows(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let loc = app.session.locale;
    let cfg = &app.session.ai;
    let emerald = rgb(0x34d399);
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
                .when(has_key, |el| {
                    el.child(div().size(p.px(6.5)).rounded(p.r(999.0)).bg(emerald))
                })
                .child(
                    div()
                        .text_size(p.text(12.2))
                        .font_weight(if sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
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
                .child(
                    div()
                        .text_size(p.text(13.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "settings.ai_provider")),
                )
                .child(
                    div()
                        .mt(p.px(2.0))
                        .text_size(p.text(12.0))
                        .text_color(p.muted)
                        .child(t(loc, "settings.ai_provider_desc")),
                ),
        )
        .child(div().flex().flex_wrap().gap(p.px(8.0)).children(prov_chips))
        .into_any_element();

    let key_src = app.ai_ui.key_source(cfg.api_provider);
    let key_badge_txt = match key_src {
        ApiKeySource::Keychain { masked } => tf(loc, "settings.ai_key_saved", &[("mask", masked)]),
        ApiKeySource::Env { var, masked } => tf(
            loc,
            "settings.ai_key_env",
            &[("var", var), ("mask", masked)],
        ),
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
        .child(pill_btn(
            "set-ai-key-save",
            t(loc, "settings.ai_save").into(),
            true,
            p,
            |a, cx| a.save_ai_api_key(cx),
            cx,
        ))
        .when(matches!(key_src, ApiKeySource::Keychain { .. }), |el| {
            el.child(pill_btn(
                "set-ai-key-clear",
                t(loc, "settings.ai_clear").into(),
                false,
                p,
                |a, cx| a.clear_ai_api_key(cx),
                cx,
            ))
        })
        .into_any_element();

    let key_row = setting_row(
        format!("{} · {key_badge_txt}", t(loc, "settings.ai_api_key")),
        t(loc, "settings.ai_api_key_desc"),
        key_controls,
        false,
        p,
    );
    let ep_row = setting_row(
        t(loc, "settings.ai_endpoint"),
        t(loc, "settings.ai_endpoint_desc"),
        editable_input(
            "set-ai-ep-input",
            AiInputField::Endpoint,
            cfg.api_endpoint.clone(),
            cfg.api_provider.default_endpoint().into(),
            app.ai_ui.active_field == Some(AiInputField::Endpoint),
            false,
            p,
            cx,
        ),
        false,
        p,
    );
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
        .child(pill_btn(
            "set-ai-api-models",
            "Models".into(),
            false,
            p,
            move |a, cx| a.open_api_model_menu(cur_prov, false, cx),
            cx,
        ))
        .into_any_element();
    let model_row = setting_row(
        t(loc, "settings.ai_model"),
        t(loc, "settings.ai_model_desc"),
        model_ctrl,
        true,
        p,
    );
    vec![prov_row, key_row, ep_row, model_row]
}
