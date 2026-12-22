//! `OrbisApp` glue for the shell host: per-frame prep, host snapshot, and mod actions.

#[path = "shell_snapshot.rs"]
mod snapshot;
pub(crate) use snapshot::track_json;

use crate::deck_materializer::apply_deck_theme;
use crate::mini_player::set_traffic_lights_visible;
use crate::region_views::{Dirty, Region};
use crate::shell_host::{settings_as_modal, tree_has_slot};
use crate::shell_materializer::drag_json;
use crate::shell_state::WindowListener;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::toast::ToastKind;
use gpui::{Context, CursorStyle, MouseButton, MouseMoveEvent, Window};
use orbis_deck::{NativeSlot, TitlebarMode};
use orbis_shell::{ModActionRequest, ShellRequest};
use orbis_types::{ColorMode, DeckThemeId};
use serde_json::{Value, json};

/// Per-frame layout facts the window body needs.
pub struct ShellFrame {
    pub has_sidebar: bool,
    pub has_titlebar: bool,
    pub settings_modal: bool,
}

impl OrbisApp {
    /// Workspace palette when a user config home is active, else the legacy deck palette.
    pub(crate) fn shell_palette(&self) -> Palette {
        if self.shell.home.is_some() {
            let resolved = Palette::from_resolved(&self.shell.workspace.theme);
            // The default look is coloured by the user's palette pick (avatar ▸ Theme / Settings), and so is Steel Amp, on its black
            // screen; the two silver players are silver all through. Skins with their own look (e.g. classic-amp) keep their pack
            // colours. Sizes/fonts always come from the pack.
            let (theme, mode) = match self.shell.workspace.theme.id.as_str() {
                "studio-reference" => (self.session.theme, self.session.color_mode),
                "steel-amp" => (self.session.theme, ColorMode::Dark),
                "boombox-amp" | "pocket-amp" => (DeckThemeId::GraphiteStudio, ColorMode::Light),
                _ => return resolved,
            };
            return Palette { m: resolved.m, ..Palette::from_theme(theme, mode) };
        }
        let base = Palette::from_theme(self.session.theme, self.session.color_mode);
        let light = self.session.color_mode.is_light();
        apply_deck_theme(base, &self.active_deck_id, &self.engine_ui.deck_bundle.theme, light)
    }

    /// Settings stands in the frame of a skin or a small player, which has the title and the way out.
    pub(crate) fn settings_framed(&self) -> bool {
        self.mini_player.page || (self.amp.is_on() && settings_as_modal(&self.shell.workspace.layout))
    }

    /// Syncs traffic lights, re-renders dirty mod trees, and keeps frames coming while animating.
    pub(crate) fn prepare_shell_frame(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> ShellFrame {
        // The first frame is drawn before `open_window` returns the handle, and the skin needs it then.
        self.desktop_widgets.main_window.get_or_insert(window.window_handle());
        self.mini_sync();
        self.amp_sync(cx);
        let tree = &self.shell.workspace.layout;
        let frame = ShellFrame {
            has_sidebar: tree_has_slot(&tree.root, NativeSlot::Sidebar),
            has_titlebar: tree_has_slot(&tree.root, NativeSlot::Titlebar),
            settings_modal: settings_as_modal(tree) && self.nav == ActiveNav::Settings,
        };
        let lights = tree.titlebar != TitlebarMode::None && !self.mini_player.is_native() && !self.mini_player.is_shaped();
        if self.shell.traffic_lights != Some(lights) {
            self.shell.traffic_lights = Some(lights);
            if !cfg!(test) {
                set_traffic_lights_visible(lights);
            }
        }
        if self.audio.is_playing() {
            self.session.elapsed = self.audio.elapsed();
        }
        let vp = window.viewport_size();
        // The panel under a small player is not the player's.
        let size = if self.mini_player.page { self.mini_player.look.window_size() } else { (f32::from(vp.width), f32::from(vp.height)) };
        let resized = self.shell.viewport != size;
        self.shell.viewport = size;
        // `window()` already tells the new size when `size_change` comes.
        let snap = self.cached_snapshot();
        self.shell.send_snapshot(&snap);
        self.shell.snap_cache = Some(snap);
        if resized {
            // shortcut: size_change fires on window resize, not per-element bounds changes.
            self.shell_window_event(None, "size_change", self.size_payload());
        }
        frame
    }

    /// The window size mods see in `size_change`, in unzoomed points.
    fn size_payload(&self) -> Value {
        let ((w, h), zoom) = (self.shell.viewport, self.shell.zoom.max(0.1));
        json!({ "width": w / zoom, "height": h / zoom })
    }

    pub(crate) fn resize_cursor(&self) -> Option<CursorStyle> {
        match &self.shell.drag {
            Some(d) if d.vertical => Some(CursorStyle::ResizeUpDown),
            Some(_) => Some(CursorStyle::ResizeLeftRight),
            None => self.resizing_sidebar.then_some(CursorStyle::ResizeLeftRight),
        }
    }

    /// Sends a rendered UI callback to the mod's VM; its new tree and actions come back through [`Self::pump_shell`].
    pub(crate) fn shell_dispatch(&self, key: &str, handler: u32, payload: Value) {
        self.shell.send(ShellRequest::Event { mount_key: key.to_string(), handler, payload });
    }

    /// The pointer moved while a mod's `on_drag` element holds it.
    pub(crate) fn drag_in_mod(&mut self, ev: &MouseMoveEvent) {
        // Something above can swallow the release; the drag ends with the button then.
        let held = ev.pressed_button == Some(MouseButton::Left);
        let Some(cap) = (if held { self.shell.capture.clone() } else { self.shell.capture.take() }) else { return };
        let payload = drag_json(&cap, if held { "move" } else { "end" }, ev.position, ev.modifiers, self.shell.zoom);
        let (mount_key, handler) = (cap.key, cap.handler);
        self.shell.send(if held { ShellRequest::Move { mount_key, handler, payload } } else { ShellRequest::Event { mount_key, handler, payload } });
    }

    /// Takes the trees and actions the shell thread sent and redraws what they changed.
    pub(crate) fn pump_shell(&mut self, cx: &mut Context<'_, Self>) {
        let sized = |l: &&WindowListener| l.1 == "size_change";
        let before: Vec<String> = self.shell.listeners.iter().filter(sized).map(|l| l.0.clone()).collect();
        let (trees, actions) = self.shell.apply_replies();
        // A mod that starts listening hears the current size, as it did when mods rendered inside the frame.
        let mut fresh: Vec<String> = self.shell.listeners.iter().filter(sized).filter(|l| !before.contains(&l.0)).map(|l| l.0.clone()).collect();
        fresh.dedup();
        if self.shell.viewport != (0.0, 0.0) {
            fresh.iter().for_each(|key| self.shell_window_event(Some(key), "size_change", self.size_payload()));
        }
        let acted = !actions.is_empty() && self.apply_mod_actions(actions, cx);
        if acted {
            // Actions run any UI command.
            self.invalidate(Dirty::All, cx);
        } else if trees {
            self.notify_region(Region::MOD_ALL, cx);
        }
    }

    pub(crate) fn apply_mod_actions(&mut self, actions: Vec<ModActionRequest>, cx: &mut Context<'_, Self>) -> bool {
        let dirty = !actions.is_empty();
        let mut ran = 0_usize;
        for action in actions {
            match action {
                ModActionRequest::Notify { title, body, level } => {
                    let kind = if level == "error" { ToastKind::Error } else { ToastKind::Blank };
                    let msg = body.as_ref().map_or(title.clone(), |b| format!("{title}: {b}"));
                    self.toasts.push(kind, msg);
                }
                ModActionRequest::RunCommand { name, .. } if mod_may_not_run(&name) || (needs_a_press(&name) && !self.shell.take_press()) => {
                    self.toasts.push(ToastKind::Error, crate::i18n::tf(self.session.locale, "shell.cmd_unavailable", &[("name", &name)]));
                }
                // Mods get the AI volume cap (+10 per command, no unmute); the user's own volume paths stay direct.
                ModActionRequest::RunCommand { name, args } if name == "playback.volume" => {
                    self.set_volume_capped(args.get("volume").and_then(Value::as_f64).unwrap_or(0.0) as u8);
                    self.invalidate(Dirty::Volume, cx);
                }
                ModActionRequest::RunCommand { name, args } if name == "playback.mute" => {
                    if args.get("muted").and_then(Value::as_bool) == Some(true) || (args.get("muted").is_none() && !self.session.muted) {
                        self.set_muted(true);
                        self.invalidate(Dirty::Volume, cx);
                    }
                }
                // A timer-driven mod can queue dozens of commands per tick; each one reloads and redraws the window.
                ModActionRequest::RunCommand { .. } if ran >= MAX_MOD_COMMANDS_PER_TICK => {}
                ModActionRequest::RunCommand { name, args } => {
                    ran += 1;
                    let out = self.execute_ui_command(&name, args, cx);
                    if out["ok"] == false {
                        self.toasts.push(ToastKind::Error, format!("{name}: {}", out["error"]));
                    }
                }
                ModActionRequest::OpenOverlay { mod_name, props } => {
                    let args = json!({ "name": mod_name, "props": props });
                    self.execute_ui_command("mod.open", args, cx);
                }
                ModActionRequest::CloseOverlay { id } => {
                    let args = id.map_or_else(|| json!({}), |id| json!({ "id": id }));
                    self.execute_ui_command("overlay.close", args, cx);
                }
                ModActionRequest::SetShared { .. } => {
                    self.shell.shared_rev = self.shell.shared_rev.wrapping_add(1);
                }
                ModActionRequest::NotifyRedraw => {}
            }
        }
        dirty
    }
}

/// Commands a mod may run in one tick; the rest are dropped.
const MAX_MOD_COMMANDS_PER_TICK: usize = 8;

/// Commands a mod runs only for a button the user just pressed, once per press: a mod must not close the app each time it starts.
fn needs_a_press(cmd: &str) -> bool {
    matches!(cmd, "theme.next" | "theme.back" | "window.close" | "window.minimize" | "app.add_folder")
}

/// Commands that change which mods run or wipe the user's setup; only the user may trigger them.
fn mod_may_not_run(cmd: &str) -> bool {
    matches!(cmd, "app.reset" | "window.reload" | "theme.clone" | "layout.clone" | "theme.switch" | "theme.reset")
        || (cmd.starts_with("mod.") && cmd != "mod.open")
}
