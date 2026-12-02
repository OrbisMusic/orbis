//! One background worker keeps the catalog's display mirror current: the newest request wins, a failed sync is
//! retried, and syncs never overlap.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

type Slot<J> = Arc<(Mutex<Option<J>>, Condvar)>;

pub struct DisplaySync<J> {
    slot: Slot<J>,
}

impl<J: Send + 'static> DisplaySync<J> {
    /// `prepare` runs once on the worker; `None` stops the worker.
    /// `sync` runs one request; on error it is retried after `retry` unless a newer request arrived.
    pub fn spawn<S: 'static>(
        prepare: impl FnOnce() -> Option<S> + Send + 'static,
        mut sync: impl FnMut(&S, &J) -> anyhow::Result<()> + Send + 'static,
        retry: Duration,
    ) -> Self {
        let slot: Slot<J> = Arc::new((Mutex::new(None), Condvar::new()));
        let worker = slot.clone();
        std::thread::spawn(move || {
            let Some(state) = prepare() else { return };
            let (pending, ready) = &*worker;
            loop {
                let job = {
                    let mut next = pending.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(job) = next.take() {
                            break job;
                        }
                        next = ready.wait(next).unwrap_or_else(|e| e.into_inner());
                    }
                };
                if let Err(e) = sync(&state, &job) {
                    eprintln!("orbis: catalog display sync failed, retrying: {e}");
                    std::thread::sleep(retry);
                    pending.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(job);
                }
            }
        });
        Self { slot }
    }

    /// Queues a request, replacing any the worker has not started.
    pub fn submit(&self, job: J) {
        let (pending, ready) = &*self.slot;
        *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(job);
        ready.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::DisplaySync;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[test]
    fn newest_request_wins_and_syncs_never_overlap() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let log = seen.clone();
        let worker = DisplaySync::spawn(
            || Some(()),
            move |_, n: &usize| {
                log.lock().unwrap().push(*n);
                started_tx.send(()).unwrap();
                release_rx.lock().unwrap().recv().unwrap();
                Ok(())
            },
            Duration::from_millis(1),
        );
        worker.submit(1);
        started.recv().unwrap();
        worker.submit(2);
        worker.submit(3);
        release.send(()).unwrap();
        started.recv().unwrap();
        release.send(()).unwrap();
        assert_eq!(*seen.lock().unwrap(), [1, 3], "request 2 was superseded before the worker got to it");
    }

    #[test]
    fn failed_sync_is_retried() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (done_tx, done) = mpsc::channel();
        let log = seen.clone();
        let worker = DisplaySync::spawn(
            || Some(()),
            move |_, n: &usize| {
                let mut s = log.lock().unwrap();
                s.push(*n);
                if s.len() == 1 {
                    anyhow::bail!("database is locked")
                }
                done_tx.send(()).unwrap();
                Ok(())
            },
            Duration::from_millis(1),
        );
        worker.submit(7);
        done.recv_timeout(Duration::from_secs(5)).expect("retried after the failure");
        assert_eq!(*seen.lock().unwrap(), [7, 7], "the failed request runs again");
    }
}
