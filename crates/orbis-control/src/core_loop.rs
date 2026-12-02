//! The core thread's loop: block until a command arrives, waking on a timeout only for background polling.
use crate::core_bus::RpcRequest;
use async_channel::Receiver;
use orbis_types::{OrbisCommand, OrbisResponse};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

/// Background polling cadence: faster while audio plays, slower when idle.
pub(crate) fn next_wait(active: bool) -> Duration {
    Duration::from_millis(if active { 20 } else { 50 })
}

/// Runs until every sender is dropped. `rt` is a current-thread runtime used only to time out the receive.
pub(crate) fn run<C>(
    core: &mut C,
    rt: &Runtime,
    rx: &Receiver<RpcRequest>,
    wait: impl Fn(&C) -> Duration,
    mut poll: impl FnMut(&mut C),
    mut handle: impl FnMut(&mut C, OrbisCommand) -> OrbisResponse,
) {
    let mut last_poll = Instant::now();
    loop {
        // A burst of commands must not starve end-of-track, hotplug and load-failure checks.
        if last_poll.elapsed() >= next_wait(true) {
            poll(core);
            last_poll = Instant::now();
        }
        let timeout = wait(core);
        match rt.block_on(async { tokio::time::timeout(timeout, rx.recv()).await }) {
            Ok(Ok((cmd, reply))) => {
                // A panicking command must not take the core thread (and every client) down with it.
                let resp = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(core, cmd)))
                    .unwrap_or_else(|_| OrbisResponse::Error { code: "core_panic".into(), message: "command panicked; core kept running".into() });
                let _ = reply.send_blocking(resp);
                if rx.is_empty() {
                    poll(core);
                    last_poll = Instant::now();
                }
            }
            Ok(Err(_)) => break,
            Err(_) => {
                poll(core);
                last_poll = Instant::now();
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use tokio::runtime::Builder;

    #[derive(Default)]
    struct Fake {
        polls: u32,
        handled: u32,
    }

    fn spawn_loop(wait: Duration) -> (async_channel::Sender<RpcRequest>, std::thread::JoinHandle<Fake>) {
        let (tx, rx) = async_channel::bounded::<RpcRequest>(8);
        let rt = Builder::new_current_thread().enable_time().build().unwrap();
        let join = std::thread::spawn(move || {
            let mut fake = Fake::default();
            run(
                &mut fake,
                &rt,
                &rx,
                |_| wait,
                |f| f.polls += 1,
                |f, _| {
                    f.handled += 1;
                    OrbisResponse::Ok { message: String::new() }
                },
            );
            fake
        });
        (tx, join)
    }

    #[test]
    fn next_wait_keeps_the_old_cadence() {
        assert_eq!(next_wait(true), Duration::from_millis(20));
        assert_eq!(next_wait(false), Duration::from_millis(50));
    }

    #[test]
    fn command_is_handled_without_waiting_for_the_poll_interval() {
        // A 10 s poll interval: any reply well under it proves the loop woke on the command itself.
        let (tx, join) = spawn_loop(Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(30));
        let (reply_tx, reply_rx) = async_channel::bounded(1);
        let sent = Instant::now();
        tx.send_blocking((OrbisCommand::Play, reply_tx)).unwrap();
        assert!(matches!(reply_rx.recv_blocking().unwrap(), OrbisResponse::Ok { .. }));
        assert!(sent.elapsed() < Duration::from_secs(1));
        drop(tx);
        let fake = join.join().unwrap();
        assert_eq!(fake.handled, 1);
        assert!(fake.polls >= 1, "the queue drained, so background work ran right after the command");
    }

    #[test]
    fn idle_loop_polls_on_the_timeout_and_stops_when_senders_drop() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let polls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&polls);
        let (tx, rx) = async_channel::bounded::<RpcRequest>(8);
        let rt = Builder::new_current_thread().enable_time().build().unwrap();
        let join = std::thread::spawn(move || {
            let mut fake = Fake::default();
            run(
                &mut fake,
                &rt,
                &rx,
                |_| Duration::from_millis(5),
                move |f| {
                    f.polls += 1;
                    seen.fetch_add(1, Ordering::Relaxed);
                },
                |f, _| {
                    f.handled += 1;
                    OrbisResponse::Ok { message: String::new() }
                },
            );
            fake
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        while polls.load(Ordering::Relaxed) < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(tx);
        let fake = join.join().unwrap();
        assert_eq!(fake.handled, 0);
        assert!(fake.polls >= 2);
    }
}
