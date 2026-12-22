use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// Profiles read by key as they show, at most `CAP` keys, never the whole library; a key read without finding one is
/// remembered too.
pub(crate) struct ProfileCache<T, const CAP: usize> {
    read: HashMap<String, Option<T>>,
    inflight: HashSet<String>,
    /// Keys a render looked up that were never read; `take_missed` sends them.
    missed: RefCell<Vec<String>>,
}

impl<T, const CAP: usize> Default for ProfileCache<T, CAP> {
    fn default() -> Self {
        Self { read: HashMap::new(), inflight: HashSet::new(), missed: RefCell::default() }
    }
}

impl<T, const CAP: usize> ProfileCache<T, CAP> {
    /// A profile already read; `None` when there is none or it was not read.
    pub fn get(&self, key: &str) -> Option<&T> {
        self.read.get(key).and_then(Option::as_ref)
    }

    /// Like [`Self::get`] from a render: a key never read is noted for the event loop to read; true in `.1` when it is
    /// the first note since the last send (wake the loop).
    pub fn lookup(&self, key: &str) -> (Option<&T>, bool) {
        if self.read.contains_key(key) || self.inflight.contains(key) {
            return (self.get(key), false);
        }
        let mut missed = self.missed.borrow_mut();
        if missed.iter().any(|m| m == key) {
            return (None, false);
        }
        missed.push(key.to_owned());
        (None, missed.len() == 1)
    }

    /// The keys renders missed, marked in flight: the caller reads them and hands them to [`Self::landed`].
    pub fn take_missed(&mut self) -> Vec<String> {
        let mut keys = std::mem::take(self.missed.get_mut());
        keys.retain(|k| !self.read.contains_key(k) && !self.inflight.contains(k));
        self.inflight.extend(keys.iter().cloned());
        keys
    }

    /// The read of `keys` answered with `found`; a profile generated meanwhile is kept.
    pub fn landed(&mut self, keys: &[String], mut found: HashMap<String, T>) {
        self.make_room();
        for key in keys {
            // Forgotten while it was read: the answer may be older than the change.
            let current = self.inflight.remove(key) || self.read.contains_key(key);
            if current && self.get(key).is_none() {
                self.read.insert(key.clone(), found.remove(key));
            }
        }
    }

    pub fn insert(&mut self, key: String, profile: T) {
        self.make_room();
        self.read.insert(key, Some(profile));
    }

    /// The saved profile changed elsewhere: the next render reads it again.
    pub fn forget(&mut self, key: &str) {
        self.read.remove(key);
        self.inflight.remove(key);
    }

    /// Past the cap everything read is forgotten: what is on screen is read again on its next render.
    fn make_room(&mut self) {
        if self.read.len() >= CAP {
            self.read.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Cache = ProfileCache<u8, 3>;

    #[test]
    fn a_missed_key_is_read_once_and_remembered_even_without_a_profile() {
        let mut c = Cache::default();
        assert_eq!(c.lookup("a"), (None, true), "the first miss wakes the loop");
        assert_eq!(c.lookup("a"), (None, false));
        assert_eq!(c.lookup("b"), (None, false));
        assert_eq!(c.take_missed(), ["a", "b"]);
        assert_eq!(c.lookup("a"), (None, false), "in flight");
        c.landed(&["a".into(), "b".into()], HashMap::from([("a".into(), 1)]));
        assert_eq!((c.lookup("a"), c.lookup("b")), ((Some(&1), false), (None, false)));
        assert!(c.take_missed().is_empty());
        c.forget("b");
        assert_eq!(c.lookup("b"), (None, true));
        let keys = c.take_missed();
        c.forget("b");
        c.landed(&keys, HashMap::new());
        assert_eq!(c.lookup("b"), (None, true), "a read older than the change is not remembered");
    }

    #[test]
    fn a_profile_generated_during_the_read_wins_and_the_cap_holds() {
        let mut c = Cache::default();
        c.lookup("a");
        let keys = c.take_missed();
        c.insert("a".into(), 9);
        c.landed(&keys, HashMap::from([("a".into(), 1)]));
        assert_eq!(c.get("a"), Some(&9));
        for i in 0..20_u8 {
            c.insert(format!("k{i}"), i);
            assert!(c.read.len() <= 3);
        }
        assert_eq!(c.get("k19"), Some(&19));
    }
}
