//! `QueueModel` edits against copies of today's UI helpers (orbis-ui/src/queue/logic.rs before the move).

use super::{QueueModel, base_of, dur_of, entries, entry, ids, name, queue_of};
use orbis_types::catalog_keys::build_shuffled_queue;
use std::collections::HashSet;

fn reorder_slot(queue: &mut Vec<String>, current_slot: &mut usize, from: usize, to: usize) -> bool {
    if from == to || from >= queue.len() || to >= queue.len() {
        return false;
    }
    let item = queue.remove(from);
    queue.insert(to, item);
    if *current_slot == from {
        *current_slot = to;
    } else if from < *current_slot && to >= *current_slot {
        *current_slot -= 1;
    } else if from > *current_slot && to <= *current_slot {
        *current_slot += 1;
    }
    true
}

fn remove_slot(queue: &mut Vec<String>, current_slot: &mut usize, idx: usize) -> bool {
    if idx >= queue.len() {
        return false;
    }
    queue.remove(idx);
    if queue.is_empty() {
        *current_slot = 0;
    } else if idx < *current_slot {
        *current_slot -= 1;
    } else if *current_slot >= queue.len() {
        *current_slot = queue.len() - 1;
    }
    true
}

fn dedupe_upcoming(queue: &mut Vec<String>, slot: usize) -> usize {
    if slot >= queue.len() {
        return 0;
    }
    let mut seen: HashSet<String> = HashSet::with_capacity(queue.len() - slot);
    seen.insert(queue[slot].clone());
    let mut write = slot + 1;
    let mut removed = 0_usize;
    for read in (slot + 1)..queue.len() {
        if seen.insert(queue[read].clone()) {
            if write != read {
                queue.swap(write, read);
            }
            write += 1;
        } else {
            removed += 1;
        }
    }
    queue.truncate(write);
    removed
}

fn retain_queued(base: &mut Vec<String>, queue: &[String]) {
    let live: HashSet<&str> = queue.iter().map(String::as_str).collect();
    base.retain(|id| live.contains(id.as_str()));
}

/// `session.queue` / `session.base_queue` driven by today's `queue/ops.rs` and `play_track_next` code paths.
#[derive(Debug, Default)]
struct Model {
    q: Vec<String>,
    base: Vec<String>,
}

impl Model {
    fn sync(&mut self, shuffled: bool) {
        if shuffled { retain_queued(&mut self.base, &self.q) } else { self.base = self.q.clone() }
    }
    fn move_row(&mut self, from: usize, to: usize, shuffled: bool) {
        let mut slot = 0;
        if reorder_slot(&mut self.q, &mut slot, from, to) {
            self.sync(shuffled)
        }
    }
    fn copy_or_move_next(&mut self, idx: usize, slot: usize, shuffled: bool) {
        if idx >= self.q.len() || idx == slot {
            return;
        }
        let target = (slot + 1).min(self.q.len());
        if idx < slot {
            let id = self.q[idx].clone();
            self.q.insert(target, id);
        } else {
            let last = self.q.len() - 1;
            let mut s = slot;
            reorder_slot(&mut self.q, &mut s, idx, target.min(last));
        }
        self.sync(shuffled);
    }
    fn remove_rows(&mut self, positions: &[usize], shuffled: bool) {
        let mut sorted = positions.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let mut slot = 0;
        let mut any = false;
        for &p in sorted.iter().rev() {
            any |= remove_slot(&mut self.q, &mut slot, p);
        }
        if any {
            self.sync(shuffled)
        }
    }
    fn truncate_after(&mut self, slot: usize, shuffled: bool) {
        if self.q.len() <= slot + 1 {
            return;
        }
        self.q.truncate(slot + 1);
        self.sync(shuffled);
    }
    fn drop_before(&mut self, slot: usize, shuffled: bool) {
        if slot == 0 || self.q.is_empty() {
            return;
        }
        self.q.drain(0..slot);
        self.sync(shuffled);
    }
    fn dedupe_from(&mut self, slot: usize, shuffled: bool) -> bool {
        if dedupe_upcoming(&mut self.q, slot) == 0 {
            return false;
        }
        self.sync(shuffled);
        true
    }
    fn append(&mut self, ids: &[String]) {
        self.q.extend(ids.iter().cloned());
        self.base.extend(ids.iter().cloned());
    }
    fn insert_next(&mut self, id: &str, slot: usize) {
        let target = (slot + 1).min(self.q.len());
        self.q.insert(target, id.to_string());
        if let Some(cur) = self.q.get(slot)
            && let Some(bp) = self.base.iter().position(|x| x == cur)
        {
            self.base.insert(bp + 1, id.to_string());
        } else {
            self.base.push(id.to_string());
        }
    }
}

fn assert_same(qm: &QueueModel, m: &Model, step: &str) {
    assert_eq!(queue_of(qm), m.q, "queue after {step}");
    assert_eq!(base_of(qm), m.base, "base after {step}");
    assert!(qm.queue.iter().all(|e| e.dur == dur_of(&name(e.row))), "durations travel with rows after {step}");
}

#[test]
fn edits_match_vec_model_shuffled_and_not() {
    for shuffled in [false, true] {
        let mut qm = QueueModel::default();
        let start: Vec<String> = ids(&["a", "b", "c", "d", "e", "b", "f", "g", "c", "h", "i", "j"]);
        let mut m = Model { base: start.clone(), q: if shuffled { build_shuffled_queue(&start, 2, 99) } else { start.clone() } };
        qm.replace(entries(&start), shuffled.then_some((2, 99)));
        assert_same(&qm, &m, "replace");

        let rev = qm.rev();
        qm.move_row(5, 5);
        m.move_row(5, 5, shuffled);
        assert_same(&qm, &m, "move same");
        qm.copy_or_move_next(4, 4);
        m.copy_or_move_next(4, 4, shuffled);
        assert_same(&qm, &m, "current is a no-op");
        qm.remove_rows(&[99]);
        assert_same(&qm, &m, "remove out of range");
        assert_eq!(qm.rev(), rev, "no-ops do not bump rev");

        qm.move_row(3, 8);
        m.move_row(3, 8, shuffled);
        assert_same(&qm, &m, "move down");
        qm.move_row(9, 4);
        m.move_row(9, 4, shuffled);
        assert_same(&qm, &m, "move up");
        qm.copy_or_move_next(1, 4);
        m.copy_or_move_next(1, 4, shuffled);
        assert_same(&qm, &m, "copy history next");
        qm.copy_or_move_next(9, 4);
        m.copy_or_move_next(9, 4, shuffled);
        assert_same(&qm, &m, "move upcoming next");
        qm.copy_or_move_next(5, 4);
        m.copy_or_move_next(5, 4, shuffled);
        assert_same(&qm, &m, "already next");
        qm.insert_next(entry("x"), 3);
        m.insert_next("x", 3);
        assert_same(&qm, &m, "insert_next");
        let more = ids(&["y", "a", "z", "y", "j"]);
        qm.append(entries(&more));
        m.append(&more);
        assert_same(&qm, &m, "append");
        qm.remove_rows(&[2]);
        m.remove_rows(&[2], shuffled);
        assert_same(&qm, &m, "remove one");
        qm.remove_rows(&[0, 6, 7, 99]);
        m.remove_rows(&[0, 6, 7, 99], shuffled);
        assert_same(&qm, &m, "remove many");
        assert!(qm.dedupe_from(1));
        assert!(m.dedupe_from(1, shuffled));
        assert_same(&qm, &m, "dedupe");
        assert!(!qm.dedupe_from(1));
        assert!(!m.dedupe_from(1, shuffled));
        assert_same(&qm, &m, "dedupe again");
        qm.drop_before(2);
        m.drop_before(2, shuffled);
        assert_same(&qm, &m, "drop_before");
        qm.truncate_after(5);
        m.truncate_after(5, shuffled);
        assert_same(&qm, &m, "truncate_after");
        qm.truncate_after(9);
        m.truncate_after(9, shuffled);
        assert_same(&qm, &m, "truncate past end");
        qm.insert_next(entry("w"), 9);
        m.insert_next("w", 9);
        assert_same(&qm, &m, "insert_next past end");
        assert!(qm.rev() > rev, "edits bump rev");
        qm.clear();
        m = Model::default();
        assert_same(&qm, &m, "clear");
        qm.insert_next(entry("v"), 0);
        m.insert_next("v", 0);
        assert_same(&qm, &m, "insert_next into empty");
    }
}
