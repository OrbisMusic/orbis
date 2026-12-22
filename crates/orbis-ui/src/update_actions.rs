use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_mcp::updater::{UpdateStatus, check_for_updates, download_and_install_update};
use orbis_types::APP_VERSION;

impl OrbisApp {
    pub fn open_about_modal(&mut self) {
        self.close_avatar_menu();
        self.close_output_picker();
        self.modal = Some(ModalKind::About);
    }

    pub fn open_command_palette(&mut self) {
        self.close_avatar_menu();
        self.close_output_picker();
        self.search_view.marked_range = None;
        self.input_text.clear();
        self.engine_ui.search_hits.clear();
        self.engine_ui.ai_reply = None;
        self.modal = Some(ModalKind::Search);
    }

    pub fn set_locale(&mut self, loc: orbis_types::LocaleId, cx: &mut Context<'_, Self>) {
        self.session.locale = loc;
        self.persist();
        crate::app_menus::set_localized_menus(cx, loc);
        self.notify_toast(crate::i18n::locale_name(loc));
    }

    pub fn spawn_startup_tasks(&mut self, cx: &mut Context<'_, Self>) {
        self.sync_library_watcher();
        self.scan_ai_engines(false, cx);
        self.check_for_updates(false, cx);
        self.maybe_auto_backup(cx);
        self.run_enrichment(cx);
    }

    /// Auto-checks GitHub Releases and spawns a persistent update toast if newer.
    pub fn check_for_updates(&mut self, manual: bool, cx: &mut Context<'_, Self>) {
        if matches!(self.engine_ui.update_status, UpdateStatus::Checking | UpdateStatus::Downloading(_)) {
            return;
        }
        let loc = self.session.locale;
        self.engine_ui.update_status = UpdateStatus::Checking;
        if manual {
            self.notify_toast(t(loc, "update.checking"));
        }
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    orbis_control::TokioRuntimeHost::start()
                        .map_err(|e| e.to_string())
                        .and_then(|rt| rt.block_on(check_for_updates(APP_VERSION)).map_err(|e| e.to_string()))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                let loc = app.session.locale;
                match outcome {
                    Ok(Some(info)) => {
                        let ver = info.version.clone();
                        app.engine_ui.update_status = UpdateStatus::Available(info);
                        // The toast has its own install button, so no "click to install" text.
                        app.toasts.push_update(tf(loc, "update.available_badge", &[("version", &ver)]));
                    }
                    Ok(None) => {
                        app.engine_ui.update_status = UpdateStatus::UpToDate;
                        if manual {
                            app.toast_success(tf(loc, "update.up_to_date", &[("version", APP_VERSION)]));
                        }
                    }
                    Err(err) => {
                        app.engine_ui.update_status = if manual { UpdateStatus::Error(err.clone()) } else { UpdateStatus::Idle };
                        if manual {
                            app.toast_error(err);
                        }
                    }
                }
                app.invalidate_each([Dirty::Layer(LayerKind::Titlebar), Dirty::Layer(LayerKind::Modal), Dirty::Toast], cx);
            });
        })
        .detach();
    }

    /// Downloads the verified update archive (.zip / .dmg), installs it over the running bundle, relaunches and quits.
    pub fn install_available_update(&mut self, cx: &mut Context<'_, Self>) {
        let info = match &self.engine_ui.update_status {
            UpdateStatus::Available(i) => i.clone(),
            _ => return,
        };
        let loc = self.session.locale;
        let ver = info.version.clone();
        self.engine_ui.update_status = UpdateStatus::Downloading(ver.clone());
        let toast_id = self.toast_loading(tf(loc, "update.downloading", &[("version", &ver)]));
        let fallback_info = info.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    orbis_control::TokioRuntimeHost::start()
                        .map_err(|e| e.to_string())
                        .and_then(|rt| rt.block_on(download_and_install_update(&info)).map_err(|e| e.to_string()))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok((msg, true)) => {
                        app.engine_ui.update_status = UpdateStatus::InstalledRelaunch(msg.clone());
                        app.resolve_toast(toast_id, crate::toast::ToastKind::Success, msg);
                        // The new version was already launched by the updater.
                        cx.quit();
                    }
                    Ok((msg, false)) => {
                        app.engine_ui.update_status = UpdateStatus::Available(fallback_info);
                        app.resolve_toast(toast_id, crate::toast::ToastKind::Blank, msg);
                    }
                    Err(err) => {
                        app.engine_ui.update_status = UpdateStatus::Available(fallback_info);
                        app.resolve_toast(toast_id, crate::toast::ToastKind::Error, err);
                    }
                }
                app.invalidate_each([Dirty::Layer(LayerKind::Titlebar), Dirty::Layer(LayerKind::Modal), Dirty::Toast], cx);
            });
        })
        .detach();
    }
}
