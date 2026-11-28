//! `OrbisApp` glue for the shell host: per-frame prep, host snapshot, and mod actions.

use crate::deck_materializer::apply_deck_theme;
use crate::mini_player::set_traffic_lights_visible;
use crate::shell_host::{settings_as_modal, tree_has_slot};
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::toast::ToastKind;
use gpui::{CursorStyle, Window};
use orbis_deck::{NativeSlot, TitlebarMode};
use orbis_shell::{ModActionRequest, OrbisHostSnapshot};
use serde_json::{Value, json};
use std::time::Instant;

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
            return Palette::from_resolved(&self.shell.workspace.theme);
        }
        let base = Palette::from_theme(self.session.theme, self.session.color_mode);
        let light = self.session.color_mode.is_light();
        apply_deck_theme(
            base,
            &self.active_deck_id,
            &self.engine_ui.deck_bundle.theme,
            light,
        )
    }

    /// Syncs traffic lights, re-renders dirty mod trees, and keeps frames coming while animating.
    pub(crate) fn prepare_shell_frame(&mut self, window: &mut Window) -> ShellFrame {
        let tree = &self.shell.workspace.layout;
        let frame = ShellFrame {
            has_sidebar: tree_has_slot(&tree.root, NativeSlot::Sidebar),
            has_titlebar: tree_has_slot(&tree.root, NativeSlot::Titlebar),
            settings_modal: settings_as_modal(tree) && self.nav == ActiveNav::Settings,
        };
        let lights = tree.titlebar != TitlebarMode::None;
        if self.shell.traffic_lights != Some(lights) {
            self.shell.traffic_lights = Some(lights);
            set_traffic_lights_visible(lights);
        }
        let snap = self.shell_snapshot();
        self.shell.render_trees(&snap);
        if self.shell.has_live_motion() {
            window.request_animation_frame();
        }
        frame
    }

    pub(crate) fn resize_cursor(&self) -> Option<CursorStyle> {
        match &self.shell.drag {
            Some(d) if d.vertical => Some(CursorStyle::ResizeUpDown),
            Some(_) => Some(CursorStyle::ResizeLeftRight),
            None => self
                .resizing_sidebar
                .then_some(CursorStyle::ResizeLeftRight),
        }
    }

    /// Host snapshot handed to mods; `revision` changes only when visible playback state changes.
    pub(crate) fn shell_snapshot(&self) -> OrbisHostSnapshot {
        let cur = self.current_track();
        let playing = self.is_playing();
        let secs = self.session.elapsed as u64;
        let mut snap = OrbisHostSnapshot {
            playback: json!({
                "playing": playing,
                "elapsed": self.session.elapsed,
                "duration": cur.map_or(0.0, |t| t.duration),
                "volume": self.session.volume,
                "muted": self.session.muted,
            }),
            current_track: cur.map(|t| {
                json!({ "id": t.id, "title": t.title, "artist": t.artist,
                        "album": t.album, "duration": t.duration })
            }),
            ..OrbisHostSnapshot::default()
        };
        let id_hash = cur.map_or(0, |t| t.id.bytes().fold(0u64, |h, b| h * 31 + u64::from(b)));
        snap.revision =
            id_hash ^ (secs << 1) ^ u64::from(playing) ^ (u64::from(self.session.volume) << 40);
        snap
    }

    pub(crate) fn shell_dispatch(&mut self, key: &str, handler: u32, payload: Value) {
        let actions = match self.shell.runtime_mut() {
            Some(rt) => rt.dispatch_event(key, handler, payload),
            None => return,
        };
        self.apply_mod_actions(actions);
    }

    /// Fires mod timers and settles async I/O; returns `true` when a redraw is needed.
    pub(crate) fn pump_shell(&mut self) -> bool {
        let Some(rt) = self.shell.runtime_mut() else {
            return false;
        };
        let mut actions = rt.tick_timers(Instant::now());
        actions.extend(rt.poll_async());
        actions.extend(rt.drain_actions());
        !actions.is_empty() && self.apply_mod_actions(actions)
    }

    fn apply_mod_actions(&mut self, actions: Vec<ModActionRequest>) -> bool {
        for action in &actions {
            match action {
                ModActionRequest::Notify { title, body, level } => {
                    let kind = if level == "error" {
                        ToastKind::Error
                    } else {
                        ToastKind::Blank
                    };
                    let msg = body
                        .as_ref()
                        .map_or(title.clone(), |b| format!("{title}: {b}"));
                    self.toasts.push(kind, msg);
                }
                ModActionRequest::RunCommand { name, .. } if name == "app.settings" => {
                    self.open_settings();
                }
                // shortcut: other commands/overlays need `execute_ui_command` (plan Task 3).
                _ => {}
            }
        }
        !actions.is_empty()
    }
}
