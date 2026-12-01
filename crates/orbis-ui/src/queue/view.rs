//! The UI's view of the core-owned queue: what every snapshot carries (length, slot, current id, the next ids,
//! remaining time, undo), plus one window of rows fetched on demand for the queue page's history.

use orbis_types::CoreSnapshot;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Rows the queue page may ask for at once (the core caps windows at the same size).
pub const WINDOW: u64 = 500;

#[derive(Default)]
pub struct QueueView {
    pub len: u64,
    pub slot: u64,
    pub rev: u64,
    pub current: Option<String>,
    /// Up to 50 ids after `slot`.
    pub upcoming: Vec<String>,
    /// Seconds of every track after `slot`.
    pub remaining_secs: f64,
    pub can_undo: bool,
    /// `(rev, start, ids)` of the last fetched window.
    window: Arc<Mutex<(u64, u64, Vec<String>)>>,
    /// The window a render wanted that is not cached yet: `(start, limit)`.
    wanted: Cell<Option<(u64, u64)>>,
    /// A fetched window landed since the last tick (repaint).
    landed: Arc<AtomicBool>,
}

impl QueueView {
    pub fn apply(&mut self, s: &CoreSnapshot) {
        self.len = s.queue_len;
        self.slot = s.slot as u64;
        self.rev = s.queue_rev;
        self.current = s.current_track.as_ref().map(|t| t.id.clone());
        self.upcoming.clone_from(&s.upcoming);
        self.remaining_secs = s.remaining_secs;
        self.can_undo = s.queue_can_undo;
    }

    pub fn is_empty(&self) -> bool { self.len == 0 }

    /// `(tracks left, seconds left)` from the current track at `elapsed` to the end, as `remaining_summary_with` did.
    pub fn remaining(&self, current_dur: Option<f64>, elapsed: f64) -> (u64, f64) {
        if self.slot >= self.len { return (0, 0.0); }
        let cur_rem = (current_dur.unwrap_or(0.0) - elapsed.max(0.0)).max(0.0);
        (self.len - self.slot, cur_rem + self.remaining_secs)
    }

    /// The id at queue row `idx`: the current one and the snapshot's upcoming ids always; other rows from the fetched
    /// window, asking for it (see `take_wanted`) when it is missing or stale.
    pub fn get(&self, idx: u64) -> Option<String> {
        if idx >= self.len { return None; }
        if idx == self.slot { return self.current.clone(); }
        if idx > self.slot && let Some(id) = self.upcoming.get((idx - self.slot - 1) as usize) { return Some(id.clone()); }
        let w = self.window.lock().unwrap_or_else(|e| e.into_inner());
        if w.0 == self.rev && idx >= w.1 && let Some(id) = w.2.get((idx - w.1) as usize) {
            return Some(id.clone());
        }
        drop(w);
        // Ask for a window around the row (history rows sit before the slot, so it ends just after it).
        let start = idx.saturating_sub(WINDOW / 2);
        if self.wanted.get().is_none() { self.wanted.set(Some((start, WINDOW))); }
        None
    }

    /// The window a render asked for, once (the host fetches it and calls `store_window`).
    pub fn take_wanted(&self) -> Option<(u64, u64)> { self.wanted.take() }

    /// A handle the fetch thread fills; `(rev it was fetched for, start, ids)`.
    pub fn window_sink(&self) -> (Arc<Mutex<(u64, u64, Vec<String>)>>, Arc<AtomicBool>, u64) {
        (self.window.clone(), self.landed.clone(), self.rev)
    }

    /// True once after a window landed.
    pub fn take_landed(&self) -> bool { self.landed.swap(false, Ordering::Relaxed) }
}

/// Puts a fetched window where `QueueView::get` reads it.
pub fn store_window(sink: &(Arc<Mutex<(u64, u64, Vec<String>)>>, Arc<AtomicBool>, u64), start: u64, ids: Vec<String>) {
    *sink.0.lock().unwrap_or_else(|e| e.into_inner()) = (sink.2, start, ids);
    sink.1.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> QueueView {
        QueueView { len: 1000, slot: 600, rev: 7, current: Some("cur".into()), upcoming: vec!["n1".into(), "n2".into()], ..Default::default() }
    }

    #[test]
    fn remaining_counts_the_current_rest_and_the_upcoming_sum() {
        let v = QueueView { len: 3, slot: 0, remaining_secs: 240.0, ..Default::default() };
        assert_eq!(v.remaining(Some(200.0), 50.0), (3, 390.0));
        assert_eq!(v.remaining(Some(200.0), 260.0), (3, 240.0), "past its end the current track adds nothing");
        assert_eq!(QueueView::default().remaining(Some(200.0), 0.0), (0, 0.0));
    }

    #[test]
    fn reads_current_and_upcoming_without_a_fetch() {
        let v = view();
        assert_eq!(v.get(600).as_deref(), Some("cur"));
        assert_eq!(v.get(602).as_deref(), Some("n2"));
        assert_eq!(v.get(1000), None);
        assert_eq!(v.take_wanted(), None);
    }

    #[test]
    fn history_rows_ask_for_a_window_until_it_lands() {
        let v = view();
        assert_eq!(v.get(550), None);
        assert_eq!(v.take_wanted(), Some((300, WINDOW)));
        store_window(&v.window_sink(), 300, (300..800).map(|i| format!("h{i}")).collect());
        assert!(v.take_landed());
        assert_eq!(v.get(550).as_deref(), Some("h550"));
        let mut stale = view();
        stale.rev = 8;
        store_window(&stale.window_sink(), 300, vec![]);
        stale.rev = 9;
        assert_eq!(stale.get(550), None, "a window fetched for an older queue is not used");
    }
}
