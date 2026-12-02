use crate::Result;
use std::collections::VecDeque;
use std::fs;
use std::path::Path;

/// `48MB` GPU/RAM thumbnail LRU cap (enforces zero raw-source cover art in `orbis-ui`).
pub const ARTWORK_LRU_CAP_BYTES: usize = 48 * 1024 * 1024;

/// Strict `48MB` LRU RAM cache for decoded artwork (`new` also ensures the on-disk cache dir exists).
pub struct ArtworkStore {
    cap_bytes: usize,
    used_bytes: usize,
    lru: VecDeque<(String, Vec<u8>)>,
}

impl ArtworkStore {
    pub fn new(cache_dir: &Path) -> Result<Self> {
        Self::with_cap(cache_dir, ARTWORK_LRU_CAP_BYTES)
    }

    pub fn with_cap(cache_dir: &Path, cap_bytes: usize) -> Result<Self> {
        fs::create_dir_all(cache_dir)?;
        Ok(Self { cap_bytes: cap_bytes.max(1024), used_bytes: 0, lru: VecDeque::new() })
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn insert_lru(&mut self, key: String, bytes: Vec<u8>) {
        if bytes.len() > self.cap_bytes {
            return;
        }
        if let Some(pos) = self.lru.iter().position(|(k, _)| k == &key)
            && let Some((_, old)) = self.lru.remove(pos)
        {
            self.used_bytes = self.used_bytes.saturating_sub(old.len());
        }
        let sz = bytes.len();
        self.lru.push_back((key, bytes));
        self.used_bytes += sz;
        while self.used_bytes > self.cap_bytes && self.lru.len() > 1 {
            if let Some((_, evicted)) = self.lru.pop_front() {
                self.used_bytes = self.used_bytes.saturating_sub(evicted.len());
            }
        }
    }

    pub fn get_lru(&mut self, key: &str) -> Option<&[u8]> {
        let pos = self.lru.iter().position(|(k, _)| k == key)?;
        let entry = self.lru.remove(pos)?;
        self.lru.push_back(entry);
        self.lru.back().map(|(_, v)| v.as_slice())
    }
}
