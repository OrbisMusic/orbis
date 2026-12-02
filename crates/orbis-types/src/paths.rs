//! Canonical `~/.orbis/` directory layout for configuration, database, caches, runtime sockets, and backups.

use std::path::{Path, PathBuf};

/// Resolves the Orbis root directory using `$ORBIS_HOME` > `~/.orbis`.
pub fn resolve_home_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
    resolve_home_dir_with(|key| std::env::var(key).ok(), home)
}

/// Pure testable variant of [`resolve_home_dir`] accepting an environment lookup closure and home directory.
pub fn resolve_home_dir_with(env: impl Fn(&str) -> Option<String>, home: PathBuf) -> PathBuf {
    if let Some(dir) = env("ORBIS_HOME").filter(|s| !s.trim().is_empty()) {
        return PathBuf::from(dir);
    }
    home.join(".orbis")
}

/// The app's unified root directory (`~/.orbis`, or `$ORBIS_HOME`).
pub fn app_support_dir() -> PathBuf {
    resolve_home_dir()
}

/// Canonical subdirectories and core files under an Orbis root (`~/.orbis`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrbisPaths {
    pub root: PathBuf,
    pub db_dir: PathBuf,
    pub db_file: PathBuf,
    pub search_idx: PathBuf,
    pub cache_dir: PathBuf,
    pub thumbs: PathBuf,
    pub online_thumbs: PathBuf,
    pub covers: PathBuf,
    pub artists: PathBuf,
    pub previews: PathBuf,
    pub state_dir: PathBuf,
    pub decks: PathBuf,
    pub remote_tls: PathBuf,
    pub run_dir: PathBuf,
    pub orbis_sock: PathBuf,
    pub ui_sock: PathBuf,
    pub backups: PathBuf,
    pub locales: PathBuf,
    pub visualizer_presets: PathBuf,
}

impl OrbisPaths {
    /// Builds all standard runtime and data paths relative to `root`.
    pub fn from_root(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();
        let db_dir = root.join("db");
        let cache_dir = root.join("cache");
        let state_dir = root.join("state");
        let run_dir = root.join("run");
        Self {
            db_file: db_dir.join("orbis.sqlite"),
            search_idx: db_dir.join("search_idx"),
            thumbs: cache_dir.join("thumbs"),
            online_thumbs: cache_dir.join("online-thumbs"),
            covers: cache_dir.join("covers"),
            artists: cache_dir.join("artists"),
            previews: cache_dir.join("previews"),
            decks: state_dir.join("decks"),
            remote_tls: state_dir.join("remote-tls"),
            orbis_sock: run_dir.join("orbis.sock"),
            ui_sock: run_dir.join("ui.sock"),
            backups: root.join("backups"),
            locales: root.join("locales"),
            visualizer_presets: root.join("visualizer-presets"),
            db_dir,
            cache_dir,
            state_dir,
            run_dir,
            root,
        }
    }

    /// Resolves [`OrbisPaths`] for the active [`app_support_dir`].
    pub fn current() -> Self {
        Self::from_root(app_support_dir())
    }
}

/// Default SQLite catalog path (`~/.orbis/db/orbis.sqlite`).
pub fn default_db_path() -> PathBuf {
    OrbisPaths::current().db_file
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn resolve_home_dir_respects_orbis_home_and_defaults_to_dot_orbis() {
        let home = PathBuf::from("/Users/tester");
        let custom = resolve_home_dir_with(|k| HashMap::from([("ORBIS_HOME", "/custom/orbis".to_string())]).get(k).cloned(), home.clone());
        assert_eq!(custom, PathBuf::from("/custom/orbis"));

        let blank = resolve_home_dir_with(|k| HashMap::from([("ORBIS_HOME", "   ".to_string())]).get(k).cloned(), home.clone());
        assert_eq!(blank, PathBuf::from("/Users/tester/.orbis"));

        let default = resolve_home_dir_with(|_| None, home);
        assert_eq!(default, PathBuf::from("/Users/tester/.orbis"));
    }

    #[test]
    fn orbis_paths_groups_db_cache_state_and_run_cleanly() {
        let p = OrbisPaths::from_root("/Users/tester/.orbis");
        assert_eq!(p.db_file, PathBuf::from("/Users/tester/.orbis/db/orbis.sqlite"));
        assert_eq!(p.search_idx, PathBuf::from("/Users/tester/.orbis/db/search_idx"));
        assert_eq!(p.thumbs, PathBuf::from("/Users/tester/.orbis/cache/thumbs"));
        assert_eq!(p.previews, PathBuf::from("/Users/tester/.orbis/cache/previews"));
        assert_eq!(p.decks, PathBuf::from("/Users/tester/.orbis/state/decks"));
        assert_eq!(p.remote_tls, PathBuf::from("/Users/tester/.orbis/state/remote-tls"));
        assert_eq!(p.orbis_sock, PathBuf::from("/Users/tester/.orbis/run/orbis.sock"));
        assert_eq!(p.ui_sock, PathBuf::from("/Users/tester/.orbis/run/ui.sock"));
    }
}
