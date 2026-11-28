use anyhow::Result;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

const MAX_WATCHER_QUEUE: usize = 256;

/// Watches `decks/` via macOS `FSEvents` (`notify`) for live hot-reload of layouts, themes, and JS widgets.
/// Only files under the active deck's directory (see [`DeckHotWatcher::set_active_dir`]) are reported.
pub struct DeckHotWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<PathBuf>,
    active_dir: Arc<Mutex<Option<PathBuf>>>,
}

fn is_reload_path(p: &Path, active_dir: Option<&Path>) -> bool {
    active_dir.is_some_and(|dir| p.starts_with(dir))
        && matches!(p.extension().and_then(|e| e.to_str()), Some("json" | "js"))
}

impl DeckHotWatcher {
    pub fn start(decks_dir: &Path) -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(MAX_WATCHER_QUEUE);
        let active_dir: Arc<Mutex<Option<PathBuf>>> = Arc::default();
        let active = Arc::clone(&active_dir);
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res
                && matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_))
                && let Ok(dir) = active.lock()
            {
                for p in ev.paths {
                    if is_reload_path(&p, dir.as_deref()) {
                        let _ = tx.try_send(p);
                    }
                }
            }
        })?;
        watcher.watch(decks_dir, RecursiveMode::Recursive)?;
        Ok(Self { _watcher: watcher, rx, active_dir })
    }

    /// Sets the active deck directory (`None` for built-in decks, which have no files to reload).
    pub fn set_active_dir(&self, dir: Option<&Path>) {
        // FSEvents reports canonical paths (e.g. /private/var), so compare against the canonical form.
        let dir = dir.map(|d| d.canonicalize().unwrap_or_else(|_| d.to_path_buf()));
        if let Ok(mut g) = self.active_dir.lock() {
            *g = dir;
        }
    }

    pub fn drain_changes(&self) -> Vec<PathBuf> {
        let mut seen = HashSet::new();
        let mut paths = Vec::new();
        while let Ok(p) = self.rx.try_recv() {
            if seen.insert(p.clone()) {
                paths.push(p);
                if paths.len() >= MAX_WATCHER_QUEUE {
                    break;
                }
            }
        }
        paths
    }
}

#[cfg(test)]
mod tests {
    use super::is_reload_path;
    use std::path::Path;

    #[test]
    fn only_active_deck_files_trigger_reload() {
        let active = Path::new("/d/personal/mine");
        assert!(is_reload_path(Path::new("/d/personal/mine/theme.json"), Some(active)));
        assert!(!is_reload_path(Path::new("/d/personal/other/theme.json"), Some(active)));
        assert!(!is_reload_path(Path::new("/d/personal/mine-2/theme.json"), Some(active)));
        assert!(!is_reload_path(Path::new("/d/personal/mine/layout.tmp"), Some(active)));
        assert!(!is_reload_path(Path::new("/d/personal/mine/main.js"), None));
    }
}
