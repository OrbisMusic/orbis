use super::*;

fn conn() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE kv_state (key TEXT PRIMARY KEY, val TEXT NOT NULL); CREATE TABLE tracks (track_row INTEGER PRIMARY KEY, cluster_key TEXT, artist TEXT, genre TEXT);")
        .unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn
}

fn queue(conn: &Connection, key: &str) {
    enqueue(conn, key, "Unknown Artist", "", true).unwrap();
}

fn set_due(conn: &Connection, key: &str, due: i64) {
    assert_eq!(conn.execute("UPDATE enrich_jobs SET due = ?2 WHERE id = ?1", params![key, due]).unwrap(), 1);
}

fn ids(conn: &Connection, first: &[(EnrichKind, String)], now: i64) -> Vec<String> {
    next_jobs(conn, first, 10, now).unwrap().into_iter().map(|j| j.id).collect()
}

#[test]
fn newest_first_and_the_open_page_ahead_of_them() {
    let c = conn();
    for (key, due) in [("old", -100), ("new", -300), ("mid", -200)] {
        queue(&c, key);
        set_due(&c, key, due);
    }
    assert_eq!(ids(&c, &[], 1_000), ["new", "mid", "old"]);
    assert_eq!(ids(&c, &[(EnrichKind::Album, "old".into()), (EnrichKind::Album, "absent".into())], 1_000), ["old", "new", "mid"]);
}

#[test]
fn an_answer_settles_the_job_and_a_failure_is_retried_later_each_time() {
    let c = conn();
    queue(&c, "a");
    let mut now = 1_000;
    for wait in [60, 3_600, 86_400, 86_400] {
        let job = next_jobs(&c, &[], 1, now).unwrap().remove(0);
        assert!(settle_at(&c, &job, EnrichOutcome::Failed, now).unwrap());
        assert!(ids(&c, &[], now + wait - 1).is_empty(), "too early after {wait} s");
        now += wait;
        assert_eq!(ids(&c, &[], now), ["a"]);
    }
    let job = next_jobs(&c, &[], 1, now).unwrap().remove(0);
    settle_at(&c, &job, EnrichOutcome::NoMatch, now).unwrap();
    assert!(ids(&c, &[], now + 29 * 86_400).is_empty());
    let job = next_jobs(&c, &[], 1, now + 30 * 86_400).unwrap().remove(0);
    settle_at(&c, &job, EnrichOutcome::Done, now).unwrap();
    assert!(ids(&c, &[(EnrichKind::Album, "a".into())], i64::MAX).is_empty(), "done stays done, even for the open page");
}

#[test]
fn a_file_ingested_again_while_its_job_runs_stays_queued() {
    let c = conn();
    queue(&c, "a");
    set_due(&c, "a", -5);
    let job = next_jobs(&c, &[], 1, 1).unwrap().remove(0);
    queue(&c, "a");
    assert!(!settle_at(&c, &job, EnrichOutcome::Done, 1).unwrap());
    assert!(!settle_at(&c, &job, EnrichOutcome::Gone, 1).unwrap());
    let again = next_jobs(&c, &[], 1, 1).unwrap().remove(0);
    assert!(settle_at(&c, &again, EnrichOutcome::Gone, 1).unwrap());
    assert!(ids(&c, &[], i64::MAX).is_empty());
}

#[test]
fn artists_are_queued_once_by_key_and_placeholders_never() {
    let c = conn();
    enqueue(&c, "k1", " Bond ", "Pop", true).unwrap();
    enqueue(&c, "k2", "BOND", "Rock", true).unwrap();
    enqueue(&c, "k3", "Various Artists", "", true).unwrap();
    enqueue(&c, "k4", "", "", true).unwrap();
    let artists: Vec<EnrichJob> = next_jobs(&c, &[], 10, 1).unwrap().into_iter().filter(|j| j.kind == EnrichKind::Artist).collect();
    assert_eq!(artists.iter().map(|j| (j.id.as_str(), j.name.as_str(), j.genre.as_str())).collect::<Vec<_>>(), [("bond", "Bond", "Pop")]);
}

#[test]
fn the_backfill_walks_every_track_once_and_leaves_settled_jobs_alone() {
    let mut c = conn();
    let rows = BACKFILL_ROWS + 1;
    c.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1) INSERT INTO tracks SELECT i, 'k' || i, '', '' FROM n", [rows])
        .unwrap();
    queue(&c, "k1");
    let job = next_jobs(&c, &[], 1, 1).unwrap().remove(0);
    settle_at(&c, &job, EnrichOutcome::Done, 1).unwrap();
    c.execute("INSERT INTO kv_state VALUES (?1, ?2)", [AGAIN_KEY, AGAIN_DONE]).unwrap();
    assert!(backfill(&mut c).unwrap());
    assert!(backfill(&mut c).unwrap(), "a second batch holds the last row");
    assert!(!backfill(&mut c).unwrap());
    let count = |state: i64| c.query_row("SELECT COUNT(*) FROM enrich_jobs WHERE state = ?1", [state], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!((count(DONE), count(PENDING)), (1, rows - 1));
}

#[test]
fn settled_albums_are_asked_again_once() {
    let mut c = conn();
    let rows = BACKFILL_ROWS + 1;
    c.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1) INSERT INTO enrich_jobs SELECT 0, 'k' || i, '', '', 2 + i % 2, 5, 0 FROM n", [rows])
        .unwrap();
    c.execute("INSERT INTO enrich_jobs VALUES (1, 'bond', 'Bond', '', 3, 5, 0), (0, 'failed', '', '', 1, 9, 2)", []).unwrap();
    let pending = |c: &Connection| c.query_row("SELECT COUNT(*) FROM enrich_jobs WHERE state = 0", [], |r| r.get::<_, i64>(0)).unwrap();
    while backfill(&mut c).unwrap() {}
    assert_eq!(pending(&c), rows, "every settled album, no artist, and a failed one keeps its wait");
    let job = next_jobs(&c, &[], 1, 1).unwrap().remove(0);
    settle_at(&c, &job, EnrichOutcome::Done, 1).unwrap();
    assert!(!backfill(&mut c).unwrap());
    assert_eq!(pending(&c), rows - 1, "only once");
}

#[test]
fn the_next_jobs_come_off_the_index_without_a_sort() {
    let c = conn();
    let mut stmt = c.prepare(&format!("EXPLAIN QUERY PLAN {NEXT_SQL}")).unwrap();
    let mut rows = stmt.raw_query();
    let mut plan = Vec::<String>::new();
    while let Some(r) = rows.next().unwrap() {
        plan.push(r.get(3).unwrap());
    }
    assert!(plan.iter().any(|d| d.contains("USING INDEX idx_enrich_due (state=? AND due<?)")), "{plan:?}");
    assert!(!plan.iter().any(|d| d.contains("TEMP B-TREE")), "{plan:?}");
}
