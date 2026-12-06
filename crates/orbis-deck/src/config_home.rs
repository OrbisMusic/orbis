use crate::error::{Context, Result};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SLUG_LEN: usize = 64;
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Returns `true` when `name` is a safe single-segment identifier (`[A-Za-z0-9_-]{1,64}`).
pub fn valid_slug(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_SLUG_LEN && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Resolves the Orbis root directory using `$ORBIS_HOME` > `~/.orbis`.
pub fn resolve_home_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
    resolve_home_dir_with(|key| std::env::var(key).ok(), home)
}

/// Pure testable variant of [`resolve_home_dir`] accepting an environment lookup closure and home directory.
/// Kept independent of `orbis-types` per the workspace crate graph; keep in sync with `orbis_types::paths`.
pub fn resolve_home_dir_with(env: impl Fn(&str) -> Option<String>, home: PathBuf) -> PathBuf {
    if let Some(dir) = env("ORBIS_HOME").filter(|s| !s.trim().is_empty()) {
        return PathBuf::from(dir);
    }
    home.join(".orbis")
}

/// Canonical paths inside `~/.orbis/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomePaths {
    pub root: PathBuf,
    pub settings: PathBuf,
    pub keys: PathBuf,
    pub shared: PathBuf,
    pub installed: PathBuf,
    pub agents_md: PathBuf,
    pub orbis_dts: PathBuf,
    pub orbis_ui_dts: PathBuf,
    pub layouts: PathBuf,
    pub layout_state: PathBuf,
    pub mods: PathBuf,
    pub themes: PathBuf,
    pub data: PathBuf,
    pub fonts: PathBuf,
    pub ui_sock: PathBuf,
}

impl HomePaths {
    /// Builds all standard paths relative to `root`.
    pub fn from_root(root: PathBuf) -> Self {
        let layouts = root.join("layouts");
        let layout_state = layouts.join(".state");
        Self {
            settings: root.join("settings.json"),
            keys: root.join("keys.json"),
            shared: root.join("shared.json"),
            installed: root.join("installed.json"),
            agents_md: root.join("AGENTS.md"),
            orbis_dts: root.join("orbis.d.ts"),
            orbis_ui_dts: root.join("orbis-ui.d.ts"),
            layouts,
            layout_state,
            mods: root.join("mods"),
            themes: root.join("themes"),
            data: root.join("data"),
            fonts: root.join("fonts"),
            ui_sock: root.join("run").join("ui.sock"),
            root,
        }
    }
}

/// Manages the user config home directory structure and `.error` diagnostic files.
#[derive(Debug, Clone)]
pub struct OrbisHome {
    paths: HomePaths,
}

impl OrbisHome {
    /// Opens `root` and ensures all required config home subdirectories exist.
    ///
    /// # Errors
    /// Returns an error if creating `root` or any standard subdirectory fails.
    pub fn open(root: PathBuf) -> Result<Self> {
        let paths = HomePaths::from_root(root);
        for dir in [&paths.root, &paths.layouts, &paths.layout_state, &paths.mods, &paths.themes, &paths.data, &paths.fonts] {
            fs::create_dir_all(dir).with_context(|| format!("create config dir {}", dir.display()))?;
        }
        Ok(Self { paths })
    }

    /// Returns the resolved paths for this config home.
    pub fn paths(&self) -> &HomePaths {
        &self.paths
    }

    /// Atomically writes `<root>/<stem>.error` with `msg`, ignoring path-traversal stems.
    pub fn write_error_file(&self, stem: &str, msg: &str) {
        let Some(path) = self.error_file_path(stem) else {
            return;
        };
        let _ = write_atomic(&path, msg.as_bytes());
    }

    /// Removes `<root>/<stem>.error` if it exists, ignoring missing files and invalid stems.
    pub fn clear_error_file(&self, stem: &str) {
        let Some(path) = self.error_file_path(stem) else {
            return;
        };
        let _ = fs::remove_file(path);
    }

    fn error_file_path(&self, stem: &str) -> Option<PathBuf> {
        if stem.is_empty() || stem.contains('\0') || stem.contains('\\') {
            return None;
        }
        let rel = Path::new(stem);
        if rel.is_absolute() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return None;
        }
        Some(self.paths.root.join(format!("{stem}.error")))
    }
}

/// Writes `bytes` atomically via a unique same-directory `.tmp-*` file and `fs::rename`.
///
/// # Errors
/// Returns an error if creating the parent directory, writing/syncing the temp file, or renaming fails.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_with(path, bytes, true)
}

/// [`write_atomic`] without the flush to disk: the rename is still atomic, but a power cut can leave the file empty. For
/// UI state written while the user drags or clicks (settings, layout), where a full flush (5-50 ms on macOS) would miss the frame.
///
/// # Errors
/// Same as [`write_atomic`].
pub fn write_atomic_relaxed(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_with(path, bytes, false)
}

fn write_atomic_with(path: &Path, bytes: &[u8], durable: bool) -> Result<()> {
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).with_context(|| format!("create parent dir {}", parent.display()))?;

    let pid = std::process::id();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".tmp-{pid}-{nanos}-{seq}"));

    let write_res = (|| -> Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp_path).with_context(|| format!("create temp file {}", tmp_path.display()))?;
        file.write_all(bytes)?;
        if durable {
            file.sync_all()?;
        }
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err).with_context(|| format!("rename temp file {} -> {}", tmp_path.display(), path.display()));
    }
    Ok(())
}
