//! Keyboard and window-level events for mods: keys.json dispatch, editable inputs, window hooks.

use crate::text_field::apply_text_key;
use crate::shell_state::FocusedInput;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, CursorStyle, IntoElement, KeyDownEvent, Keystroke, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, div,
};
use orbis_deck::normalize_chord;
use serde_json::{Value, json};

/// keys.json chord for a GPUI keystroke (`ctrl-alt-shift-cmd-<key>`).
pub fn keystroke_chord(ks: &Keystroke) -> String {
    let m = &ks.modifiers;
    let mut parts: Vec<&str> = Vec::new();
    for (on, label) in [
        (m.control, "ctrl"),
        (m.alt, "alt"),
        (m.shift, "shift"),
        (m.platform, "cmd"),
    ] {
        if on {
            parts.push(label);
        }
    }
    parts.push(&ks.key);
    let raw = parts.join("-");
    normalize_chord(&raw).unwrap_or(raw)
}

impl OrbisApp {
    /// Runs the keys.json binding for `ev` (most specific scope wins); `true` when consumed.
    pub(crate) fn dispatch_bound_key(
        &mut self,
        ev: &KeyDownEvent,
        in_player: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let chord = keystroke_chord(&ev.keystroke);
        let Some(action) = self.shell.resolve_key(&chord, in_player) else {
            return false;
        };
        let out = self.execute_ui_command(&action.command, action.args, cx);
        if out["ok"] == false {
            self.toast_error(format!(
                "{chord}: {}",
                out["error"].as_str().unwrap_or("failed")
            ));
        }
        true
    }

    /// Feeds keystrokes to the focused mod input, or forwards them to the focused mod's
    /// `on_key_down` handlers. Returns `true` only when a mod input consumed the key.
    pub(crate) fn handle_mod_input_key(
        &mut self,
        ev: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = ev.keystroke.key.clone();
        let payload = |value: Option<&str>| json!({ "key": key, "chord": keystroke_chord(&ev.keystroke), "value": value });
        let m = &ev.keystroke.modifiers;
        if m.platform || m.control {
            return false;
        }
        let Some(mut inp) = self.shell.input.take() else {
            if let Some(focused) = self.shell.focused_mod.clone() {
                self.shell_window_event(Some(&focused), "key_down", payload(None), cx);
            }
            return false;
        };
        if key == "escape" {
            cx.notify();
            return true;
        }
        if apply_text_key(&mut inp.buf, ev, cx)
            && let Some(rt) = self.shell.runtime_mut()
        {
            rt.set_input_value(&inp.key, &inp.state_id, &inp.buf);
        }
        if let Some(id) = inp.key_down {
            self.shell_dispatch(&inp.key, id, payload(Some(&inp.buf)), cx);
        }
        self.shell.input = Some(inp);
        cx.notify();
        true
    }

    /// Dispatches a window-level mod event (`window_mouse_*`, `size_change`, `key_down`),
    /// optionally limited to one mount key.
    pub(crate) fn shell_window_event(
        &mut self,
        only: Option<&str>,
        name: &str,
        payload: Value,
        cx: &mut Context<Self>,
    ) {
        let targets: Vec<(String, u32)> = self
            .shell
            .listeners
            .iter()
            .filter(|(k, n, _)| *n == name && only.is_none_or(|o| o == k))
            .map(|(k, _, id)| (k.clone(), *id))
            .collect();
        for (key, id) in targets {
            self.shell_dispatch(&key, id, payload.clone(), cx);
        }
    }
}

/// Mod text input: shows the live buffer with a caret while focused; click to focus.
pub(crate) fn render_input(
    mut el: Stateful<gpui::Div>,
    c: &crate::shell_materializer::MatCtx,
    state_id: &str,
    placeholder: &Option<String>,
    value: &Option<String>,
    key_down: Option<u32>,
    cx: &mut Context<OrbisApp>,
) -> (Stateful<gpui::Div>, AnyElement) {
    let p: Palette = c.p;
    let focused = c
        .app
        .shell
        .input
        .as_ref()
        .filter(|i| i.key == c.key && i.state_id == state_id);
    let leaf = match (focused, value.as_deref().filter(|v| !v.is_empty())) {
        (Some(i), _) => div().child(format!("{}\u{258f}", i.buf)).into_any_element(),
        (None, Some(v)) => div().child(v.to_string()).into_any_element(),
        (None, None) => div()
            .text_color(p.muted)
            .child(placeholder.clone().unwrap_or_default())
            .into_any_element(),
    };
    let (key, sid, initial) = (
        c.key.to_string(),
        state_id.to_string(),
        value.clone().unwrap_or_default(),
    );
    el = el
        .cursor(CursorStyle::IBeam)
        .on_click(cx.listener(move |this, _, _, cx| {
            if this
                .shell
                .input
                .as_ref()
                .is_some_and(|i| i.key == key && i.state_id == sid)
            {
                return;
            }
            this.shell.input = Some(FocusedInput {
                key: key.clone(),
                state_id: sid.clone(),
                buf: initial.clone(),
                key_down,
            });
            this.shell.focused_mod = Some(key.clone());
            cx.notify();
        }));
    (el, leaf)
}
