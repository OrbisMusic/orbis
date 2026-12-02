//! The UI's view of the core-owned queue: what every snapshot carries (length, slot, current id, the next ids,
//! remaining time, undo), plus one window of rows fetched on demand for the queue page's history.

use orbis_types::CoreSnapshot;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Rows per fetched page (the core caps windows at the same size).
pub const WINDOW: u64 = 500;
/// Pages kept per queue revision; more are dropped (a queue page shows a few hundred rows at most).
const MAX_PAGES: usize = 8;

/// Fetched pages for one queue revision, and the pages already asked for.
#[derive(Default)]
pub struct Pages {
    rev: u64,
    rows: HashMap<u64, Vec<String>>,
    asked: BTreeSet<u64>,
}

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
    pages: Arc<Mutex<Pages>>,
    /// Page starts a render needed that are neither cached nor asked for.
    wanted: RefCell<BTreeSet<u64>>,
    /// A fetched page landed since the last tick (repaint).
    landed: Arc<AtomicBool>,
    /// Queue actions waiting for the command in flight (see `gate`).
    pub(crate) gate: super::gate::Gate<crate::state::OrbisApp>,
}

/// Where a fetch puts its page: the shared cache plus the revision it was asked for.
pub struct PageSink {
    pages: Arc<Mutex<Pages>>,
    landed: Arc<AtomicBool>,
    rev: u64,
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

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// `(tracks left, seconds left)` from the current track at `elapsed` to the end, as `remaining_summary_with` did.
    pub fn remaining(&self, current_dur: Option<f64>, elapsed: f64) -> (u64, f64) {
        if self.slot >= self.len {
            return (0, 0.0);
        }
        let cur_rem = (current_dur.unwrap_or(0.0) - elapsed.max(0.0)).max(0.0);
        (self.len - self.slot, cur_rem + self.remaining_secs)
    }

    /// The id at queue row `idx`: the current one and the snapshot's upcoming ids always; other rows from fetched
    /// pages, asking for the page (see `take_wanted`) when it is missing for this queue revision.
    pub fn get(&self, idx: u64) -> Option<String> {
        if idx >= self.len {
            return None;
        }
        if idx == self.slot {
            return self.current.clone();
        }
        if idx > self.slot
            && let Some(id) = self.upcoming.get((idx - self.slot - 1) as usize)
        {
            return Some(id.clone());
        }
        let page = idx / WINDOW * WINDOW;
        let pages = self.pages.lock().unwrap_or_else(|e| e.into_inner());
        if pages.rev == self.rev {
            if let Some(rows) = pages.rows.get(&page) {
                return rows.get((idx - page) as usize).cloned();
            }
            if pages.asked.contains(&page) {
                return None;
            }
        }
        drop(pages);
        self.wanted.borrow_mut().insert(page);
        None
    }

    /// True when at least one missing page was queued during render.
    pub fn has_wanted(&self) -> bool {
        !self.wanted.borrow().is_empty()
    }

    /// Pages to fetch now, `(start, limit)`, each marked as asked so a slow answer is not asked for again.
    pub fn take_wanted(&self) -> Vec<(u64, u64)> {
        let wanted = std::mem::take(&mut *self.wanted.borrow_mut());
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut pages = self.pages.lock().unwrap_or_else(|e| e.into_inner());
        if pages.rev != self.rev {
            *pages = Pages { rev: self.rev, ..Default::default() };
        }
        wanted.into_iter().filter(|p| pages.asked.insert(*p)).map(|p| (p, WINDOW)).collect()
    }

    /// Where the fetch for this queue revision stores its pages.
    pub fn window_sink(&self) -> PageSink {
        PageSink { pages: self.pages.clone(), landed: self.landed.clone(), rev: self.rev }
    }

    /// True once after a page landed.
    pub fn take_landed(&self) -> bool {
        self.landed.swap(false, Ordering::Relaxed)
    }
}

/// Puts a fetched page where `QueueView::get` reads it; a page for an older queue revision is dropped.
pub fn store_window(sink: &PageSink, start: u64, ids: Vec<String>) {
    let mut pages = sink.pages.lock().unwrap_or_else(|e| e.into_inner());
    if pages.rev != sink.rev {
        return;
    }
    if pages.rows.len() >= MAX_PAGES {
        pages.rows.clear();
        pages.asked.clear();
    }
    pages.rows.insert(start, ids);
    sink.landed.store(true, Ordering::Relaxed);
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
        assert!(v.take_wanted().is_empty());
    }

    #[test]
    fn history_rows_ask_for_their_page_once_until_it_lands() {
        let v = view();
        assert_eq!(v.get(550), None);
        assert_eq!(v.get(551), None);
        assert_eq!(v.take_wanted(), vec![(500, WINDOW)], "one page for both rows");
        assert_eq!(v.get(550), None);
        assert!(v.take_wanted().is_empty(), "an asked page is not asked again while in flight");
        store_window(&v.window_sink(), 500, (500..1000).map(|i| format!("h{i}")).collect());
        assert!(v.take_landed());
        assert_eq!(v.get(550).as_deref(), Some("h550"));
    }

    #[test]
    fn history_and_far_upcoming_pages_coexist() {
        let v = view();
        assert_eq!((v.get(120), v.get(950)), (None, None));
        let pages = v.take_wanted();
        assert_eq!(pages, vec![(0, WINDOW), (500, WINDOW)]);
        for (start, _) in pages {
            store_window(&v.window_sink(), start, (start..start + WINDOW).map(|i| format!("r{i}")).collect());
        }
        assert_eq!((v.get(120).as_deref(), v.get(950).as_deref()), (Some("r120"), Some("r950")));
        assert!(v.take_wanted().is_empty(), "no refetch loop between the two");
    }

    #[test]
    fn a_page_for_an_older_queue_is_dropped() {
        let mut v = view();
        assert_eq!(v.get(550), None);
        v.take_wanted();
        let sink = v.window_sink();
        v.rev = 8;
        store_window(&sink, 500, vec!["old".into()]);
        assert_eq!(v.get(550), None);
        assert_eq!(v.take_wanted(), vec![(500, WINDOW)], "the new revision asks again");
    }
}
