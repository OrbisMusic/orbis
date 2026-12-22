use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::{Context, PathPromptOptions};
use orbis_control::backup;
use orbis_types::{BackupLocation, BackupSchedule, BackupVersionEntry};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct BackupUiState {
    pub versions: Vec<BackupVersionEntry>,
    pub busy: bool,
    pub loaded_once: bool,
    pub include_cloud: bool,
    pub gdrive_connected: bool,
    pub s3_has_secret: bool,
    pub s3_secret_draft: String,
}

impl OrbisApp {
    pub fn ensure_backup_loaded(&mut self, cx: &mut Context<'_, Self>) {
        if self.backup_ui.loaded_once || self.backup_ui.busy {
            return;
        }
        self.backup_ui.loaded_once = true;
        self.refresh_backup_versions(false, cx);
    }

    pub fn refresh_backup_versions(&mut self, include_cloud: bool, cx: &mut Context<'_, Self>) {
        if self.backup_ui.busy {
            return;
        }
        self.backup_ui.busy = true;
        self.backup_ui.include_cloud = include_cloud;
        let cfg = self.session.backup.clone();
        cx.spawn(async move |this, cx| {
            let (list, gdrive, s3_ok) = cx
                .background_executor()
                .spawn(async move { (backup::list_backups(&cfg, include_cloud), backup::gdrive::is_connected(), backup::s3::has_secret()) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.backup_ui.busy = false;
                app.backup_ui.versions = list;
                app.backup_ui.gdrive_connected = gdrive;
                app.backup_ui.s3_has_secret = s3_ok;
                app.invalidate_each([Dirty::settings_page()], cx);
            });
        })
        .detach();
    }

    pub fn create_backup_now(&mut self, cx: &mut Context<'_, Self>) {
        if self.backup_ui.busy || !self.session.backup.scope.any() {
            return;
        }
        let (core, cfg, sess) = (self.audio.handle(), self.session.backup.clone(), self.session.clone());
        let packs_dir = self.shell.home.as_ref().map(|h| h.paths().root.clone()).unwrap_or_else(orbis_deck::resolve_home_dir);
        let include_cloud = self.backup_ui.include_cloud;
        self.run_backup_op(
            cx,
            move || backup::create_backup(&core, &cfg, &sess, &packs_dir, "").map(|e| format!("Backup created: {}", e.file_name)),
            include_cloud,
        );
    }

    pub fn restore_backup_version(&mut self, entry: BackupVersionEntry, cx: &mut Context<'_, Self>) {
        if self.backup_ui.busy {
            return;
        }
        self.backup_ui.busy = true;
        // Lookups under way hold the profiles being replaced; none starts until the restore is over.
        self.engine_ui.meta.forget_profiles();
        let (core, cfg, scope, sess) = (self.audio.handle(), self.session.backup.clone(), self.session.backup.scope, self.session.clone());
        let packs_dir = self.shell.home.as_ref().map(|h| h.paths().root.clone()).unwrap_or_else(orbis_deck::resolve_home_dir);
        let include_cloud = self.backup_ui.include_cloud;
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { backup::restore_backup(&core, &cfg, &entry, scope, &sess, &packs_dir) }).await;
            let _ = this.update(cx, |app, cx| {
                app.backup_ui.busy = false;
                match res {
                    Ok(out) => {
                        if let Some(updated) = out.updated_session {
                            app.session = updated;
                            app.persist();
                        }
                        if out.restored_packs {
                            let snap = app.cached_snapshot();
                            app.shell.reload(&snap);
                        }
                        if out.restored_catalog {
                            app.tracks_rev = app.tracks_rev.wrapping_add(1);
                            app.pages.invalidate();
                            app.engine_ui.meta.forget_profiles();
                        }
                        app.toast_success("Backup restored (pre-restore snapshot saved)");
                        app.refresh_backup_versions(include_cloud, cx);
                    }
                    Err(e) => app.toast_error(e),
                }
                app.invalidate_each([Dirty::All], cx);
            });
        })
        .detach();
    }

    pub fn upload_backup_version(&mut self, entry: BackupVersionEntry, target: BackupLocation, cx: &mut Context<'_, Self>) {
        let cfg = self.session.backup.clone();
        self.run_backup_op(cx, move || backup::upload_backup(&cfg, &entry, target).map(|_| "Uploaded backup to cloud".into()), true);
    }

    pub fn delete_backup_version(&mut self, entry: BackupVersionEntry, cx: &mut Context<'_, Self>) {
        let (cfg, include_cloud) = (self.session.backup.clone(), self.backup_ui.include_cloud);
        self.run_backup_op(cx, move || backup::delete_backup(&cfg, &entry).map(|()| "Backup deleted".into()), include_cloud);
    }

    fn run_backup_op(&mut self, cx: &mut Context<'_, Self>, work: impl FnOnce() -> Result<String, String> + Send + 'static, refresh_cloud: bool) {
        if self.backup_ui.busy {
            return;
        }
        self.backup_ui.busy = true;
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update(cx, |app, cx| {
                app.backup_ui.busy = false;
                match res {
                    Ok(msg) => {
                        app.toast_success(msg);
                        app.refresh_backup_versions(refresh_cloud, cx);
                    }
                    Err(e) => app.toast_error(e),
                }
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    pub fn choose_backup_dir(&mut self, cx: &mut Context<'_, Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Select Backup Folder".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |app, cx| {
                app.session.backup.local_dir = Some(dir);
                app.persist();
                app.refresh_backup_versions(app.backup_ui.include_cloud, cx);
            });
        })
        .detach();
    }

    pub fn connect_gdrive_backup(&mut self, cx: &mut Context<'_, Self>) {
        let client_id = self.session.backup.gdrive_client_id.clone();
        if self.backup_ui.busy {
            return;
        }
        self.backup_ui.busy = true;
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { backup::gdrive::connect_oauth(&client_id) }).await;
            let _ = this.update(cx, |app, cx| {
                app.backup_ui.busy = false;
                match res {
                    Ok(email) => {
                        app.backup_ui.gdrive_connected = true;
                        app.session.backup.gdrive_email = email;
                        app.persist();
                        app.toast_success("Connected to Google Drive");
                    }
                    Err(e) => app.toast_error(e),
                }
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    pub fn disconnect_gdrive_backup(&mut self, cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async { backup::gdrive::disconnect() }).await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(()) => {
                        app.backup_ui.gdrive_connected = false;
                        app.session.backup.gdrive_email = None;
                        app.persist();
                    }
                    Err(e) => app.toast_error(e),
                }
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    pub fn save_s3_backup_config(&mut self, cx: &mut Context<'_, Self>) {
        let secret = self.backup_ui.s3_secret_draft.trim().to_string();
        self.persist();
        if secret.is_empty() {
            self.toast_success("S3 settings saved");
            self.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { backup::s3::save_secret(&secret) }).await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(()) => {
                        app.backup_ui.s3_secret_draft.clear();
                        app.backup_ui.s3_has_secret = true;
                        app.toast_success("S3 credentials saved to Keychain");
                    }
                    Err(e) => app.toast_error(e),
                }
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    pub fn cycle_backup_schedule(&mut self, cx: &mut Context<'_, Self>) {
        self.session.backup.schedule = match self.session.backup.schedule {
            BackupSchedule::Off => BackupSchedule::Daily,
            BackupSchedule::Daily => BackupSchedule::Weekly,
            BackupSchedule::Weekly => BackupSchedule::Off,
        };
        self.persist();
        self.invalidate_each([Dirty::settings_page()], cx);
    }

    pub fn maybe_auto_backup(&mut self, cx: &mut Context<'_, Self>) {
        let Some(interval) = self.session.backup.schedule.interval_secs() else { return };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if now.saturating_sub(self.session.backup.last_auto_backup_unix) < interval || !self.session.backup.scope.any() {
            return;
        }
        let core = self.audio.handle();
        let cfg = self.session.backup.clone();
        let sess = self.session.clone();
        let packs_dir = self.shell.home.as_ref().map(|h| h.paths().root.clone()).unwrap_or_else(orbis_deck::resolve_home_dir);
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { backup::create_backup(&core, &cfg, &sess, &packs_dir, "auto") }).await;
            let _ = this.update(cx, |app, cx| match res {
                Ok(_) => {
                    app.session.backup.last_auto_backup_unix = now;
                    app.persist();
                }
                Err(e) => {
                    app.toast_error(format!("Automatic backup failed: {e}"));
                    app.invalidate(Dirty::Toast, cx);
                }
            });
        })
        .detach();
    }
}
