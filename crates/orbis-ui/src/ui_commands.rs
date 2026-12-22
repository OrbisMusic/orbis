//! `OrbisApp::execute_ui_command`: the single entry for keys.json, mod `run()`, and `ui.sock`.

use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme_metrics::ThemeMetrics;
use crate::workspace_sync;
use gpui::Context;
use orbis_control::GearProfileStore;
use orbis_deck::validate_command_call;
use serde_json::{Value, json};

impl OrbisApp {
    /// Validates and runs a catalog command; returns `{ok, result}` or `{ok: false, error}`.
    pub fn execute_ui_command(&mut self, cmd: &str, args: Value, cx: &mut Context<'_, Self>) -> Value {
        let out = validate_command_call(cmd, &args).and_then(|()| match self.run_app_command(cmd, cx) {
            true => Ok(Value::Null),
            false => self.run_command(cmd, &args),
        });
        if cmd.starts_with("theme.") || cmd == "app.reset" {
            // Keep the View ▸ Layout tick in sync however the theme changed.
            crate::app_menus::set_localized_menus(cx, self.session.locale);
            // The root render does it too, but the main window may be hidden behind the skin's small ones.
            self.mini_sync();
            self.amp_sync(cx);
        }
        if cmd.starts_with("widgets.") {
            self.flush_widget_sync(cx);
        }
        self.invalidate(crate::region_views::Dirty::All, cx);
        match out {
            Ok(result) => json!({ "ok": true, "result": result }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }

    /// The commands that need more than the app's own state; `false` for the rest.
    fn run_app_command(&mut self, cmd: &str, cx: &mut Context<'_, Self>) -> bool {
        match cmd {
            "theme.next" => self.switch_layout_from_menu(None, cx),
            "theme.back" => {
                if self.mini_player.active {
                    self.toggle_mini_player(cx);
                }
            }
            "app.add_folder" => self.add_library_folders(cx),
            "window.minimize" => cx.hide(),
            "window.close" => cx.quit(),
            _ => return false,
        }
        true
    }

    fn run_command(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let snap = self.shell_snapshot();
        if cmd == "theme.switch" && !self.mini_player.active {
            self.mini_player.back = Some(self.shell.workspace.theme.id.clone());
        }
        if let Some(out) = self.shell.run_workspace_command(cmd, a, &snap) {
            self.sync_theme_metrics();
            return out;
        }
        let num = |k: &str| a.get(k).and_then(Value::as_f64);
        let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
        match cmd {
            "app.settings" => {
                if self.nav == ActiveNav::Settings && text("tab").is_none() {
                    self.go_home();
                } else if let Some(tab) = text("tab").as_deref().and_then(|t| {
                    use crate::state::SettingsTab as T;
                    Some(match t {
                        "general" => T::General,
                        "themes_mods" => T::ThemesMods,
                        "audio" => T::Audio,
                        "ai" => T::AiEngine,
                        "library" => T::Library,
                        "shortcuts" => T::Shortcuts,
                        "about" => T::About,
                        _ => return None,
                    })
                }) {
                    self.open_settings_tab(tab);
                } else {
                    self.open_settings();
                }
            }
            "app.palette" => {
                self.close_avatar_menu();
                self.input_text = text("query").unwrap_or_default();
                self.modal = Some(ModalKind::Search);
                self.refresh_search();
            }
            "app.reset" => return Ok(json!({ "moved": self.reset_workspace_safe() })),
            "widgets.edit" => self.enter_widget_edit(),
            "widgets.add" => {
                let kind = text("kind").and_then(|k| crate::desktop_widgets::model::WidgetKind::from_slug(&k)).ok_or("unknown widget kind")?;
                self.add_widget_quick(kind);
            }
            "widgets.remove" => {
                self.desktop_widgets.remove(&text("id").unwrap_or_default());
                self.request_widget_sync();
            }
            "widgets.skin" => {
                let s = text("skin").unwrap_or_default();
                self.desktop_widgets.file.skin = crate::desktop_widgets::model::WidgetSkin::from_slug(&s);
                self.desktop_widgets.save();
            }
            "playback.play" | "playback.pause" | "playback.toggle" => {
                let want = match cmd {
                    "playback.play" => true,
                    "playback.pause" => false,
                    _ => !self.is_playing(),
                };
                if want != self.is_playing() {
                    self.toggle_play();
                }
            }
            "playback.stop" => self.stop_playback(),
            "dsp.toggle_eq" => self.toggle_eq(),
            "window.pin" => self.toggle_mini_sticky(),
            "playback.next" => self.move_track(1, false),
            "playback.prev" => self.move_track(-1, false),
            "playback.seek" => {
                let to = num("seconds").unwrap_or(self.session.elapsed) + num("delta").unwrap_or(0.0);
                self.seek_to(to.max(0.0));
            }
            "playback.volume" => self.set_volume(num("volume").unwrap_or(0.0) as u8),
            "playback.mute" => match a.get("muted").and_then(Value::as_bool) {
                Some(m) => self.set_muted(m),
                None => self.toggle_mute(),
            },
            "queue.play_track" => {
                let id = text("track_id").unwrap_or_default();
                self.start_queue(vec![id], 0, "Up Next", None);
            }
            "queue.enqueue" => {
                let id = text("track_id").unwrap_or_default();
                if a.get("position").and_then(Value::as_str) == Some("next") {
                    self.play_track_next(&id);
                } else {
                    self.enqueue(&id);
                }
            }
            "queue.orbit_radio" => {
                let seed = text("seed_track_id").or_else(|| self.current_track().map(|t| t.id.clone())).ok_or("queue.orbit_radio: nothing is playing")?;
                self.start_orbit_radio_from(&seed);
            }
            "dsp.apply_profile" => {
                let id = text("profile_id").unwrap_or_default();
                let store = GearProfileStore::new();
                let gp = store.get(&id).ok_or(format!("dsp.apply_profile: unknown profile {id:?}"))?;
                self.apply_dsp(gp.dsp.clone());
            }
            "dsp.toggle_crossfeed" => {
                let mut cfg = self.session.dsp.clone();
                cfg.crossfeed_enabled = a.get("enabled").and_then(Value::as_bool).unwrap_or(!cfg.crossfeed_enabled);
                self.apply_dsp_silent(cfg);
            }
            "queue.shuffle" => self.toggle_shuffle(),
            "queue.repeat" => {
                self.session.repeat = self.session.repeat.next();
                self.mark_persist_dirty();
            }
            "dsp.set_band" | "dsp.set_preamp" => {
                let mut cfg = self.session.dsp.clone();
                let gain = num("gain_db").ok_or(format!("{cmd}: missing gain_db"))?;
                let gain = gain.clamp(-15.0, 15.0);
                if cmd == "dsp.set_preamp" {
                    cfg.preamp_db = gain;
                } else {
                    let i = num("index").unwrap_or(-1.0);
                    let band = (i >= 0.0).then(|| cfg.bands.get_mut(i as usize)).flatten();
                    band.ok_or(format!("dsp.set_band: no band {i}"))?.gain_db = gain;
                }
                self.apply_dsp_silent(cfg);
            }
            "window.resize" => {
                let w = num("width").ok_or("window.resize: missing width")?;
                let zoom = f64::from(self.shell.zoom);
                crate::mini_player::resize_main_window((w * zoom) as f32, (num("height").unwrap_or(0.0) * zoom) as f32);
            }
            _ => return Err(format!("unknown command: {cmd}")),
        }
        Ok(Value::Null)
    }

    /// Escape Hatch (`cmd-shift-r` / `ctrl-alt-shift-escape`): sets the personal theme, layout,
    /// and keys aside and restores `studio-reference`; also resets the legacy deck session.
    pub fn reset_workspace_safe(&mut self) -> Vec<String> {
        let mut moved = Vec::new();
        if let Some(home) = self.shell.home.clone() {
            let slug = self.shell.workspace.layout_state_slug.clone();
            match workspace_sync::reset_workspace_safe(&home, &slug) {
                Ok(paths) => moved = paths.iter().map(|p| p.display().to_string()).collect(),
                Err(e) => self.toast_error(crate::i18n::tf(self.session.locale, "toast.workspace_reset_failed", &[("error", &format!("{e:#}"))])),
            }
            self.shell.overlays.clear();
            let snap = self.shell_snapshot();
            self.shell.reload(&snap);
            self.sync_theme_metrics();
        }
        self.reset_deck_safe();
        moved
    }

    pub(crate) fn sync_theme_metrics(&mut self) {
        if self.shell.home.is_some() {
            self.engine_ui.theme_metrics = ThemeMetrics::from_resolved(&self.shell.workspace.theme, self.shell.zoom);
        }
    }
}
