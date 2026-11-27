use anyhow::Result;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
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
        Ok(Self { _watcher: watcher, rx })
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
