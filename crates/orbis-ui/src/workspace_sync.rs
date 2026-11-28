//! `~/.config/orbis-music/` lifecycle: startup sync, fonts, live reload, and the Escape Hatch reset.

use crate::shell_state::{ShellHostState, installed_mods, mount_specs};
use anyhow::Result;
use orbis_control::TokioRuntimeHost;
use orbis_deck::{
    ComposedWorkspace, HomeChangeKind, OrbisHome, SHIPPED_ASSETS, SharedStore, UserSettings,
    load_keymap_or_last_good, load_settings_or_last_good, migrate_legacy_theme_id,
    register_custom_font, resolve_home_dir, resolve_workspace, save_settings_atomic,
    sync_shipped_workspace, write_agent_docs,
};
use orbis_shell::{CapabilityEnforcer, ModMountSpec, OrbisHostSnapshot, ShellRuntime};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Startup: open the home, sync shipped files, regenerate agent docs, register fonts, migrate theme.
/// Returns the home plus the paths of user edits rescued to `<name>-edited`.
pub fn startup_sync(legacy_theme: &str) -> (Option<OrbisHome>, Vec<String>) {
    let Ok(home) = OrbisHome::open(resolve_home_dir()) else {
        return (None, Vec::new());
    };
    let rescued = sync_shipped_workspace(&home, SHIPPED_ASSETS)
        .map(|r| r.rescued)
        .unwrap_or_default();
    let _ = write_agent_docs(&home);
    migrate_session_theme(&home, legacy_theme);
    register_bundled_fonts(&home);
    (Some(home), rescued)
}

/// One-time move of the SQLite `session.theme` into a fresh `settings.json` (never overwrites).
pub fn migrate_session_theme(home: &OrbisHome, legacy_theme: &str) {
    if home.paths().settings.exists() {
        return;
    }
    let settings = UserSettings {
        theme: migrate_legacy_theme_id(legacy_theme).into(),
        ..UserSettings::default()
    };
    let _ = save_settings_atomic(home, &settings);
}

/// Registers `fonts/*.{ttf,otf}` and `mods/*/fonts/*.{ttf,otf}` with CoreText (process scope).
pub fn register_bundled_fonts(home: &OrbisHome) -> usize {
    let p = home.paths();
    let mut dirs = vec![p.fonts.clone()];
    if let Ok(mods) = fs::read_dir(&p.mods) {
        dirs.extend(mods.flatten().map(|e| e.path().join("fonts")));
    }
    dirs.iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .filter(|f| is_font(f) && register_custom_font(f))
        .count()
}

/// Escape Hatch: moves the active theme, its layout + `.state/`, and `keys.json` aside to
/// `*.reset-<ts>`, then points `settings.json` back at `studio-reference`. Returns moved paths.
///
/// # Errors
/// Fails when a rename or the `settings.json` write fails.
pub fn reset_workspace_safe(home: &OrbisHome, layout_slug: &str) -> Result<Vec<PathBuf>> {
    let p = home.paths();
    let raw = fs::read(&p.settings).unwrap_or_default();
    let parsed = serde_json::from_slice::<UserSettings>(&raw).ok();
    let theme = parsed
        .as_ref()
        .map_or("studio-reference", |s| s.theme.as_str());
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Untouched shipped files are not personal edits; moving them aside only churns the sync.
    let unshipped = |rel: String, path: PathBuf| {
        let pristine = orbis_deck::shipped_bytes(&rel)
            .is_some_and(|b| fs::read(&path).ok().as_deref() == Some(b));
        (!pristine).then_some(path)
    };
    let mut candidates: Vec<PathBuf> = [
        unshipped(
            format!("themes/{theme}.json"),
            p.themes.join(format!("{theme}.json")),
        ),
        unshipped(
            format!("layouts/{layout_slug}.json"),
            p.layouts.join(format!("{layout_slug}.json")),
        ),
    ]
    .into_iter()
    .flatten()
    .chain([
        p.layout_state.join(format!("{layout_slug}.json")),
        p.keys.clone(),
    ])
    .collect();
    if parsed.is_none() {
        candidates.push(p.settings.clone());
    }
    let mut moved = Vec::new();
    for path in candidates.into_iter().filter(|f| f.is_file()) {
        let aside = PathBuf::from(format!("{}.reset-{ts}", path.display()));
        fs::rename(&path, &aside)?;
        moved.push(aside);
    }
    let settings = UserSettings {
        theme: "studio-reference".into(),
        ..parsed.unwrap_or_default()
    };
    save_settings_atomic(home, &settings)?;
    Ok(moved)
}

impl ShellHostState {
    /// Loads settings, keys, and the composed workspace from `home` (built-in when `None`).
    pub fn open(home: Option<OrbisHome>, is_light: bool) -> Self {
        let mut st = Self::with(
            ComposedWorkspace::studio_reference(is_light),
            home,
            is_light,
        );
        if st.home.is_some() {
            st.reload(&OrbisHostSnapshot::default());
        }
        st
    }

    /// Re-reads everything; each file that fails keeps its last good version (and writes `.error`).
    pub fn reload(&mut self, snap: &OrbisHostSnapshot) {
        let Some(home) = self.home.clone() else {
            return;
        };
        self.settings = load_settings_or_last_good(&home, &self.settings);
        self.keymap = load_keymap_or_last_good(&home, &self.keymap);
        self.zoom = self.settings.zoom;
        let mods = installed_mods(&home);
        let ws = resolve_workspace(
            &home,
            &self.settings,
            self.is_light,
            &mods,
            Some(&self.workspace),
        );
        self.workspace = ws;
        if let Some(rt) = self.runtime.as_mut() {
            rt.set_settings(self.settings.clone());
        }
        self.sync_runtime(snap);
    }

    /// Applies debounced watcher changes; mods hot-reload in place, keeping last good VMs.
    pub fn apply_changes(&mut self, changes: &[HomeChangeKind], snap: &OrbisHostSnapshot) {
        let Some(home) = self.home.clone() else {
            return;
        };
        for change in changes {
            match change {
                HomeChangeKind::Keys => {
                    self.keymap = load_keymap_or_last_good(&home, &self.keymap);
                }
                HomeChangeKind::Mod(name) => {
                    register_bundled_fonts(&home);
                    if let Some(rt) = self.runtime.as_mut() {
                        let _ = rt.reload_mod(name, snap);
                    }
                }
                HomeChangeKind::Asset(path) if is_font(path) => {
                    register_bundled_fonts(&home);
                }
                _ => {}
            }
        }
        if changes
            .iter()
            .any(|c| !matches!(c, HomeChangeKind::Keys | HomeChangeKind::Asset(_)))
        {
            self.reload(snap);
        }
    }

    /// Reconciles mod mounts (layout, docks, overlays); boots the runtime on first mod.
    pub(crate) fn sync_runtime(&mut self, snap: &OrbisHostSnapshot) {
        let mut specs = mount_specs(&self.workspace);
        specs.extend(self.overlays.iter().map(|(id, name, props)| ModMountSpec {
            mount_key: format!("overlay:{id}"),
            mod_name: name.clone(),
            props: props.clone(),
        }));
        if self.runtime.is_none()
            && !specs.is_empty()
            && let Some(home) = self.home.clone()
        {
            let enforcer = Arc::new(CapabilityEnforcer::new(home.clone()));
            let tokio = TokioRuntimeHost::start().ok().map(Arc::new);
            let mut rt =
                ShellRuntime::with_tokio(home.clone(), enforcer, tokio, self.settings.clone());
            rt.set_shared_store(SharedStore::load(&home.paths().shared));
            self.runtime = Some(rt);
        }
        if let Some(rt) = self.runtime.as_mut() {
            rt.sync_mounts(&specs, snap);
        }
        self.trees
            .retain(|k, _| specs.iter().any(|s| &s.mount_key == k));
        self.mounts = specs;
    }

    /// Keymap lookup for `chord` (escape hatches > mod > theme > player > global).
    pub fn resolve_key(
        &self,
        chord: &str,
        in_player: bool,
    ) -> Option<orbis_deck::KeyBindingAction> {
        let focused = self
            .focused_mod
            .as_deref()
            .and_then(|k| self.mod_name_of(k));
        orbis_deck::resolve_key_action(
            &self.keymap,
            chord,
            &self.workspace.theme.id,
            focused,
            in_player,
        )
    }

    /// `window.reload`: re-reads every config file and re-registers bundled fonts.
    pub fn reload_all(&mut self, snap: &OrbisHostSnapshot) -> serde_json::Value {
        self.reload(snap);
        if let Some(home) = &self.home {
            register_bundled_fonts(home);
        }
        json!({ "theme": self.workspace.theme.id, "layout": self.workspace.layout.id })
    }
}

fn is_font(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf"))
}
