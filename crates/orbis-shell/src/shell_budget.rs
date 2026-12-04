//! Budgets shared by every mod VM on the shell thread: live VM count, total heap and a sliding-window CPU cap.

use crate::runtime_ops::{MountedMod, record_runtime_trip};
use orbis_deck::OrbisHome;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

/// Live VMs at once; further mounts become an `ErrorCard`.
pub const MAX_LIVE_VMS: usize = 8;
/// Heap summed over every VM (each VM is also capped at `SHELL_HEAP_LIMIT_BYTES`).
pub const TOTAL_HEAP_LIMIT_BYTES: usize = 128 * 1024 * 1024;
/// Busy time the shell thread may spend per [`CPU_WINDOW`]: 25% of one core.
pub const CPU_CAP: Duration = Duration::from_millis(250);
pub const CPU_WINDOW: Duration = Duration::from_secs(1);

/// Why a new VM may not be mounted right now, if so.
pub(crate) fn mount_refusal(mounts: &BTreeMap<String, MountedMod>) -> Option<String> {
    let vms = || mounts.values().filter_map(|e| e.vm.as_ref()).filter(|vm| !vm.is_tripped());
    if vms().count() >= MAX_LIVE_VMS {
        return Some(format!("too many mods (at most {MAX_LIVE_VMS} run at once)"));
    }
    (vms().map(|vm| vm.heap_bytes()).sum::<usize>() >= TOTAL_HEAP_LIMIT_BYTES).then(|| "too many mods (total mod memory budget is used up)".into())
}

/// Trips the largest VM while the summed heap is over [`TOTAL_HEAP_LIMIT_BYTES`]; `true` when one tripped.
pub(crate) fn enforce_total_heap(home: &OrbisHome, mounts: &mut BTreeMap<String, MountedMod>) -> bool {
    let mut tripped = false;
    loop {
        let sizes: Vec<(usize, &String)> = mounts.iter().filter_map(|(k, e)| e.vm.as_ref().filter(|v| !v.is_tripped()).map(|v| (v.heap_bytes(), k))).collect();
        if sizes.iter().map(|(n, _)| n).sum::<usize>() <= TOTAL_HEAP_LIMIT_BYTES {
            return tripped;
        }
        let Some(key) = sizes.iter().max_by_key(|(n, _)| *n).map(|(_, k)| (*k).clone()) else {
            return tripped;
        };
        if let Some(entry) = mounts.get_mut(&key)
            && let Some(vm) = entry.vm.as_mut()
        {
            vm.trip("mod memory budget exceeded (all mods together may use 128 MiB)");
            record_runtime_trip(home, entry, false);
            tripped = true;
        }
    }
}

/// Busy spans of the last [`CPU_WINDOW`].
#[derive(Default)]
pub(crate) struct CpuWindow {
    spans: VecDeque<(Instant, Duration)>,
}

impl CpuWindow {
    pub fn record(&mut self, end: Instant, busy: Duration) {
        self.spans.push_back((end, busy));
    }

    /// `None` while under [`CPU_CAP`]; otherwise the instant the oldest spans have aged out enough.
    pub fn retry_at(&mut self, now: Instant) -> Option<Instant> {
        while self.spans.front().is_some_and(|(end, _)| *end + CPU_WINDOW <= now) {
            self.spans.pop_front();
        }
        let mut sum: Duration = self.spans.iter().map(|(_, d)| *d).sum();
        if sum <= CPU_CAP {
            return None;
        }
        for (end, busy) in &self.spans {
            sum = sum.saturating_sub(*busy);
            if sum <= CPU_CAP {
                return Some(*end + CPU_WINDOW);
            }
        }
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn under_the_cap_never_delays() {
        let (mut w, t0) = (CpuWindow::default(), Instant::now());
        w.record(t0, Duration::from_millis(200));
        assert_eq!(w.retry_at(t0), None);
    }

    #[test]
    fn over_the_cap_waits_until_the_oldest_span_ages_out() {
        let (mut w, t0) = (CpuWindow::default(), Instant::now());
        w.record(t0, Duration::from_millis(200));
        w.record(t0 + Duration::from_millis(100), Duration::from_millis(100));
        assert_eq!(w.retry_at(t0 + Duration::from_millis(200)), Some(t0 + CPU_WINDOW));
        assert_eq!(w.retry_at(t0 + CPU_WINDOW), None);
    }
}
