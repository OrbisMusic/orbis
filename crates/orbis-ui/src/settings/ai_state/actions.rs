use super::AiInputField;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_mcp::ai_engine::{ApiKeySource, clear_provider_key, probe_all, resolve_provider_key, save_provider_key, test_connection_sync};
use orbis_types::{AiApiProvider, AiCliKind, AiEngineMode};

impl OrbisApp {
    pub fn flush_ai_config(&mut self) {
        if self.ai_ui.config_dirty {
            self.ai_ui.config_dirty = false;
            self.persist();
        }
    }

    pub fn scan_ai_engines(&mut self, show_toast: bool, cx: &mut Context<'_, Self>) {
        if self.ai_ui.scanning {
            return;
        }
        self.ai_ui.scanning = true;
        let start_epoch = self.ai_ui.key_epoch;
        cx.spawn(async move |this, cx| {
            let (snap, acoustid, discogs) = cx
                .background_executor()
                .spawn(async move { (probe_all(), orbis_mcp::keychain::acoustid_key().is_some(), orbis_mcp::keychain::discogs_token().is_some()) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.acoustid_saved = acoustid;
                app.ai_ui.discogs_saved = discogs;
                let found = snap.clis.iter().filter(|c| c.installed).count();
                app.ai_ui.clis = snap.clis;
                if app.ai_ui.key_epoch == start_epoch {
                    app.ai_ui.api_keys = snap.api_keys;
                }
                app.ai_ui.scanning = false;
                let first_scan = !app.ai_ui.scanned_once;
                app.ai_ui.scanned_once = true;
                if show_toast {
                    let n = found.to_string();
                    app.toast_success(tf(app.session.locale, "settings.ai_toast_detected", &[("n", &n)]));
                }
                if first_scan {
                    app.invalidate_each([Dirty::All, Dirty::Toast], cx);
                } else {
                    app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
                }
            });
        })
        .detach();
    }

    pub fn test_ai_connection(&mut self, cx: &mut Context<'_, Self>) {
        if self.ai_ui.testing {
            return;
        }
        self.flush_ai_config();
        self.ai_ui.testing = true;
        let cfg = self.session.ai.clone();
        let clis = self.ai_ui.clis.clone();
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { test_connection_sync(&cfg, &clis).map_err(|e| e.to_string()) }).await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.testing = false;
                match &res {
                    Ok(msg) => app.toast_success(msg.clone()),
                    Err(err) => app.toast_error(err.clone()),
                }
                app.ai_ui.last_test = Some(res);
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    pub fn save_ai_api_key(&mut self, cx: &mut Context<'_, Self>) {
        let raw = self.ai_ui.key_draft.trim().to_string();
        if raw.is_empty() {
            self.toast_error(t(self.session.locale, "settings.ai_toast_key_empty"));
            return;
        }
        let provider = self.session.ai.api_provider;
        let expected = raw.clone();
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { save_provider_key(provider, &raw) }).await;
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
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    pub fn clear_ai_api_key(&mut self, cx: &mut Context<'_, Self>) {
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
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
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
            AiInputField::DiscogsToken => &mut self.ai_ui.discogs_draft,
            AiInputField::BackupGdriveClientId => &mut self.session.backup.gdrive_client_id,
            AiInputField::BackupS3Endpoint => &mut self.session.backup.s3_endpoint,
            AiInputField::BackupS3Region => &mut self.session.backup.s3_region,
            AiInputField::BackupS3Bucket => &mut self.session.backup.s3_bucket,
            AiInputField::BackupS3AccessKey => &mut self.session.backup.s3_access_key,
            AiInputField::BackupS3SecretKey => &mut self.backup_ui.s3_secret_draft,
        }
    }

    /// Saves the typed AcoustID key to the Keychain (off the UI thread) and clears the draft.
    pub fn save_acoustid_key(&mut self, cx: &mut Context<'_, Self>) {
        self.save_library_secret(orbis_mcp::keychain::ACOUSTID_ACCOUNT, true, "settings.acoustid_saved", cx);
    }

    pub fn clear_acoustid_key(&mut self, cx: &mut Context<'_, Self>) {
        self.clear_library_secret(orbis_mcp::keychain::ACOUSTID_ACCOUNT, true, "settings.acoustid_cleared", cx);
    }

    pub fn save_discogs_token(&mut self, cx: &mut Context<'_, Self>) {
        self.save_library_secret(orbis_mcp::keychain::DISCOGS_ACCOUNT, false, "settings.discogs_saved", cx);
    }
    pub fn clear_discogs_token(&mut self, cx: &mut Context<'_, Self>) {
        self.clear_library_secret(orbis_mcp::keychain::DISCOGS_ACCOUNT, false, "settings.discogs_cleared", cx);
    }

    fn save_library_secret(&mut self, account: &'static str, is_acoustid: bool, toast_key: &'static str, cx: &mut Context<'_, Self>) {
        let draft = if is_acoustid { &self.ai_ui.acoustid_draft } else { &self.ai_ui.discogs_draft };
        let raw = draft.trim().to_string();
        if raw.is_empty() {
            self.toast_error(t(self.session.locale, "settings.ai_toast_key_empty"));
            return;
        }
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { orbis_mcp::keychain::store_api_key(account, &raw) }).await;
            let _ = this.update(cx, |app, cx| {
                let loc = app.session.locale;
                match res {
                    Ok(()) => {
                        let (draft, saved) = if is_acoustid {
                            (&mut app.ai_ui.acoustid_draft, &mut app.ai_ui.acoustid_saved)
                        } else {
                            (&mut app.ai_ui.discogs_draft, &mut app.ai_ui.discogs_saved)
                        };
                        draft.clear();
                        *saved = true;
                        app.ai_ui.active_field = None;
                        app.toast_success(t(loc, toast_key));
                    }
                    Err(e) => app.toast_error(e.to_string()),
                }
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    fn clear_library_secret(&mut self, account: &'static str, is_acoustid: bool, toast_key: &'static str, cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            let still = cx
                .background_executor()
                .spawn(async move {
                    orbis_mcp::keychain::delete_api_key(account);
                    if is_acoustid { orbis_mcp::keychain::acoustid_key().is_some() } else { orbis_mcp::keychain::discogs_token().is_some() }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                *(if is_acoustid { &mut app.ai_ui.acoustid_saved } else { &mut app.ai_ui.discogs_saved }) = still;
                app.toast_success(t(app.session.locale, toast_key));
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    pub fn paste_into_ai_field(&mut self, field: AiInputField, cx: &mut Context<'_, Self>) {
        if field == AiInputField::Endpoint && self.session.ai.api_provider != AiApiProvider::Custom {
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
            let clean = clean.trim();
            if !clean.is_empty() {
                *self.ai_field_mut(field) = clean.to_string();
                if !matches!(field, AiInputField::ApiKey | AiInputField::AcoustIdKey | AiInputField::DiscogsToken) {
                    self.ai_ui.config_dirty = false;
                    self.persist();
                }
            }
        }
    }
}
