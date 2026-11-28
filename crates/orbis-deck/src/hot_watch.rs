use crate::config_home::{OrbisHome, valid_slug};
use anyhow::Result;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

/// Watches `decks/` via macOS `FSEvents` (`notify`) for live hot-reload of layouts, themes, and JS widgets.
pub struct DeckHotWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<PathBuf>,
}

impl DeckHotWatcher {
    pub fn start(decks_dir: &Path) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
        })?;
        watcher.watch(decks_dir, RecursiveMode::Recursive)?;
        Ok(Self {
            _watcher: watcher,
            rx,
        })
    }

    pub fn drain_changes(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        while let Ok(p) = self.rx.try_recv() {
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        paths
    }
}

/// Classified user-config change inside `~/.config/orbis-music/`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HomeChangeKind {
    Settings,
    Keys,
    Layout(String),
    Theme(String),
    Mod(String),
    Asset(PathBuf),
}

/// Maps a changed filesystem path inside `home_root` to a [`HomeChangeKind`], or returns `None`
/// for generated, internal, diagnostic, or temporary files.
pub fn classify_home_path(home_root: &Path, path: &Path) -> Option<HomeChangeKind> {
    let rel = strip_home_prefix(home_root, path)?;
    let mut comps = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(os) => comps.push(os.to_str()?),
            _ => return None,
        }
    }
    if comps.is_empty() || comps.iter().any(|c| c.starts_with('.')) {
        return None;
    }

    let file_name = *comps.last()?;
    if is_ignored_filename(file_name) {
        return None;
    }

    match comps.as_slice() {
        ["settings.json"] => Some(HomeChangeKind::Settings),
        ["keys.json"] => Some(HomeChangeKind::Keys),
        ["AGENTS.md" | "AGENTS.local.md" | "installed.json" | "shared.json" | "ui.sock"] => None,
        ["data", ..] => None,
        ["layouts"] | ["themes"] | ["mods"] | ["fonts"] => None,
        ["layouts", file] => json_slug(file).map(HomeChangeKind::Layout),
        ["themes", file] => json_slug(file).map(HomeChangeKind::Theme),
        ["mods", name, _, ..] if valid_slug(name) => Some(HomeChangeKind::Mod((*name).to_string())),
        ["layouts", ..] | ["themes", ..] | ["mods", ..] => None,
        _ => (!path.is_dir()).then_some(HomeChangeKind::Asset(rel)),
    }
}

fn strip_home_prefix(home_root: &Path, path: &Path) -> Option<PathBuf> {
    if let Ok(rel) = path.strip_prefix(home_root) {
        return Some(rel.to_path_buf());
    }
    let canon_root = fs::canonicalize(home_root).ok()?;
    if let Ok(rel) = path.strip_prefix(&canon_root) {
        return Some(rel.to_path_buf());
    }
    let canon_path = fs::canonicalize(path).ok()?;
    canon_path
        .strip_prefix(&canon_root)
        .ok()
        .map(Path::to_path_buf)
}

fn is_ignored_filename(name: &str) -> bool {
    name.ends_with(".error")
        || name.ends_with(".d.ts")
        || name.ends_with(".swp")
        || name.ends_with(".tmp")
        || name.ends_with('~')
        || name.contains(".corrupt-")
        || name.contains(".reset-")
}

fn json_slug(file: &str) -> Option<String> {
    let stem = file.strip_suffix(".json")?;
    valid_slug(stem).then(|| stem.to_string())
}

/// Watches `~/.config/orbis-music/` recursively and deduplicates classified live-reload events.
pub struct HomeHotWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<PathBuf>,
    root: PathBuf,
    canonical_root: Option<PathBuf>,
}

impl HomeHotWatcher {
    /// Starts a recursive filesystem watcher on `home.paths().root`.
    ///
    /// # Errors
    /// Returns an error if initializing the `notify` watcher or registering the watch root fails.
    pub fn start(home: &OrbisHome) -> Result<Self> {
        Self::start_with_wake(home, || {})
    }

    /// Like [`Self::start`], but calls `wake` on every raw event so an event loop can sleep at 0Hz.
    ///
    /// # Errors
    /// Returns an error if initializing the `notify` watcher or registering the watch root fails.
    pub fn start_with_wake(home: &OrbisHome, wake: impl Fn() + Send + 'static) -> Result<Self> {
        let root = home.paths().root.clone();
        let canonical_root = fs::canonicalize(&root).ok();
        let watch_target = canonical_root.as_deref().unwrap_or(&root);

        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res
                && !matches!(ev.kind, EventKind::Access(_))
            {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
                wake();
            }
        })?;
        watcher.watch(watch_target, RecursiveMode::Recursive)?;
        Ok(Self {
            _watcher: watcher,
            rx,
            root,
            canonical_root,
        })
    }

    /// Drains all pending filesystem events, ignores internal files, and deduplicates changes.
    pub fn drain_classified(&self) -> Vec<HomeChangeKind> {
        let mut out = Vec::new();
        while let Ok(path) = self.rx.try_recv() {
            let classified = classify_home_path(&self.root, &path).or_else(|| {
                self.canonical_root
                    .as_deref()
                    .and_then(|cr| classify_home_path(cr, &path))
            });
            if let Some(kind) = classified
                && !out.contains(&kind)
            {
                out.push(kind);
            }
        }
        out
    }
}
