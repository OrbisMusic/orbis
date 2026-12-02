//! Wakes the UI event loop from any thread; the event loop registers its waker once.

use std::sync::OnceLock;

static WAKE: OnceLock<async_channel::Sender<()>> = OnceLock::new();

/// Set once by the event loop.
pub fn set_waker(tx: async_channel::Sender<()>) {
    let _ = WAKE.set(tx);
}

/// Wakes the UI event loop from any thread (no-op before the event loop starts).
pub fn wake_ui() {
    if let Some(w) = WAKE.get() {
        let _ = w.try_send(());
    }
}
