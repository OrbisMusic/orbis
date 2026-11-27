use anyhow::Result;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

const MAX_WATCHER_QUEUE: usize = 256;

/// Watches `decks/` via macOS `FSEvents` (`notify`) for live hot-reload of layouts, themes, and JS widgets.
pub struct DeckHotWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<PathBuf>,
}

impl DeckHotWatcher {
    pub fn start(decks_dir: &Path) -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(MAX_WATCHER_QUEUE);
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res
                && matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_))
            {
                for p in ev.paths {
                    if matches!(p.extension().and_then(|e| e.to_str()), Some("json" | "js")) {
                        let _ = tx.try_send(p);
                    }
                }
            }
        })?;
        watcher.watch(decks_dir, RecursiveMode::Recursive)?;
        Ok(Self { _watcher: watcher, rx })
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
