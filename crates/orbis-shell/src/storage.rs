use orbis_deck::{OrbisHome, SharedStore, valid_slug, write_atomic};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub(crate) struct LocalStorageState {
    path: Option<PathBuf>,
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
            let store = (!checking).then(|| SharedStore::load(p));
            if let Ok(bytes) = std::fs::read(p)
                && let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&bytes)
            {
                for (k, v) in map {
                    let raw = store.as_ref().and_then(|s| s.get(&k)).unwrap_or(&v);
                    if let Some(val) = decode_storage_val(raw) {
                        entries.insert(k, val);
                    }
                }
            }
        }
        Self {
            path,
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

    fn flush(&self) {
        if self.checking {
            return;
        }
        let Some(ref path) = self.path else {
            return;
        };
        let map: serde_json::Map<String, Value> = self
            .entries
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        if let Ok(bytes) = serde_json::to_vec_pretty(&Value::Object(map)) {
            let _ = write_atomic(path, &bytes);
        }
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
