use orbis_deck::{OrbisHome, SharedStore, valid_slug, write_atomic};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub(crate) struct LocalStorageState {
    path: Option<PathBuf>,
    checking: bool,
    entries: BTreeMap<String, String>,
}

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
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.entries.get(key).cloned()
    }

    pub fn set(&mut self, key: String, val: String) {
        self.entries.insert(key, val);
        self.flush();
    }

    pub fn remove(&mut self, key: &str) {
        if self.entries.remove(key).is_some() {
            self.flush();
        }
    }

    pub fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.entries.clear();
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

fn decode_storage_val(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}
