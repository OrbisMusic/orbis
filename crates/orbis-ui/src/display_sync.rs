//! One background worker keeps the catalog's display mirror current: the newest library snapshot wins, a failed
//! sync is retried, and syncs never overlap.

use orbis_types::Track;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

type Slot = Arc<(Mutex<Option<Arc<Vec<Track>>>>, Condvar)>;

pub struct DisplaySync {
    slot: Slot,
}

impl DisplaySync {
    /// `prepare` runs once on the worker (open the store, catch the catalog up); `None` stops the worker.
    /// `sync` mirrors one snapshot; on error it is retried after `retry` unless a newer snapshot arrived.
    pub fn spawn<S: 'static>(
        prepare: impl FnOnce() -> Option<S> + Send + 'static,
        mut sync: impl FnMut(&S, &[Track]) -> anyhow::Result<()> + Send + 'static,
        retry: Duration,
    ) -> Self {
        let slot: Slot = Arc::default();
        let worker = slot.clone();
        std::thread::spawn(move || {
            let Some(state) = prepare() else { return };
            let (pending, ready) = &*worker;
            loop {
                let tracks = {
                    let mut next = pending.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(tracks) = next.take() {
                            break tracks;
                        }
                        next = ready.wait(next).unwrap_or_else(|e| e.into_inner());
                    }
                };
                if let Err(e) = sync(&state, &tracks) {
                    eprintln!("orbis: catalog display sync failed, retrying: {e}");
                    std::thread::sleep(retry);
                    pending.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(tracks);
                }
            }
        });
        Self { slot }
    }

    /// Queues the library as shown now (a shared snapshot, nothing is copied), replacing any snapshot the worker
    /// has not started.
    pub fn submit(&self, tracks: &Arc<Vec<Track>>) {
        let (pending, ready) = &*self.slot;
        *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(tracks));
        ready.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::DisplaySync;
    use orbis_types::Track;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn tracks(n: usize) -> Arc<Vec<Track>> {
        Arc::new(
            (0..n)
                .map(|i| Track {
                    id: format!("t{i}"),
                    title: String::new(),
                    album: String::new(),
                    artist: String::new(),
                    genre: String::new(),
                    duration: 0.0,
                    sample_rate: 0,
                    bit_depth: 0,
                    format: String::new(),
                    is_lossy: false,
                    is_dsd: false,
                    wave: vec![1; 256],
                    cover_path: None,
                    audio_path: Default::default(),
                })
                .collect(),
        )
    }

    #[test]
    fn newest_snapshot_wins_and_syncs_never_overlap() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let log = seen.clone();
        let worker = DisplaySync::spawn(
            || Some(()),
            move |_, t: &[Track]| {
                log.lock().unwrap().push(t.len());
                started_tx.send(()).unwrap();
                release_rx.lock().unwrap().recv().unwrap();
                Ok(())
            },
            Duration::from_millis(1),
        );
        worker.submit(&tracks(1));
        started.recv().unwrap();
        worker.submit(&tracks(2));
        worker.submit(&tracks(3));
        release.send(()).unwrap();
        started.recv().unwrap();
        release.send(()).unwrap();
        assert_eq!(*seen.lock().unwrap(), [1, 3], "snapshot 2 was superseded before the worker got to it");
    }

    #[test]
    fn failed_sync_is_retried_and_the_library_is_shared_not_copied() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (done_tx, done) = mpsc::channel();
        let log = seen.clone();
        let worker = DisplaySync::spawn(
            || Some(()),
            move |_, t: &[Track]| {
                let mut s = log.lock().unwrap();
                s.push(t.as_ptr() as usize);
                if s.len() == 1 {
                    anyhow::bail!("database is locked")
                }
                done_tx.send(()).unwrap();
                Ok(())
            },
            Duration::from_millis(1),
        );
        let lib = tracks(2);
        worker.submit(&lib);
        done.recv_timeout(Duration::from_secs(5)).expect("retried after the failure");
        let at = lib.as_ptr() as usize;
        assert_eq!(*seen.lock().unwrap(), [at, at], "both attempts read the submitted library itself");
    }
}
