//! Requests whose answer the caller needs: preview, Audio Unit chain, convolution IR and output devices.
//! Each hands its answer to `then` on the UI thread (see `CoreAudioFacade::request`) and redraws what it applied itself.

use super::CoreAudioFacade;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{AuChainConfig, AuPluginInfo, AuSlotStatus, AudioTargetInfo, CoreSnapshot, OrbisCommand, OrbisResponse};
use std::path::{Path, PathBuf};

impl CoreAudioFacade {
    /// `then` gets `Err` with the engine's refusal (DoP interlock, bad path).
    pub fn preview_file(&self, path: &Path, then: impl FnOnce(&mut OrbisApp, Result<(), String>, &mut Context<'_, OrbisApp>) + 'static) {
        self.request(OrbisCommand::PreviewFile { path: path.display().to_string() }, |app, resp, cx| {
            let res = match resp {
                OrbisResponse::Snapshot(s) => {
                    app.apply_audio_snapshot(&s, cx);
                    Ok(())
                }
                OrbisResponse::Error { message, .. } => Err(message),
                _ => Ok(()),
            };
            then(app, res, cx);
        });
    }

    /// Installed Audio Unit effects; empty in remote mode (plugins run on the host).
    pub fn au_plugins(&self, then: impl FnOnce(&mut OrbisApp, Vec<AuPluginInfo>, &mut Context<'_, OrbisApp>) + 'static) {
        self.request(OrbisCommand::ListAuPlugins, |app, resp, cx| {
            let list = match resp {
                OrbisResponse::AuPlugins(list) => list,
                _ => Vec::new(),
            };
            then(app, list, cx);
        });
    }

    /// Applies the chain; `Err` carries the engine's refusal (e.g. the DoP interlock).
    pub fn set_au_chain(
        &self,
        chain: AuChainConfig,
        then: impl FnOnce(&mut OrbisApp, Result<Vec<AuSlotStatus>, String>, &mut Context<'_, OrbisApp>) + 'static,
    ) {
        self.request(OrbisCommand::SetAuChain { chain }, |app, resp, cx| {
            let res = match resp {
                OrbisResponse::AuChain { slots, .. } => Ok(slots),
                OrbisResponse::Error { message, .. } => Err(message),
                _ => Ok(Vec::new()),
            };
            then(app, res, cx);
        });
    }

    /// The live chain (with fresh plugin state unless `status_only`) and per-slot status.
    pub fn capture_au_chain(
        &self,
        status_only: bool,
        then: impl FnOnce(&mut OrbisApp, Option<(AuChainConfig, Vec<AuSlotStatus>)>, &mut Context<'_, OrbisApp>) + 'static,
    ) {
        self.request(OrbisCommand::CaptureAuChain { status_only }, |app, resp, cx| {
            let cap = match resp {
                OrbisResponse::AuChain { chain, slots } => Some((chain, slots)),
                _ => None,
            };
            then(app, cap, cx);
        });
    }

    pub fn open_au_editor(&self, slot_id: u64) {
        self.dispatch(OrbisCommand::OpenAuEditor { slot_id });
    }

    /// `then` gets whether the engine took the IR; the active IR follows only when it did.
    pub fn load_ir(&self, path: Option<PathBuf>, then: impl FnOnce(&mut OrbisApp, bool, &mut Context<'_, OrbisApp>) + 'static) {
        let path_str = path.map(|p| p.to_string_lossy().into_owned());
        self.request(OrbisCommand::LoadIr { path: path_str.clone() }, |app, resp, cx| {
            let ok = !matches!(resp, OrbisResponse::Error { .. });
            if ok && app.audio.active_ir != path_str {
                app.audio.active_ir = path_str;
                app.invalidate_each(Dirty::settings(), cx);
            }
            then(app, ok, cx);
        });
    }

    pub fn list_targets(&self, then: impl FnOnce(&mut OrbisApp, Vec<AudioTargetInfo>, &mut Context<'_, OrbisApp>) + 'static) {
        self.request(OrbisCommand::ListTargets, |app, resp, cx| {
            let list = match resp {
                OrbisResponse::Targets(list) => list,
                _ => vec![app.audio.target.clone()],
            };
            then(app, list, cx);
        });
    }

    pub fn current_target(&self) -> AudioTargetInfo {
        self.target.clone()
    }

    fn set_target(&mut self, info: AudioTargetInfo) {
        self.device_name.clone_from(&info.name);
        self.device_rate = info.nominal_rate;
        self.target = info;
    }

    /// `then` gets the target the engine settled on (the previous one when it refused).
    pub fn select_target(
        &self,
        uid: &str,
        exclusive: bool,
        resync_delay_ms: u16,
        then: impl FnOnce(&mut OrbisApp, AudioTargetInfo, &mut Context<'_, OrbisApp>) + 'static,
    ) {
        self.request(OrbisCommand::SelectTarget { uid: uid.to_string(), exclusive, resync_delay_ms }, |app, resp, cx| {
            let before = (app.audio.target.clone(), app.exclusive_mode);
            if let OrbisResponse::Targets(list) = resp
                && let Some(info) = list.into_iter().next()
            {
                app.audio.set_target(info);
            }
            let info = app.audio.target.clone();
            then(app, info, cx);
            if (&app.audio.target, app.exclusive_mode) != (&before.0, before.1) {
                app.invalidate(Dirty::Fidelity, cx);
                app.notify_other_windows(cx);
            }
        });
    }

    /// `then` gets the core's snapshot after the switch (`None` when it sent none), or its refusal.
    pub fn switch_output(&self, uid: &str, then: impl FnOnce(&mut OrbisApp, Result<Option<CoreSnapshot>, String>, &mut Context<'_, OrbisApp>) + 'static) {
        self.request(OrbisCommand::SwitchOutput { uid: uid.to_string() }, |app, resp, cx| match resp {
            OrbisResponse::Targets(list) => {
                app.audio.set_target(list.into_iter().next().unwrap_or_default());
                app.invalidate(Dirty::Fidelity, cx);
                app.notify_other_windows(cx);
                app.audio.request(OrbisCommand::GetSnapshot, |app, resp, cx| {
                    let snap = match resp {
                        OrbisResponse::Snapshot(snap) => {
                            app.apply_audio_snapshot(&snap, cx);
                            Some(snap)
                        }
                        _ => None,
                    };
                    then(app, Ok(snap), cx);
                });
            }
            OrbisResponse::Error { message, .. } => then(app, Err(message), cx),
            _ => then(app, Ok(None), cx),
        });
    }
}
