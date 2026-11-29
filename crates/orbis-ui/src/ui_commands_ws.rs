//! Workspace-level UI commands (`theme.*`, `layout.*`, `mod.*`, `overlay.*`, `window.*`, zoom).

use crate::shell_logic::persist_divider_size;
use crate::shell_state::ShellHostState;
use orbis_deck::{
    LayoutNodeV2, OrbisHome, StackActive, ThemePack, UserSettings, ZOOM_MAX, ZOOM_MIN,
    load_layout_click_state, save_layout_click_state, save_settings_atomic,
    studio_reference_layout_v2,
};
use orbis_shell::OrbisHostSnapshot;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

type CmdResult = Result<Value, String>;

fn arg<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

impl ShellHostState {
    /// Runs a workspace command; `None` when `cmd` is not one (app/core commands live elsewhere).
    pub fn run_workspace_command(
        &mut self,
        cmd: &str,
        args: &Value,
        snap: &OrbisHostSnapshot,
    ) -> Option<CmdResult> {
        let group = cmd.split('.').next().unwrap_or_default();
        if !matches!(group, "theme" | "layout" | "mod" | "overlay" | "window")
            && !cmd.starts_with("app.zoom")
            || cmd == "window.resize"
        {
            return None;
        }
        let Some(home) = self.home.clone() else {
            return Some(Err(format!("{cmd}: no config home is active")));
        };
        Some(self.run_ws(&home, cmd, args, snap))
    }

    fn run_ws(
        &mut self,
        home: &OrbisHome,
        cmd: &str,
        a: &Value,
        snap: &OrbisHostSnapshot,
    ) -> CmdResult {
        let edit = |st: &mut Self, f: &dyn Fn(&mut UserSettings)| -> CmdResult {
            let mut next = st.settings.clone();
            f(&mut next);
            save_settings_atomic(home, &next).map_err(|e| format!("{cmd}: {e:#}"))?;
            st.reload(snap);
            Ok(json!({ "theme": st.workspace.theme.id, "zoom": st.zoom }))
        };
        let zoom_step = a.get("step").and_then(Value::as_f64).unwrap_or(0.1) as f32;
        match cmd {
            "theme.switch" => edit(self, &|s| s.theme = arg(a, "id").into()),
            "theme.reset" => edit(self, &|s| s.theme = "studio-reference".into()),
            "app.zoom_in" => edit(self, &|s| s.zoom = (s.zoom + zoom_step).min(ZOOM_MAX)),
            "app.zoom_out" => edit(self, &|s| s.zoom = (s.zoom - zoom_step).max(ZOOM_MIN)),
            "app.zoom_reset" => edit(self, &|s| s.zoom = 1.0),
            "mod.enable" | "mod.disable" => {
                let (name, on) = (arg(a, "name").to_string(), cmd == "mod.enable");
                edit(self, &|s| {
                    s.mods.enable.retain(|m| *m != name);
                    s.mods.disable.retain(|m| *m != name);
                    let list = if on {
                        &mut s.mods.enable
                    } else {
                        &mut s.mods.disable
                    };
                    list.push(name.clone());
                })
            }
            "theme.clone" => {
                let src = a
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or(&self.settings.theme);
                let from = home.paths().themes.join(format!("{src}.json"));
                let fallback = (src == "studio-reference")
                    .then(|| ThemePack::studio_reference())
                    .map(|mut t| {
                        t.id = arg(a, "slug").into();
                        serde_json::to_vec_pretty(&t).unwrap_or_default()
                    });
                clone_json(&from, &home.paths().themes, arg(a, "slug"), fallback)
            }
            "layout.clone" => {
                let src = a
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or(&self.workspace.layout_state_slug);
                let from = home.paths().layouts.join(format!("{src}.json"));
                let fallback = (src == "studio-reference").then(|| {
                    serde_json::to_vec_pretty(&studio_reference_layout_v2()).unwrap_or_default()
                });
                clone_json(&from, &home.paths().layouts, arg(a, "slug"), fallback)
            }
            "layout.toggle" | "layout.show" | "layout.hide" => {
                self.set_hidden(home, cmd, arg(a, "node_id"))
            }
            "layout.resize" => {
                let size = a.get("size").and_then(Value::as_f64).unwrap_or_default() as f32;
                persist_divider_size(home, &mut self.workspace, arg(a, "node_id"), size)
                    .map(|v| json!({ "size": v }))
                    .map_err(|e| format!("{cmd}: {e:#}"))
            }
            "layout.select" => self.select_stack(home, arg(a, "stack_id"), &a["active"]),
            "layout.reset" => {
                let slug = &self.workspace.layout_state_slug;
                let _ = fs::remove_file(home.paths().layout_state.join(format!("{slug}.json")));
                self.reload(snap);
                Ok(json!({ "layout": self.workspace.layout.id }))
            }
            "mod.open" => {
                let name = arg(a, "name").to_string();
                if self.settings.mods.disable.iter().any(|d| *d == name) {
                    return Err(format!("mod.open: {name} is disabled"));
                }
                self.overlays.retain(|(id, _, _)| *id != name);
                let props = a.get("props").cloned().unwrap_or_else(|| json!({}));
                self.overlays.push((name.clone(), name.clone(), props));
                self.sync_runtime(snap);
                Ok(json!({ "overlay": name }))
            }
            "overlay.close" => {
                let closed = match a.get("id").and_then(Value::as_str) {
                    Some(id) => self.overlays.iter().position(|(o, _, _)| o == id),
                    None => self.overlays.len().checked_sub(1),
                }
                .map(|i| self.overlays.remove(i).0);
                self.sync_runtime(snap);
                Ok(json!({ "closed": closed }))
            }
            "mod.reload" => {
                let names: Vec<String> = match a.get("name").and_then(Value::as_str) {
                    Some(n) => vec![n.to_string()],
                    None => self.mounts.iter().map(|m| m.mod_name.clone()).collect(),
                };
                let mut errors = Vec::new();
                for n in &names {
                    if let Some(Err(e)) = self.runtime.as_mut().map(|rt| rt.reload_mod(n, snap)) {
                        errors.push(format!("{n}: {e}"));
                    }
                }
                self.reload(snap);
                if errors.is_empty() {
                    Ok(json!({ "reloaded": names }))
                } else {
                    Err(errors.join("; "))
                }
            }
            "mod.clone" => clone_mod(home, arg(a, "name"), arg(a, "slug")),
            "window.reload" => Ok(self.reload_all(snap)),
            _ => Err(format!("unknown command: {cmd}")),
        }
    }

    fn set_hidden(&mut self, home: &OrbisHome, cmd: &str, id: &str) -> CmdResult {
        let layout = &mut self.workspace.layout;
        let hidden = match layout.root.find_by_id_mut(id) {
            Some(node) => &mut node.props_mut().hidden,
            None => match layout.floating.iter_mut().find(|f| f.id == id) {
                Some(f) => &mut f.hidden,
                None => return Err(format!("{cmd}: no layout node {id:?}")),
            },
        };
        *hidden = match cmd {
            "layout.show" => false,
            "layout.hide" => true,
            _ => !*hidden,
        };
        let value = *hidden;
        self.save_clicks(home, |s| {
            s.hidden.insert(id.to_string(), value);
        })?;
        Ok(json!({ "node_id": id, "hidden": value }))
    }

    fn select_stack(&mut self, home: &OrbisHome, id: &str, active: &Value) -> CmdResult {
        let pick = match active {
            Value::Number(n) => StackActive::Index(n.as_u64().unwrap_or_default() as usize),
            Value::String(s) => StackActive::Id(s.clone()),
            _ => return Err("layout.select: 'active' must be a string or index".into()),
        };
        match self.workspace.layout.root.find_by_id_mut(id) {
            Some(LayoutNodeV2::Stack { active, .. }) => *active = Some(pick.clone()),
            _ => return Err(format!("layout.select: no stack {id:?}")),
        }
        self.save_clicks(home, |s| {
            s.stack_active.insert(id.to_string(), pick.clone());
        })?;
        Ok(json!({ "stack_id": id, "active": active }))
    }

    fn save_clicks(
        &self,
        home: &OrbisHome,
        f: impl FnOnce(&mut orbis_deck::LayoutClickState),
    ) -> Result<(), String> {
        let slug = &self.workspace.layout_state_slug;
        let mut state = load_layout_click_state(home, slug).unwrap_or_default();
        f(&mut state);
        state.source_hash = self.workspace.layout_hash.clone();
        save_layout_click_state(home, slug, &state).map_err(|e| format!("{e:#}"))
    }
}

fn clone_json(from: &Path, dir: &Path, slug: &str, fallback: Option<Vec<u8>>) -> CmdResult {
    let to = dir.join(format!("{slug}.json"));
    if to.exists() {
        return Err(format!("{} already exists", to.display()));
    }
    let bytes = match fs::read(from) {
        Ok(b) => b,
        Err(e) => fallback.ok_or_else(|| format!("read {}: {e}", from.display()))?,
    };
    orbis_deck::write_atomic(&to, &bytes).map_err(|e| format!("{e:#}"))?;
    Ok(json!({ "path": to }))
}

fn clone_mod(home: &OrbisHome, name: &str, slug: &str) -> CmdResult {
    let (from, to) = (home.paths().mods.join(name), home.paths().mods.join(slug));
    if to.exists() || !from.is_dir() {
        return Err(format!("mod.clone: cannot clone {name:?} to {slug:?}"));
    }
    copy_dir(&from, &to).map_err(|e| format!("mod.clone: {e}"))?;
    let manifest = to.join("mod.json");
    let mut v: Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap_or_default()).unwrap_or_default();
    if v.is_object() {
        v["name"] = json!(slug);
        let bytes = serde_json::to_vec_pretty(&v).unwrap_or_default();
        orbis_deck::write_atomic(&manifest, &bytes).map_err(|e| format!("{e:#}"))?;
    }
    Ok(json!({ "path": to }))
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)?.flatten() {
        let dest = to.join(e.file_name());
        let ft = e.file_type()?;
        // fs::copy follows symlinks: a `k -> ~/.ssh/id_rsa` link in a mod would become a readable regular file.
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else {
            fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}
