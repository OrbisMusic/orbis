//! Queue edit rules shared by the UI's Vec queue and `orbis_db::queue_store::QueueModel`.

use std::collections::HashSet;
use std::hash::Hash;

pub fn reorder_slot<T>(queue: &mut Vec<T>, current_slot: &mut usize, from: usize, to: usize) -> bool {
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

pub fn remove_slot<T>(queue: &mut Vec<T>, current_slot: &mut usize, idx: usize) -> bool {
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

pub fn dedupe_upcoming<T: Clone + Eq + Hash>(queue: &mut Vec<T>, slot: usize) -> usize {
    if slot >= queue.len() {
        return 0;
    }
    let mut seen: HashSet<T> = HashSet::with_capacity(queue.len() - slot);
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

/// Shuffle-mode removals: drop base entries whose id no longer appears anywhere in the live queue.
pub fn retain_queued<T: AsRef<str>>(base: &mut Vec<T>, queue: &[T]) {
    let live: HashSet<&str> = queue.iter().map(AsRef::as_ref).collect();
    base.retain(|id| live.contains(id.as_ref()));
}
