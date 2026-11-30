use super::ai_model_state::AiModelMenuState;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use gpui::Context;
use orbis_mcp::ai_engine::{
    ActiveBackend, ApiKeySource, DetectedCli, clear_provider_key, probe_all,
    resolve_active_backend, resolve_provider_key, save_provider_key, test_connection_sync,
};
use orbis_types::{AiApiProvider, AiCliKind, AiEngineMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiInputField {
    ApiKey,
    Endpoint,
    Model,
    /// AcoustID application key (Settings › Library); saved to the Keychain, never to the session.
    AcoustIdKey,
}

pub struct AiEngineUiState {
    pub clis: Vec<DetectedCli>,
    pub api_keys: Vec<(AiApiProvider, ApiKeySource)>,
    pub scanning: bool,
    pub scanned_once: bool,
    pub testing: bool,
    pub last_test: Option<Result<String, String>>,
    pub active_field: Option<AiInputField>,
    pub key_draft: String,
    pub acoustid_draft: String,
    /// Whether an AcoustID key is stored (Keychain or env), refreshed with the engine scan.
    pub acoustid_saved: bool,
    pub key_epoch: u64,
    pub config_dirty: bool,
    pub model_menu: AiModelMenuState,
}

impl Default for AiEngineUiState {
    fn default() -> Self {
        Self {
            clis: AiCliKind::ALL
                .into_iter()
                .map(|kind| DetectedCli { kind, installed: false, binary_path: None, version: None })
                .collect(),
            api_keys: AiApiProvider::ALL
                .into_iter()
                .map(|p| (p, ApiKeySource::Missing))
                .collect(),
            scanning: false,
            scanned_once: false,
            testing: false,
            last_test: None,
            active_field: None,
            key_draft: String::new(),
            acoustid_draft: String::new(),
            acoustid_saved: false,
            key_epoch: 0,
            config_dirty: false,
            model_menu: AiModelMenuState::default(),
        }
    }
}

impl AiEngineUiState {
    pub fn key_source(&self, provider: AiApiProvider) -> &ApiKeySource {
        self.api_keys
            .iter()
            .find(|(p, _)| *p == provider)
            .map(|(_, s)| s)
            .unwrap_or(&ApiKeySource::Missing)
    }

    pub fn set_key_source(&mut self, provider: AiApiProvider, src: ApiKeySource) {
        if let Some(entry) = self.api_keys.iter_mut().find(|(p, _)| *p == provider) {
            entry.1 = src;
        } else {
            self.api_keys.push((provider, src));
        }
    }

    pub fn active_backend(&self, cfg: &orbis_types::AiEngineConfig) -> ActiveBackend {
        let has_key = self.key_source(cfg.api_provider).is_configured();
        resolve_active_backend(cfg, &self.clis, has_key)
    }
}

impl OrbisApp {
    pub fn flush_ai_config(&mut self) {
        if self.ai_ui.config_dirty {
            self.ai_ui.config_dirty = false;
            self.persist();
        }
    }

    pub fn scan_ai_engines(&mut self, show_toast: bool, cx: &mut Context<Self>) {
        if self.ai_ui.scanning {
            return;
        }
        self.ai_ui.scanning = true;
        let start_epoch = self.ai_ui.key_epoch;
        cx.spawn(async move |this, cx| {
            let (snap, acoustid) = cx.background_executor().spawn(async move { (probe_all(), orbis_mcp::keychain::acoustid_key().is_some()) }).await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.acoustid_saved = acoustid;
                let found = snap.clis.iter().filter(|c| c.installed).count();
                app.ai_ui.clis = snap.clis;
                if app.ai_ui.key_epoch == start_epoch {
                    app.ai_ui.api_keys = snap.api_keys;
                }
                app.ai_ui.scanning = false;
                app.ai_ui.scanned_once = true;
                if show_toast {
                    let n = found.to_string();
                    app.toast_success(tf(app.session.locale, "settings.ai_toast_detected", &[("n", &n)]));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn test_ai_connection(&mut self, cx: &mut Context<Self>) {
        if self.ai_ui.testing {
            return;
        }
        self.flush_ai_config();
        self.ai_ui.testing = true;
        let cfg = self.session.ai.clone();
        let clis = self.ai_ui.clis.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { test_connection_sync(&cfg, &clis) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.testing = false;
                match &res {
                    Ok(msg) => app.toast_success(msg.clone()),
                    Err(err) => app.toast_error(err.clone()),
                }
                app.ai_ui.last_test = Some(res);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_ai_api_key(&mut self, cx: &mut Context<Self>) {
        let raw = self.ai_ui.key_draft.trim().to_string();
        if raw.is_empty() {
            self.toast_error(t(self.session.locale, "settings.ai_toast_key_empty"));
            return;
        }
        let provider = self.session.ai.api_provider;
        let expected = raw.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { save_provider_key(provider, &raw) })
                .await;
            let _ = this.update(cx, |app, cx| {
                let loc = app.session.locale;
                match res {
                    Ok(src) => {
                        app.ai_ui.key_epoch += 1;
                        if app.ai_ui.key_draft.trim() == expected {
                            app.ai_ui.key_draft.clear();
                            if app.ai_ui.active_field == Some(AiInputField::ApiKey) {
                                app.ai_ui.active_field = None;
                            }
                        }
                        app.ai_ui.set_key_source(provider, src);
                        app.ai_ui.last_test = None;
                        app.toast_success(tf(loc, "settings.ai_toast_key_saved", &[("provider", provider.label())]));
                    }
                    Err(e) => {
                        let err = e.to_string();
                        app.toast_error(tf(loc, "settings.ai_toast_keychain_err", &[("err", &err)]));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_ai_api_key(&mut self, cx: &mut Context<Self>) {
        let provider = self.session.ai.api_provider;
        cx.spawn(async move |this, cx| {
            let (deleted, next_src) = cx
                .background_executor()
                .spawn(async move {
                    let deleted = clear_provider_key(provider);
                    let src = resolve_provider_key(provider).map(|(_, s)| s).unwrap_or(ApiKeySource::Missing);
                    (deleted, src)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.key_epoch += 1;
                app.ai_ui.set_key_source(provider, next_src);
                app.ai_ui.last_test = None;
                let loc = app.session.locale;
                if deleted {
                    app.toast_success(tf(loc, "settings.ai_toast_key_removed", &[("provider", provider.label())]));
                } else {
                    app.toast_error(tf(loc, "settings.ai_toast_key_remove_err", &[("provider", provider.label())]));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_ai_cli(&mut self, kind: AiCliKind) {
        self.flush_ai_config();
        self.session.ai.preferred_cli = Some(kind);
        if self.session.ai.mode == AiEngineMode::Api {
            self.session.ai.mode = AiEngineMode::Cli;
        }
        self.ai_ui.last_test = None;
        self.persist();
        self.toast_success(tf(self.session.locale, "settings.ai_toast_selected", &[("name", kind.label())]));
    }

    pub fn ai_field_mut(&mut self, field: AiInputField) -> &mut String {
        match field {
            AiInputField::ApiKey => &mut self.ai_ui.key_draft,
            AiInputField::Endpoint => &mut self.session.ai.api_endpoint,
            AiInputField::Model => &mut self.session.ai.api_model,
            AiInputField::AcoustIdKey => &mut self.ai_ui.acoustid_draft,
        }
    }

    /// Saves the typed AcoustID key to the Keychain (off the UI thread) and clears the draft.
    pub fn save_acoustid_key(&mut self, cx: &mut Context<Self>) {
        let raw = self.ai_ui.acoustid_draft.trim().to_string();
        if raw.is_empty() {
            self.toast_error(t(self.session.locale, "settings.ai_toast_key_empty"));
            return;
        }
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { orbis_mcp::keychain::store_api_key(orbis_mcp::keychain::ACOUSTID_ACCOUNT, &raw) }).await;
            let _ = this.update(cx, |app, cx| {
                let loc = app.session.locale;
                match res {
                    Ok(()) => {
                        app.ai_ui.acoustid_draft.clear();
                        app.ai_ui.acoustid_saved = true;
                        app.ai_ui.active_field = None;
                        app.toast_success(t(loc, "settings.acoustid_saved"));
                    }
                    Err(e) => app.toast_error(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_acoustid_key(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let still = cx.background_executor().spawn(async move {
                orbis_mcp::keychain::delete_api_key(orbis_mcp::keychain::ACOUSTID_ACCOUNT);
                orbis_mcp::keychain::acoustid_key().is_some()
            }).await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.acoustid_saved = still;
                app.toast_success(t(app.session.locale, "settings.acoustid_cleared"));
                cx.notify();
            });
        })
        .detach();
    }

    pub fn paste_into_ai_field(&mut self, field: AiInputField, cx: &mut Context<Self>) {
        if field == AiInputField::Endpoint && self.session.ai.api_provider != AiApiProvider::Custom {
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
            let clean = clean.trim();
            if !clean.is_empty() {
                *self.ai_field_mut(field) = clean.to_string();
                if !matches!(field, AiInputField::ApiKey | AiInputField::AcoustIdKey) {
                    self.ai_ui.config_dirty = false;
                    self.persist();
                }
            }
        }
    }
}
