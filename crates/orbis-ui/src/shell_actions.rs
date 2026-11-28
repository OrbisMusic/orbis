//! `OrbisApp` glue for the shell host: per-frame prep, host snapshot, and mod actions.

use crate::deck_materializer::apply_deck_theme;
use crate::mini_player::set_traffic_lights_visible;
use crate::shell_host::{settings_as_modal, tree_has_slot};
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::toast::ToastKind;
use gpui::{Context, CursorStyle, Window};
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
    pub(crate) fn prepare_shell_frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ShellFrame {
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
        if self.audio.is_playing() {
            self.session.elapsed = self.audio.elapsed();
        }
        let snap = self.shell_snapshot();
        self.shell.render_trees(&snap);
        let vp = window.viewport_size();
        let size = (f32::from(vp.width), f32::from(vp.height));
        if self.shell.viewport != size {
            self.shell.viewport = size;
            let zoom = self.shell.zoom.max(0.1);
            let payload = json!({ "w": size.0 / zoom, "h": size.1 / zoom });
            // shortcut: size_change fires on window resize, not per-element bounds changes.
            self.shell_window_event(None, "size_change", payload, cx);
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
        let id_hash = cur.map_or(0, |t| t.id.bytes().fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))));
        snap.revision =
            id_hash ^ (secs << 1) ^ u64::from(playing) ^ (u64::from(self.session.volume) << 40);
        snap
    }

    pub(crate) fn shell_dispatch(
        &mut self,
        key: &str,
        handler: u32,
        payload: Value,
        cx: &mut Context<Self>,
    ) {
        let actions = match self.shell.runtime_mut() {
            Some(rt) => rt.dispatch_event(key, handler, payload),
            None => return,
        };
        self.apply_mod_actions(actions, cx);
    }

    /// Fires mod timers and settles async I/O; returns `true` when a redraw is needed.
    pub(crate) fn pump_shell(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(rt) = self.shell.runtime_mut() else {
            return false;
        };
        let mut actions = rt.tick_timers(Instant::now());
        actions.extend(rt.poll_async());
        actions.extend(rt.drain_actions());
        !actions.is_empty() && self.apply_mod_actions(actions, cx)
    }

    fn apply_mod_actions(
        &mut self,
        actions: Vec<ModActionRequest>,
        cx: &mut Context<Self>,
    ) -> bool {
        let dirty = !actions.is_empty();
        for action in actions {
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
                ModActionRequest::RunCommand { name, args } => {
                    let out = self.execute_ui_command(&name, args, cx);
                    if out["ok"] == false {
                        self.toasts
                            .push(ToastKind::Error, format!("{name}: {}", out["error"]));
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
                ModActionRequest::SetShared { .. } | ModActionRequest::NotifyRedraw => {}
            }
        }
        dirty
    }
}
