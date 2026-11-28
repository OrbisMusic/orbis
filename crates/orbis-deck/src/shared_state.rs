use crate::config_home::write_atomic;
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Atomic key-value store backed by `shared.json` or `data/<mod>.json`.
#[derive(Debug, Clone)]
pub struct SharedStore {
    path: PathBuf,
    data: BTreeMap<String, Value>,
}

impl SharedStore {
    /// Loads JSON object state from `path`, backing up corrupt files without panicking.
    pub fn load(path: &Path) -> Self {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Self {
                    path: path.to_path_buf(),
                    data: BTreeMap::new(),
                };
            }
            Err(_) => {
                return Self {
                    path: path.to_path_buf(),
                    data: BTreeMap::new(),
                };
            }
        };

        match serde_json::from_slice::<BTreeMap<String, Value>>(&bytes) {
            Ok(data) => Self {
                path: path.to_path_buf(),
                data,
            },
            Err(_) => {
                backup_corrupt_file(path);
                Self {
                    path: path.to_path_buf(),
                    data: BTreeMap::new(),
                }
            }
        }
    }

    /// Returns the stored JSON value for `key`, if present.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.get(key)
    }

    /// Inserts or updates `key` and atomically persists the store to disk.
    ///
    /// # Errors
    /// Returns an error if serialization or atomic persistence fails; in-memory state is rolled back.
    pub fn set_and_save(&mut self, key: String, val: Value) -> Result<()> {
        let prev = self.data.insert(key.clone(), val);
        let write_res = serde_json::to_vec_pretty(&self.data)
            .context("serialize shared state")
            .and_then(|bytes| write_atomic(&self.path, &bytes));
        if let Err(err) = write_res {
            match prev {
                Some(old) => {
                    self.data.insert(key, old);
                }
                None => {
                    self.data.remove(&key);
                }
            }
            return Err(err);
        }
        Ok(())
    }
}

fn backup_corrupt_file(path: &Path) {
    let Some(parent) = path.parent() else {
        return;
    };
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let base = parent.join(format!("{file_name}.corrupt-{secs}"));
    let target = if !base.exists() {
        base
    } else {
        let mut idx = 1u64;
        loop {
            let candidate = parent.join(format!("{file_name}.corrupt-{secs}-{idx}"));
            if !candidate.exists() {
                break candidate;
            }
            idx += 1;
        }
    };
    let _ = fs::rename(path, target);
}
