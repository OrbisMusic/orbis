#![allow(clippy::unwrap_used)]

use super::logic::align_versions;
use crate::composers::oracle_fixture::classical_fixture;

struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }

    fn str(&mut self, s: &str) {
        self.u64(s.len() as u64);
        for b in s.as_bytes() {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
        }
    }

    fn finish(self) -> u64 {
        self.0
    }
}

#[test]
fn versions_lab_match_old_grouping() {
    let fx = classical_fixture();
    let ed1: Vec<&str> = fx.tracks.iter().take(400).map(|t| t.title.as_str()).collect();
    let ed2: Vec<&str> = fx.tracks.iter().skip(50).take(400).map(|t| t.title.as_str()).collect();
    let ed3: Vec<&str> = fx.tracks.iter().skip(150).take(420).map(|t| t.title.as_str()).collect();

    let rows = align_versions(&[ed1, ed2, ed3]);
    let mut h = Fnv::new();
    for r in &rows {
        h.str(&r.title);
        for c in &r.cells {
            h.u64(c.map_or(u64::MAX, |i| i as u64));
        }
    }
    let first20: Vec<String> = rows.iter().take(20).map(|r| format!("{}:{:?}", r.title, r.cells)).collect();
    eprintln!("VERSIONSLAB: len={} digest=0x{:016x} first20={first20:?}", rows.len(), h.finish());
}
