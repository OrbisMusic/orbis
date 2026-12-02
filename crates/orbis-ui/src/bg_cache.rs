//! A cache whose miss builds on a worker thread when the input is large: renders keep showing the last result
//! while the new one builds, so typing a filter or flipping a sort over a million tracks never stalls a frame.
//!
//! A stale result stands in only while it is still valid for the data on screen (`valid`, e.g. the tracks
//! fingerprint: row positions from another catalog could point past its end). With nothing valid to show, the
//! render waits for the build, exactly as a synchronous cache would.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, OnceLock};

/// Below this many items a build runs inline: a thread hop would only add a frame of lag.
pub const BG_MIN_ITEMS: usize = 20_000;

static LANDED: AtomicBool = AtomicBool::new(false);
static WAKE: OnceLock<async_channel::Sender<()>> = OnceLock::new();

/// Wakes the UI event loop when a background build lands (set once by the event loop).
pub fn set_waker(tx: async_channel::Sender<()>) {
    let _ = WAKE.set(tx);
}

/// Wakes the UI event loop from any thread (no-op before the event loop starts).
pub fn wake_ui() {
    if let Some(w) = WAKE.get() {
        let _ = w.try_send(());
    }
}

/// `true` once per batch of landed builds: the next frame shows them.
pub fn take_landed() -> bool {
    LANDED.swap(false, Ordering::AcqRel)
}

struct Job<T> {
    key: u64,
    valid: u64,
    rx: Receiver<T>,
}

struct State<T> {
    /// (key, valid, value) of the newest landed build.
    ready: Option<(u64, u64, Arc<T>)>,
    job: Option<Job<T>>,
}

pub struct BgCache<T>(RefCell<State<T>>);

impl<T> Default for BgCache<T> {
    fn default() -> Self {
        Self(RefCell::new(State { ready: None, job: None }))
    }
}

/// Clones share the landed value, not the running build.
impl<T> Clone for BgCache<T> {
    fn clone(&self) -> Self {
        Self(RefCell::new(State { ready: self.0.borrow().ready.clone(), job: None }))
    }
}

impl<T> std::fmt::Debug for BgCache<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BgCache")
    }
}

impl<T: Send + Sync + Default + 'static> BgCache<T> {
    /// The value for `key`: cached, else the last value valid for `valid` while the build runs on a worker, else
    /// (nothing valid, or `inline`) built right here. `make` gathers the build's owned inputs; it only runs when a
    /// build starts, never on a hit or while one is already running.
    pub fn get<F: FnOnce() -> T + Send + 'static>(&self, key: u64, valid: u64, inline: bool, make: impl FnOnce() -> F) -> Arc<T> {
        if let Some(v) = self.try_get(key, valid, inline, make) {
            return v;
        }
        let mut st = self.0.borrow_mut();
        if let Some((_, v, val)) = &st.ready
            && *v == valid
        {
            return Arc::clone(val);
        }
        // Nothing valid to show: wait for the build (a panicked build shows empty rather than taking the UI down).
        // try_get started a job; without one there is nothing to wait for, so show empty.
        let Some(job) = st.job.take() else { return Arc::default() };
        let v = Arc::new(job.rx.recv().unwrap_or_default());
        st.ready = Some((job.key, job.valid, Arc::clone(&v)));
        v
    }

    /// The value for `key` if it is built (or `inline`); otherwise starts its build and returns `None`, so the
    /// caller keeps what it already shows. Never waits.
    pub fn try_get<F: FnOnce() -> T + Send + 'static>(&self, key: u64, valid: u64, inline: bool, make: impl FnOnce() -> F) -> Option<Arc<T>> {
        let mut st = self.0.borrow_mut();
        if let Some((k, _, v)) = &st.ready
            && *k == key
        {
            return Some(Arc::clone(v));
        }
        if inline {
            st.job = None;
            let v = Arc::new(make()());
            st.ready = Some((key, valid, Arc::clone(&v)));
            return Some(v);
        }
        if let Some(job) = st.job.take() {
            match job.rx.try_recv() {
                Ok(v) => st.ready = Some((job.key, job.valid, Arc::new(v))),
                Err(TryRecvError::Empty) => st.job = Some(job),
                Err(TryRecvError::Disconnected) => {}
            }
            if let Some((k, _, v)) = &st.ready
                && *k == key
            {
                return Some(Arc::clone(v));
            }
        }
        if st.job.as_ref().is_none_or(|j| j.key != key) {
            let (tx, rx) = channel();
            let build = make();
            std::thread::spawn(move || {
                if tx.send(build()).is_ok() {
                    LANDED.store(true, Ordering::Release);
                    wake_ui();
                }
            });
            st.job = Some(Job { key, valid, rx });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn stale_value_stands_in_until_the_build_lands_and_only_while_valid() {
        let cache = BgCache::<Vec<u32>>::default();
        assert_eq!(*cache.get(1, 7, true, || || vec![1]), [1], "inline build");

        // A slow build for key 2 on the same data: key 1's rows stand in.
        let (go, wait) = mpsc::channel::<()>();
        let first = cache.get(2, 7, false, move || {
            move || {
                wait.recv().unwrap();
                vec![2]
            }
        });
        assert_eq!(*first, [1], "stale but still valid");
        go.send(()).unwrap();
        let landed = loop {
            let v = cache.get(2, 7, false, || -> fn() -> Vec<u32> { unreachable!("already building") });
            if *v == [2] {
                break v;
            }
            std::thread::yield_now();
        };
        assert_eq!(*landed, [2]);
        assert!(take_landed());

        // Other data (`valid` changed): nothing stale may stand in, so the render waits for the build.
        assert_eq!(*cache.get(3, 8, false, || || vec![3]), [3]);
    }
}
