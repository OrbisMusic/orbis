use crate::config_home::write_atomic;
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

/// Largest serialized `key + value` one `setShared` call may store (`64 KiB`).
pub const MAX_SHARED_VALUE_BYTES: usize = 64 * 1024;
/// Largest serialized total of all shared keys and values (`1 MiB`).
pub const MAX_SHARED_TOTAL_BYTES: usize = 1024 * 1024;

/// Serialized size of one shared entry, as counted against the caps above.
pub fn shared_entry_bytes(key: &str, val: &Value) -> usize {
    key.len() + serde_json::to_vec(val).map_or(usize::MAX / 2, |b| b.len())
}

type PersistJob = Box<dyn FnOnce() -> Option<Vec<u8>> + Send>;

/// Persists the newest submitted snapshot of one file on a background thread, skipping snapshots
/// superseded before they were written. Dropping it waits for the last write.
#[derive(Debug)]
pub struct BackgroundWriter {
    path: PathBuf,
    worker: Option<(mpsc::Sender<PersistJob>, thread::JoinHandle<()>)>,
}

impl BackgroundWriter {
    pub fn new(path: PathBuf) -> Self {
        Self { path, worker: None }
    }

    /// Queues `job` (serialization runs on the writer thread too); falls back to writing inline.
    pub fn submit(&mut self, job: impl FnOnce() -> Option<Vec<u8>> + Send + 'static) {
        if self.worker.is_none() {
            let (tx, rx) = mpsc::channel::<PersistJob>();
            let path = self.path.clone();
            let spawned = thread::Builder::new().name("orbis-persist".into()).spawn(move || {
                while let Ok(mut job) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        job = newer;
                    }
                    if let Some(bytes) = job() {
                        let _ = write_atomic(&path, &bytes);
                    }
                }
            });
            self.worker = spawned.ok().map(|h| (tx, h));
        }
        let job: PersistJob = Box::new(job);
        let job = match &self.worker {
            Some((tx, _)) => match tx.send(job) {
                Ok(()) => return,
                Err(mpsc::SendError(job)) => job,
            },
            None => job,
        };
        if let Some(bytes) = job() {
            let _ = write_atomic(&self.path, &bytes);
        }
    }
}

impl Drop for BackgroundWriter {
    fn drop(&mut self) {
        if let Some((tx, handle)) = self.worker.take() {
            drop(tx);
            let _ = handle.join();
        }
    }
}

/// Atomic key-value store backed by `shared.json` or `data/<mod>.json`.
#[derive(Debug)]
pub struct SharedStore {
    path: PathBuf,
    data: BTreeMap<String, Value>,
    bytes: usize,
    dirty: bool,
    writer: BackgroundWriter,
}

impl SharedStore {
    fn with_data(path: &Path, data: BTreeMap<String, Value>) -> Self {
        let bytes = data.iter().map(|(k, v)| shared_entry_bytes(k, v)).sum();
        Self {
            path: path.to_path_buf(),
            data,
            bytes,
            dirty: false,
            writer: BackgroundWriter::new(path.to_path_buf()),
        }
    }

    /// Loads JSON object state from `path`, backing up corrupt files without panicking.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::with_data(path, BTreeMap::new());
        };
        match serde_json::from_slice::<BTreeMap<String, Value>>(&bytes) {
            Ok(data) => Self::with_data(path, data),
            Err(_) => {
                backup_corrupt_file(path);
                Self::with_data(path, BTreeMap::new())
            }
        }
    }

    /// Returns the stored JSON value for `key`, if present.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.get(key)
    }

    /// Returns every stored entry.
    pub fn entries(&self) -> &BTreeMap<String, Value> {
        &self.data
    }

    /// Inserts or updates `key` in memory; [`Self::flush`] persists it.
    ///
    /// # Errors
    /// Returns an error (store unchanged) if the entry exceeds [`MAX_SHARED_VALUE_BYTES`] or the
    /// store would exceed [`MAX_SHARED_TOTAL_BYTES`].
    pub fn set(&mut self, key: String, val: Value) -> Result<()> {
        let size = shared_entry_bytes(&key, &val);
        let old = self.data.get(&key).map_or(0, |v| shared_entry_bytes(&key, v));
        if size > MAX_SHARED_VALUE_BYTES {
            bail!("shared value for {key:?} exceeds {MAX_SHARED_VALUE_BYTES} bytes");
        }
        if self.bytes - old + size > MAX_SHARED_TOTAL_BYTES {
            bail!("shared store would exceed {MAX_SHARED_TOTAL_BYTES} bytes");
        }
        self.bytes = self.bytes - old + size;
        self.data.insert(key, val);
        self.dirty = true;
        Ok(())
    }

    /// Persists unsaved changes on the background writer thread (no-op when clean).
    pub fn flush(&mut self) {
        if std::mem::take(&mut self.dirty) {
            let data = self.data.clone();
            self.writer.submit(move || serde_json::to_vec_pretty(&data).ok());
        }
    }

    /// Inserts or updates `key` and atomically persists the store to disk before returning.
    ///
    /// # Errors
    /// Returns an error if a cap is exceeded or serialization/persistence fails; in-memory state
    /// is rolled back.
    pub fn set_and_save(&mut self, key: String, val: Value) -> Result<()> {
        let prev = self.data.get(&key).cloned();
        let prev_bytes = self.bytes;
        self.set(key.clone(), val)?;
        let write_res = serde_json::to_vec_pretty(&self.data)
            .context("serialize shared state")
            .and_then(|bytes| write_atomic(&self.path, &bytes));
        if let Err(err) = write_res {
            match prev {
                Some(old) => self.data.insert(key, old),
                None => self.data.remove(&key),
            };
            self.bytes = prev_bytes;
            return Err(err);
        }
        self.dirty = false;
        Ok(())
    }
}

impl Drop for SharedStore {
    /// Saves the last changes; the writer's own drop then waits for the write to land.
    fn drop(&mut self) {
        self.flush();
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
