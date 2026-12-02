//! A `CoreHandle` with no audio, database or CoreAudio behind it, for UI tests.

use crate::core_bus::{CoreHandle, RpcRequest};
use async_channel::{Receiver, Sender};
use orbis_types::{AudioTargetInfo, CoreEvent, CoreSnapshot, DspConfig, OrbisCommand, OrbisResponse, VolumeMode};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// The test's side of [`detached`]: drives the state the fake core reports and pushes events to the UI.
pub struct CoreFake {
    state: Arc<Mutex<Served>>,
    req_rx: Receiver<RpcRequest>,
    event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
}

/// What every request is answered with, and how many requests were answered.
struct Served {
    snapshot: CoreSnapshot,
    answered: usize,
}

/// A handle whose requests a thread answers with the current snapshot, and the fake that controls it.
#[must_use]
pub fn detached() -> (CoreHandle, CoreFake) {
    let (req_tx, req_rx) = async_channel::unbounded::<RpcRequest>();
    let event_subs = Arc::new(Mutex::new(Vec::new()));
    let state = Arc::new(Mutex::new(Served { snapshot: idle_snapshot(), answered: 0 }));
    let (rx, served) = (req_rx.clone(), Arc::clone(&state));
    // Polls instead of blocking on `recv` so `answered` is read under the same lock the replies go out under.
    thread::spawn(move || {
        loop {
            let replied = {
                let mut st = served.lock().unwrap_or_else(PoisonError::into_inner);
                let mut n = 0;
                while let Ok((cmd, reply)) = rx.try_recv() {
                    let resp = match cmd {
                        OrbisCommand::Store(_) => OrbisResponse::Stored { changed: false },
                        _ => OrbisResponse::Snapshot(st.snapshot.clone()),
                    };
                    let _ = reply.try_send(resp);
                    n += 1;
                }
                st.answered += n;
                n
            };
            if replied == 0 {
                if rx.is_closed() {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
    });
    (CoreHandle::from_channel(req_tx, Arc::clone(&event_subs)), CoreFake { state, req_rx, event_subs })
}

impl CoreFake {
    /// Delivers `ev` to every subscriber now, on the caller's thread.
    pub fn emit(&self, ev: CoreEvent) {
        let mut subs = self.event_subs.lock().unwrap_or_else(PoisonError::into_inner);
        subs.retain(|s| !s.is_closed());
        for s in subs.iter() {
            let _ = s.try_send(ev.clone());
        }
    }

    /// Sets the reported position and emits `StateChanged`, as the core does after a seek.
    pub fn set_elapsed(&self, seconds: f64) {
        self.update(|s| s.elapsed = seconds);
    }

    /// Sets the reported transport state and emits `StateChanged`, as the core does after play or pause.
    pub fn set_playing(&self, playing: bool) {
        self.update(|s| s.playing = playing);
    }

    /// Requests answered so far, or `None` while one is still queued: equal values around a UI flush mean every
    /// reply has landed and nothing new was asked.
    #[must_use]
    pub fn answered(&self) -> Option<usize> {
        let st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.req_rx.is_empty().then_some(st.answered)
    }

    /// Changes the reported snapshot and emits `StateChanged`, as the core does after any edit.
    pub fn update(&self, change: impl FnOnce(&mut CoreSnapshot)) {
        let snap = {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            change(&mut st.snapshot);
            st.snapshot.clone()
        };
        self.emit(CoreEvent::StateChanged(snap));
    }
}

/// A stopped core with an empty queue on the default deck.
fn idle_snapshot() -> CoreSnapshot {
    CoreSnapshot {
        playing: false,
        preview_active: false,
        elapsed: 0.0,
        volume: 72,
        volume_mode: VolumeMode::default(),
        muted: false,
        current_track: None,
        slot: 0,
        active_deck: "studio-reference".into(),
        dsp: DspConfig::default(),
        ledger: None,
        target: AudioTargetInfo::default(),
        protocol: 2,
        queue_len: 0,
        queue_rev: 0,
        upcoming: Vec::new(),
        remaining_secs: 0.0,
        queue_can_undo: false,
        rejected: 0,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use orbis_types::OrbisCommand;

    #[test]
    fn every_request_gets_the_current_snapshot() {
        let (core, fake) = detached();
        let OrbisResponse::Snapshot(s) = core.send_blocking(OrbisCommand::Play) else { panic!("expected a snapshot") };
        assert!(!s.playing);
        fake.set_playing(true);
        fake.set_elapsed(12.5);
        let OrbisResponse::Snapshot(s) = core.send_blocking(OrbisCommand::GetSnapshot) else { panic!("expected a snapshot") };
        assert!(s.playing);
        assert!((s.elapsed - 12.5).abs() < f64::EPSILON);
        assert_eq!(fake.answered(), Some(2));
    }

    #[test]
    fn setters_emit_state_changed_to_subscribers() {
        let (core, fake) = detached();
        let events = core.subscribe_events();
        fake.set_playing(true);
        let CoreEvent::StateChanged(s) = events.try_recv().unwrap() else { panic!("expected StateChanged") };
        assert!(s.playing);
        fake.emit(CoreEvent::TrackEnded);
        assert!(matches!(events.try_recv().unwrap(), CoreEvent::TrackEnded));
    }
}
