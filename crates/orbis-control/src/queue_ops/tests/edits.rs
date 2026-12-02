use super::{all_playable, current, edit, fresh_dir, ids, open_db, replace, set_queue, snap, track, tracks};
use crate::OrbisCore;
use orbis_types::{OrbisCommand, OrbisResponse, QueueEdit, QueueFill};
use std::sync::Arc;

#[test]
fn append_radio_adds_unqueued_picks_and_starts_an_empty_queue() {
    let dir = fresh_dir("radio");
    let core = OrbisCore::start(&dir, open_db(&dir), all_playable(&dir, &["a", "b", "c", "d"])).unwrap();
    snap(&core, OrbisCommand::QueueEdit { edit: QueueEdit::ClearAll });
    let s = edit(&core, QueueEdit::AppendRadio { count: 2 });
    assert_eq!((s.queue_len, s.slot, s.playing), (2, 0, true), "an empty queue starts playing the picks");
    let s = edit(&core, QueueEdit::AppendRadio { count: 2 });
    let mut all = vec![current(&s).to_string()];
    all.extend(s.upcoming.clone());
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 4, "unqueued tracks come first, so nothing repeats");
    assert!(s.queue_can_undo);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn radio_ranks_within_candidates_only() {
    let dir = fresh_dir("radio-cap");
    let n = orbis_db::ORBIT_CANDIDATES + 52;
    let all: Vec<String> = (0..n).map(|i| format!("t{i}")).collect();
    let core = OrbisCore::start(&dir, open_db(&dir), all.iter().map(|id| track(id)).collect::<Vec<_>>()).unwrap();
    set_queue(&core, &["t0"], 0);
    // Asked for every track: only the sample around the seed (the seed itself left out) is ranked.
    let s = edit(&core, QueueEdit::AppendRadio { count: n as u64 });
    assert_eq!(s.queue_len, orbis_db::ORBIT_CANDIDATES as u64, "the seed plus the other candidates, never the whole catalog");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remove_current_reloads_keeps_play_state() {
    let dir = fresh_dir("rm-cur");
    let core = OrbisCore::start(&dir, open_db(&dir), all_playable(&dir, &["a", "b", "c"])).unwrap();
    set_queue(&core, &["a", "b", "c"], 1);
    let s = edit(&core, QueueEdit::Remove { positions: vec![1] });
    assert_eq!((s.slot, current(&s), s.playing, s.queue_len), (1, "c", true, 2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remove_last_row_stops_and_zeroes() {
    let dir = fresh_dir("rm-last");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["a"])).unwrap();
    set_queue(&core, &["a"], 0);
    let s = edit(&core, QueueEdit::Remove { positions: vec![0] });
    assert_eq!((s.queue_len, s.playing, current(&s)), (0, false, ""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn undo_after_remove_restores() {
    let dir = fresh_dir("undo");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["a", "b", "c"])).unwrap();
    set_queue(&core, &["a", "b", "c"], 0);
    assert_eq!(edit(&core, QueueEdit::Remove { positions: vec![1] }).queue_len, 2);
    let s = edit(&core, QueueEdit::Undo);
    assert_eq!((s.queue_len, s.upcoming.clone(), current(&s)), (3, vec!["b".to_string(), "c".into()], "a"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reshuffle_anchors_current_first_and_unshuffle_returns() {
    let dir = fresh_dir("shuffle");
    let ids: Vec<String> = (0..10).map(|i| format!("t{i}")).collect();
    let core = OrbisCore::start(&dir, open_db(&dir), ids.iter().map(|id| track(id)).collect::<Vec<_>>()).unwrap();
    replace(&core, ids.clone(), 3, true);
    let s = edit(&core, QueueEdit::Reshuffle { seed: 7 });
    assert_eq!((s.slot, current(&s), s.queue_len), (0, "t3", 10));
    let mut rest = s.upcoming.clone();
    rest.sort();
    assert_eq!(rest, ids.iter().filter(|id| *id != "t3").cloned().collect::<Vec<_>>());
    let s = edit(&core, QueueEdit::Unshuffle);
    assert_eq!((s.slot, current(&s)), (3, "t3"));
    assert_eq!(s.upcoming, ids[4..]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edits_around_the_current_track_do_not_reload_it() {
    let dir = fresh_dir("edits");
    let core = OrbisCore::start(&dir, open_db(&dir), all_playable(&dir, &["a", "b", "c", "d"])).unwrap();
    set_queue(&core, &["a", "b", "c", "d", "b"], 1);
    let s = edit(&core, QueueEdit::Move { from: 4, to: 2 });
    assert_eq!((s.slot, current(&s), s.upcoming.clone()), (1, "b", vec!["b".into(), "c".into(), "d".into()]));
    let s = edit(&core, QueueEdit::Dedupe);
    assert_eq!(s.upcoming, ["c", "d"]);
    let s = edit(&core, QueueEdit::CopyOrMoveNext { idx: 0 });
    assert_eq!(s.upcoming[0], "a", "a history row is copied after the current one");
    let s = edit(&core, QueueEdit::InsertNext { id: "d".into() });
    assert_eq!(s.upcoming[0], "d");
    let s = edit(&core, QueueEdit::Append { ids: vec!["a".into()] });
    assert_eq!(s.upcoming.last().map(String::as_str), Some("a"));
    let s = edit(&core, QueueEdit::ClearHistory);
    assert_eq!((s.slot, current(&s)), (0, "b"));
    let s = edit(&core, QueueEdit::ClearUpcoming);
    assert_eq!((s.queue_len, current(&s), s.playing), (1, "b", true));
    let s = edit(&core, QueueEdit::ClearAll);
    assert_eq!((s.queue_len, s.playing), (0, false));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replace_jump_and_window() {
    let dir = fresh_dir("replace");
    let ids: Vec<String> = (0..20).map(|i| format!("t{i}")).collect();
    let core = OrbisCore::start(&dir, open_db(&dir), ids.iter().map(|id| track(id)).collect::<Vec<_>>()).unwrap();
    let fill = |pos: u64, shuffle_seed| QueueFill::Ids { ids: [ids.clone(), vec!["unknown".into()]].concat(), pos, shuffle_seed };
    let s = snap(&core, OrbisCommand::ReplaceQueue { fill: fill(5, None), autoplay: true, start_sec: 0.0 });
    assert_eq!((s.queue_len, s.slot, current(&s), s.playing), (20, 5, "t5", true), "unknown ids are dropped");
    let s = snap(&core, OrbisCommand::ReplaceQueue { fill: fill(5, Some(9)), autoplay: true, start_sec: 0.0 });
    assert_eq!((s.slot, current(&s)), (0, "t5"), "shuffled: the anchor plays first");
    let s = snap(
        &core,
        OrbisCommand::ReplaceQueue { fill: QueueFill::Ids { ids: vec!["nope".into()], pos: 0, shuffle_seed: None }, autoplay: true, start_sec: 0.0 },
    );
    assert_eq!(s.queue_len, 20, "nothing valid: the queue is left alone");
    let s = snap(&core, OrbisCommand::QueueJump { slot: 7, autoplay: true });
    assert_eq!(s.slot, 7);
    match core.send_blocking(OrbisCommand::QueueWindow { start: 2, limit: 3 }) {
        OrbisResponse::QueueWindow { start, ids: w } => assert_eq!((start, w.len()), (2, 3)),
        other => panic!("expected a window, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn query_fill_plays_start_id() {
    let dir = fresh_dir("query");
    let all = all_playable(&dir, &["a", "b", "c", "d"]);
    let db = open_db(&dir);
    db.store(orbis_types::StoreWrite::UserTracks(all.clone())).unwrap();
    db.sync_display(Arc::new(all.clone())).unwrap();
    let core = OrbisCore::start(&dir, db, all).unwrap();
    let query = orbis_types::library_query::LibraryQuery { sort: orbis_types::library_query::QuerySort::Index, ..Default::default() };
    let fill = QueueFill::Query { query, start_id: Some("c".into()), shuffle_seed: None };
    let s = snap(&core, OrbisCommand::ReplaceQueue { fill, autoplay: true, start_sec: 0.0 });
    assert_eq!((s.queue_len, s.slot, current(&s)), (4, 2, "c"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn append_query_adds_the_listing_in_its_order() {
    let dir = fresh_dir("append-query");
    let all = all_playable(&dir, &["a", "b", "c"]);
    let db = open_db(&dir);
    db.store(orbis_types::StoreWrite::UserTracks(all.clone())).unwrap();
    db.sync_display(Arc::new(all.clone())).unwrap();
    let core = OrbisCore::start(&dir, db, all).unwrap();
    set_queue(&core, &["c"], 0);
    let query = orbis_types::library_query::LibraryQuery { sort: orbis_types::library_query::QuerySort::Index, asc: false, ..Default::default() };
    let s = edit(&core, QueueEdit::AppendQuery { query });
    assert_eq!((s.queue_len, s.slot), (4, 0));
    assert_eq!(ids(&core), ["c", "c", "b", "a"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remove_ids_drops_every_copy_and_follows_the_slot() {
    let dir = fresh_dir("rm-ids");
    let core = OrbisCore::start(&dir, open_db(&dir), all_playable(&dir, &["a", "b", "c", "d"])).unwrap();
    set_queue(&core, &["b", "a", "b", "c", "d"], 3);
    let s = edit(&core, QueueEdit::RemoveIds { ids: vec!["b".into()] });
    assert_eq!((s.queue_len, s.slot, current(&s)), (3, 1, "c"));
    let s = edit(&core, QueueEdit::RemoveIds { ids: vec!["c".into()] });
    assert_eq!((s.queue_len, s.slot, current(&s), s.playing), (2, 1, "d", true), "the current one gone: the next one plays");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_ids_are_rejected_and_counted() {
    let dir = fresh_dir("rejected");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["a", "b"])).unwrap();
    let s = replace(&core, vec!["a".into(), "nope".into(), "b".into()], 0, false);
    assert_eq!((s.queue_len, s.rejected), (2, 1));
    let s = edit(&core, QueueEdit::Append { ids: vec!["x".into(), "a".into(), "y".into()] });
    assert_eq!((s.queue_len, s.rejected), (3, 2));
    let s = edit(&core, QueueEdit::InsertNext { id: "z".into() });
    assert_eq!((s.queue_len, s.rejected), (3, 1));
    let s = snap(&core, OrbisCommand::EnqueueTrack { track_id: "zz".into() });
    assert_eq!((s.queue_len, s.rejected), (3, 1));
    let s = snap(&core, OrbisCommand::PlayTrack { track_id: "zz".into(), policy: orbis_types::PlaybackPolicy::InterruptCurrent });
    assert_eq!((s.queue_len, s.rejected), (3, 1));
    assert_eq!(snap(&core, OrbisCommand::GetSnapshot).rejected, 0, "only the answer to an enqueue counts");
    assert_eq!(ids(&core), ["a", "b", "a"]);
    let _ = std::fs::remove_dir_all(&dir);
}
