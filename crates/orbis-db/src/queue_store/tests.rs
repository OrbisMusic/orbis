use super::{QueueEntry, QueueModel};
use orbis_types::catalog_keys::build_shuffled_queue;
use std::collections::HashSet;

mod oracle;
mod persist;

/// A test id (at most 8 ASCII bytes) packed into a row number, so the string-based reference stays readable.
fn row(id: &str) -> i64 {
    let mut b = [0_u8; 8];
    b[..id.len()].copy_from_slice(id.as_bytes());
    i64::from_le_bytes(b)
}
fn name(row: i64) -> String {
    String::from_utf8(row.to_le_bytes().into_iter().take_while(|&c| c != 0).collect()).unwrap()
}
fn dur_of(id: &str) -> f32 {
    id.len() as f32
}
fn entries(ids: &[String]) -> Vec<QueueEntry> {
    ids.iter().map(|id| entry(id)).collect()
}
fn entry(id: &str) -> QueueEntry {
    QueueEntry::new(row(id), dur_of(id))
}
fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}
fn queue_of(m: &QueueModel) -> Vec<String> {
    m.queue.iter().map(|e| name(e.row)).collect()
}
fn base_of(m: &QueueModel) -> Vec<String> {
    m.base.iter().map(|&r| name(r)).collect()
}

#[test]
fn queue_entry_is_16_bytes() {
    assert_eq!(std::mem::size_of::<QueueEntry>(), 16);
}

#[test]
fn replace_and_shuffle_match_vec_model() {
    let mut qm = QueueModel::default();
    let base: Vec<String> = (0..40).map(|i| format!("t{}", i % 30)).collect();
    assert!(qm.replace(entries(&base), Some((7, 0xDEAD_BEEF))));
    assert!(qm.shuffled());
    assert_eq!(queue_of(&qm), build_shuffled_queue(&base, 7, 0xDEAD_BEEF));
    assert_eq!(base_of(&qm), base);
    qm.reshuffle(Some(row("t12")), 42);
    assert_eq!(queue_of(&qm), build_shuffled_queue(&base, 12, 42));
    qm.reshuffle(Some(row("absent")), 43);
    assert_eq!(queue_of(&qm), build_shuffled_queue(&base, 0, 43));
    assert!(qm.queue.iter().all(|e| e.dur == dur_of(&name(e.row))));
    qm.unshuffle();
    assert!(!qm.shuffled());
    assert_eq!(queue_of(&qm), base);
    assert!(qm.queue.iter().all(|e| e.dur == dur_of(&name(e.row))));
    assert!(qm.replace(entries(&base), None));
    assert!(!qm.shuffled());
    assert_eq!(queue_of(&qm), base);
    assert_eq!(qm.len(), 40);
    assert_eq!(qm.row_at(3).map(name), Some("t3".to_string()));
    assert_eq!(qm.row_at(40), None);
    assert_eq!(qm.position_of(row("t5")), Some(5), "first match");
    assert_eq!(qm.base_position_of(row("t5")), Some(5));
    assert_eq!(qm.position_of(row("nope")), None);
}

#[test]
fn empty_replace_is_a_no_op() {
    let mut qm = QueueModel::default();
    qm.replace(entries(&ids(&["a", "b"])), None);
    let rev = qm.rev();
    assert!(!qm.replace(Vec::new(), Some((0, 1))));
    assert_eq!(qm.rev(), rev);
    assert!(!qm.shuffled());
    assert_eq!(queue_of(&qm), ids(&["a", "b"]));
}

#[test]
fn undo_restores_one_level() {
    let mut qm = QueueModel::default();
    assert_eq!(qm.undo(), None);
    let start = ids(&["a", "b", "c", "b"]);
    qm.replace(entries(&start), None);
    qm.save_undo(1);
    qm.clear();
    assert_eq!(qm.undo(), Some(1));
    assert_eq!(queue_of(&qm), start);
    assert_eq!(base_of(&qm), start);
    assert_eq!(qm.undo(), None, "a single level");

    // A dedupe saves undo only when it removed something (today's `dedupe_queue_upcoming`).
    qm.save_undo(2);
    qm.truncate_after(2);
    assert!(!qm.dedupe_from(0));
    assert_eq!(qm.undo(), Some(2), "a no-op dedupe keeps the earlier undo");
    assert!(qm.dedupe_from(0));
    assert_eq!(queue_of(&qm), ids(&["a", "b", "c"]));
    assert_eq!(qm.undo(), Some(0));
    assert_eq!(queue_of(&qm), start);
}

#[test]
fn undo_after_a_library_removal_keeps_the_playing_track() {
    let mut qm = QueueModel::default();
    qm.replace(entries(&ids(&["a", "b", "c", "d", "e"])), None);
    qm.save_undo(2); // playing "c"
    qm.truncate_after(2);
    qm.remove_ids(&HashSet::from([row("a")]));
    let slot = qm.undo().unwrap();
    assert_eq!(name(qm.queue[slot as usize].row), "c");
}

#[test]
fn remove_ids_reports_positions() {
    let mut qm = QueueModel::default();
    qm.replace(entries(&ids(&["a", "b", "c", "d"])), Some((1, 5)));
    let q = queue_of(&qm);
    qm.append(entries(&ids(&["a", "e"])));
    let gone: HashSet<String> = ids(&["a", "d"]).into_iter().collect();
    let gone_rows: HashSet<i64> = gone.iter().map(|id| row(id)).collect();
    let want: Vec<u64> = q.iter().chain(&ids(&["a", "e"])).enumerate().filter(|(_, id)| gone.contains(*id)).map(|(i, _)| i as u64).collect();
    assert_eq!(qm.remove_ids(&gone_rows), want);
    let left: Vec<String> = q.iter().filter(|id| !gone.contains(*id)).cloned().chain(["e".to_string()]).collect();
    assert_eq!(queue_of(&qm), left);
    assert_eq!(base_of(&qm), ids(&["b", "c", "e"]));
    let rev = qm.rev();
    assert!(qm.remove_ids(&gone_rows).is_empty());
    assert_eq!(qm.rev(), rev);
}

#[test]
fn window_is_capped_at_500() {
    let mut qm = QueueModel::default();
    let all: Vec<String> = (0..600).map(|i| format!("t{i}")).collect();
    qm.append(entries(&all));
    let w = |s, l| qm.window(s, l).iter().map(|e| name(e.row)).collect::<Vec<_>>();
    assert_eq!(w(0, 1000), all[..500]);
    assert_eq!(w(550, 100), all[550..]);
    assert!(w(600, 10).is_empty());
    assert!(w(700, 10).is_empty());
}

#[test]
fn remaining_secs_sums_after_slot() {
    let mut qm = QueueModel::default();
    let e = |id: &str, dur| QueueEntry::new(row(id), dur);
    qm.replace(vec![e("a", 10.0), e("b", 20.0), e("c", 30.0), e("a", 10.0)], None);
    assert_eq!(qm.remaining_secs(0), 60.0);
    assert_eq!(qm.remaining_secs(1), 40.0);
    assert_eq!(qm.remaining_secs(3), 0.0);
    assert_eq!(qm.remaining_secs(9), 0.0);
}
