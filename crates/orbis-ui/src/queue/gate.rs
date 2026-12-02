//! Queue actions read the queue the previous one left: while a queue command is in flight, the next action waits for
//! its answer and then runs (the old blocking order, without blocking the UI thread).

use std::collections::VecDeque;

type Action<T> = Box<dyn FnOnce(&mut T)>;

pub struct Gate<T> {
    busy: bool,
    waiting: VecDeque<Action<T>>,
}

impl<T> Default for Gate<T> {
    fn default() -> Self {
        Self { busy: false, waiting: VecDeque::new() }
    }
}

impl<T> Gate<T> {
    /// A command was sent; actions wait until `finish`.
    pub fn start(&mut self) {
        self.busy = true;
    }

    /// Its answer was applied.
    pub fn finish(&mut self) {
        self.busy = false;
    }
}

/// Runs `f` now when nothing is in flight, else after the answers before it.
pub fn run<T: 'static>(t: &mut T, gate: fn(&mut T) -> &mut Gate<T>, f: impl FnOnce(&mut T) + 'static) {
    let g = gate(t);
    if g.busy {
        g.waiting.push_back(Box::new(f));
    } else {
        f(t);
    }
}

/// After an answer: runs what waited, until one of them sends another command.
pub fn drain<T>(t: &mut T, gate: fn(&mut T) -> &mut Gate<T>) {
    loop {
        let g = gate(t);
        if g.busy {
            return;
        }
        let Some(f) = g.waiting.pop_front() else { return };
        f(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue of `len` rows at `slot`; `sent` is what reached the core, answered by `reply`.
    struct Fake {
        gate: Gate<Fake>,
        slot: u64,
        len: u64,
        sent: Vec<u64>,
    }

    fn gate(f: &mut Fake) -> &mut Gate<Fake> {
        &mut f.gate
    }

    fn new(len: u64) -> Fake {
        Fake { gate: Gate::default(), slot: 0, len, sent: Vec::new() }
    }

    /// The core answers the oldest unanswered jump, and the queue view follows it.
    fn reply(f: &mut Fake, target: u64) {
        f.gate.finish();
        f.slot = target;
        drain(f, gate);
    }

    fn jump(f: &mut Fake, target: u64) {
        f.sent.push(target);
        f.gate.start();
    }

    #[test]
    fn double_next_moves_two_tracks() {
        let mut f = new(5);
        for _ in 0..2 {
            run(&mut f, gate, |f| {
                let next = f.slot + 1;
                jump(f, next);
            });
        }
        assert_eq!(f.sent, vec![1], "the second Next waits for the first answer");
        reply(&mut f, 1);
        assert_eq!(f.sent, vec![1, 2]);
        reply(&mut f, 2);
        assert_eq!(f.slot, 2);
    }

    #[test]
    fn double_move_uses_the_moved_queue() {
        // Two quick "move to end" drags of the current last-but-one row: the second sees the first's result.
        let mut f = new(4);
        for _ in 0..2 {
            run(&mut f, gate, |f| {
                let last = f.len - 1;
                let from = f.slot;
                jump(f, last.min(from + 1));
            });
        }
        reply(&mut f, 1);
        assert_eq!(f.sent, vec![1, 2], "the second move read slot 1, not the stale 0");
    }

    #[test]
    fn nothing_in_flight_runs_at_once() {
        let mut f = new(3);
        run(&mut f, gate, |f| f.slot = 2);
        assert_eq!(f.slot, 2);
    }
}
