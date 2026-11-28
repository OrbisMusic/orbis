use crate::state::OrbisApp;
use gpui::Context;
use orbis_mcp::ai_models::{
    AiModelEntry, discover_cli_models, fetch_api_models_sync, format_effort_label,
};
use orbis_types::{AiApiProvider, AiCliKind};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiModelMenuTarget {
    Cli(AiCliKind),
    Api(AiApiProvider),
}

#[derive(Default)]
pub struct AiModelMenuState {
    pub open: Option<AiModelMenuTarget>,
    pub hovered_family: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub cli_models: HashMap<AiCliKind, Vec<AiModelEntry>>,
    pub api_models: HashMap<AiApiProvider, Vec<AiModelEntry>>,
}

impl AiModelMenuState {
    pub fn close(&mut self) {
        self.open = None;
        self.hovered_family = None;
        self.error = None;
    }

    pub fn current_entries(&self) -> &[AiModelEntry] {
        match self.open {
            Some(AiModelMenuTarget::Cli(k)) => {
                self.cli_models.get(&k).map(Vec::as_slice).unwrap_or(&[])
            }
            Some(AiModelMenuTarget::Api(p)) => {
                self.api_models.get(&p).map(Vec::as_slice).unwrap_or(&[])
            }
            None => &[],
        }
    }
}

impl OrbisApp {
    pub fn open_cli_model_menu(&mut self, kind: AiCliKind, force: bool, cx: &mut Context<Self>) {
        let target = AiModelMenuTarget::Cli(kind);
        if !force && self.ai_ui.model_menu.open == Some(target) {
            self.ai_ui.model_menu.close();
            return;
        }
        self.ai_ui.model_menu.open = Some(target);
        self.ai_ui.model_menu.error = None;
        self.ai_ui.model_menu.hovered_family = self
            .session
            .ai
            .cli_model(kind)
            .map(|m| m.display_name.clone());
        if !force
            && self
                .ai_ui
                .model_menu
                .cli_models
                .get(&kind)
                .is_some_and(|v| !v.is_empty())
        {
            self.ai_ui.model_menu.loading = false;
            return;
        }
        let Some(bin) = self
            .ai_ui
            .clis
            .iter()
            .find(|c| c.kind == kind)
            .and_then(|c| c.binary_path.clone())
        else {
            self.ai_ui.model_menu.loading = false;
            self.ai_ui.model_menu.error = Some(format!("{} binary not found", kind.label()));
            return;
        };
        self.ai_ui.model_menu.loading = true;
        cx.spawn(async move |this, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { discover_cli_models(kind, &bin) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.model_menu.loading = false;
                if list.is_empty() {
                    app.ai_ui.model_menu.error =
                        Some(format!("No models returned by {}", kind.label()));
                } else {
                    app.ai_ui.model_menu.cli_models.insert(kind, list);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_api_model_menu(
        &mut self,
        prov: AiApiProvider,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let target = AiModelMenuTarget::Api(prov);
        if !force && self.ai_ui.model_menu.open == Some(target) {
            self.ai_ui.model_menu.close();
            return;
        }
        self.flush_ai_config();
        self.ai_ui.model_menu.open = Some(target);
        self.ai_ui.model_menu.hovered_family = None;
        self.ai_ui.model_menu.error = None;
        if !force
            && self
                .ai_ui
                .model_menu
                .api_models
                .get(&prov)
                .is_some_and(|v| !v.is_empty())
        {
            self.ai_ui.model_menu.loading = false;
            return;
        }
        let endpoint = self.session.ai.effective_endpoint().to_string();
        self.ai_ui.model_menu.loading = true;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { fetch_api_models_sync(prov, &endpoint) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.model_menu.loading = false;
                match res {
                    Ok(list) => {
                        app.ai_ui.model_menu.api_models.insert(prov, list);
                    }
                    Err(e) => {
                        app.ai_ui.model_menu.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_cli_model_choice(
        &mut self,
        kind: AiCliKind,
        family: String,
        model_id: String,
        effort: Option<String>,
    ) {
        let label = match effort.as_deref() {
            Some(e) if !e.is_empty() => format!("{family} · {}", format_effort_label(e)),
            _ => family.clone(),
        };
        self.session
            .ai
            .set_cli_model(kind, model_id, family, effort);
        self.ai_ui.last_test = None;
        self.ai_ui.model_menu.close();
        self.persist();
        self.toast_success(format!("{}: {label}", kind.label()));
    }

    pub fn select_api_model_choice(&mut self, model_id: String) {
        self.session.ai.api_model = model_id.clone();
        self.ai_ui.config_dirty = false;
        self.ai_ui.last_test = None;
        self.ai_ui.model_menu.close();
        self.persist();
        self.toast_success(format!("Model: {model_id}"));
    }
}
