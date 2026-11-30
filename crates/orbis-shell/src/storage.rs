use orbis_deck::{BackgroundWriter, OrbisHome, SharedStore, valid_slug};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) struct LocalStorageState {
    writer: Option<BackgroundWriter>,
    checking: bool,
    entries: BTreeMap<String, String>,
    /// Unsaved changes; written at most once per host tick instead of once per setItem.
    dirty: bool,
}

/// Total bytes (keys + values) one mod may keep, like a browser's localStorage quota.
const MAX_STORAGE_BYTES: usize = 5 * 1024 * 1024;

impl LocalStorageState {
    pub fn load(home: Option<&OrbisHome>, mod_name: &str, checking: bool) -> Self {
        let path = home
            .filter(|_| valid_slug(mod_name))
            .map(|h| h.paths().data.join(format!("{mod_name}.json")));
        let mut entries = BTreeMap::new();
        if let Some(ref p) = path {
            // `orbis check` must not rename a corrupt file aside, so it skips SharedStore::load.
            let raw: BTreeMap<String, Value> = if checking {
                std::fs::read(p)
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default()
            } else {
                SharedStore::load(p).entries().clone()
            };
            for (k, v) in &raw {
                if let Some(val) = decode_storage_val(v) {
                    entries.insert(k.clone(), val);
                }
            }
        }
        Self {
            writer: path.map(BackgroundWriter::new),
            checking,
            entries,
            dirty: false,
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.entries.get(key).cloned()
    }

    /// Stores `val`; silently refused when it would push the mod past [`MAX_STORAGE_BYTES`].
    pub fn set(&mut self, key: String, val: String) {
        let old = self.entries.get(&key).map_or(0, |v| key.len() + v.len());
        let used: usize = self.entries.iter().map(|(k, v)| k.len() + v.len()).sum();
        if used - old + key.len() + val.len() > MAX_STORAGE_BYTES { return; }
        self.entries.insert(key, val);
        self.dirty = true;
    }

    pub fn remove(&mut self, key: &str) {
        if self.entries.remove(key).is_some() {
            self.dirty = true;
        }
    }

    pub fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.entries.clear();
            self.dirty = true;
        }
    }

    pub fn flush_if_dirty(&mut self) {
        if std::mem::take(&mut self.dirty) {
            self.flush();
        }
    }

    /// Hands a snapshot to the background writer so serialization and fsync stay off the UI thread.
    fn flush(&mut self) {
        if self.checking {
            return;
        }
        let Some(ref mut writer) = self.writer else {
            return;
        };
        let entries = self.entries.clone();
        writer.submit(move || serde_json::to_vec_pretty(&entries).ok());
    }
}

impl Drop for LocalStorageState {
    /// Best-effort save of the last tick's changes when the mod unmounts.
    fn drop(&mut self) {
        self.flush_if_dirty();
    }
}

fn decode_storage_val(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}
