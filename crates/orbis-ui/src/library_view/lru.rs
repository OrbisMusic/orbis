//! A map capped by least-recent use: the one eviction rule both library caches share.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

pub struct Lru<K, V> {
    /// Value and the clock tick it was last used at (ticks are unique).
    map: HashMap<K, (u64, V)>,
    clock: u64,
    cap: usize,
}

impl<K: Hash + Eq, V> Lru<K, V> {
    pub fn new(cap: usize) -> Self {
        Self { map: HashMap::new(), clock: 0, cap }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Reads without marking the entry as used.
    pub fn get<Q: Hash + Eq + ?Sized>(&self, k: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.map.get(k).map(|(_, v)| v)
    }

    /// Marks the entry as the most recently used.
    pub fn touch<Q: Hash + Eq + ?Sized>(&mut self, k: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        self.clock += 1;
        let now = self.clock;
        self.map.get_mut(k).map(|(used, v)| {
            *used = now;
            v
        })
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.map.values_mut().map(|(_, v)| v)
    }

    /// Inserts as the most recent; call `evict` once after a batch of inserts.
    pub fn insert(&mut self, k: K, v: V) {
        self.clock += 1;
        self.map.insert(k, (self.clock, v));
    }

    /// Drops the least recently used entries that `keep` does not protect until the cap holds (or only protected ones are left).
    pub fn evict(&mut self, keep: impl Fn(&K) -> bool) {
        let excess = self.map.len().saturating_sub(self.cap);
        if excess == 0 {
            return;
        }
        let mut ticks: Vec<u64> = self.map.iter().filter(|&(k, _)| !keep(k)).map(|(_, (used, _))| *used).collect();
        if ticks.is_empty() {
            return;
        }
        let n = excess.min(ticks.len());
        let cutoff = *ticks.select_nth_unstable(n - 1).1;
        self.map.retain(|k, (used, _)| keep(k) || *used > cutoff);
    }
}
