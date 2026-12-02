use super::reconcile_missing;
use crate::OrbisStore;
use orbis_types::library_query::{LibraryQuery, Listing};
use orbis_types::{StoreWrite, Track};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn track(id: &str, audio_path: PathBuf) -> Track {
    Track {
        id: id.into(),
        title: id.into(),
        album: "A".into(),
        artist: "B".into(),
        genre: "Jazz".into(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path,
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-reconcile-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The first listing page, read on a fresh store so no listing state is reused.
fn shown(dir: &Path) -> Vec<String> {
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.to_path_buf()).unwrap();
    let info = store.open_listing(&Listing::Tracks(LibraryQuery::default())).unwrap();
    store.track_page(info.id, 0).unwrap()
}

/// One pass; the ids it reported as back.
fn pass(db: &crate::OrbisDb) -> (u64, Vec<String>) {
    let mut back = Vec::new();
    let changed = reconcile_missing(db, &mut |ids: Vec<String>| back.extend(ids)).unwrap();
    (changed, back)
}

fn missing(conn: &Connection, id: &str) -> Option<i64> {
    conn.query_row("SELECT missing FROM tracks WHERE id = ?1", [id], |r| r.get(0)).ok()
}

#[test]
fn missing_files_are_hidden_not_deleted() {
    let dir = temp_dir("hidden");
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let (gone, kept) = (dir.join("gone.flac"), dir.join("kept.flac"));
    std::fs::write(&gone, b"fLaC").unwrap();
    std::fs::write(&kept, b"fLaC").unwrap();
    let tracks = vec![track("local-gone", gone.clone()), track("local-kept", kept)];
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(Arc::new(tracks.clone())).unwrap();
    assert_eq!(shown(&dir).len(), 2);

    std::fs::remove_file(&gone).unwrap();
    assert_eq!(pass(&db), (1, Vec::new()));
    assert_eq!(missing(&raw, "local-gone"), Some(1), "the row is kept, flagged");
    assert_eq!(shown(&dir), ["local-kept"]);
    // A UI that still lists the track does not bring it back.
    db.sync_display(Arc::new(tracks)).unwrap();
    assert_eq!(shown(&dir), ["local-kept"]);
    assert_eq!(pass(&db), (0, Vec::new()), "a second pass changes nothing");

    std::fs::write(&gone, b"fLaC").unwrap();
    assert_eq!(pass(&db), (1, vec!["local-gone".to_owned()]), "reported back, for the core to adopt");
    assert_eq!(missing(&raw, "local-gone"), Some(0), "same id, back");
    let mut back = shown(&dir);
    back.sort();
    assert_eq!(back, ["local-gone", "local-kept"], "listed again in this session, without a restart");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offline_root_never_prunes() {
    let dir = temp_dir("offline");
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let offline = PathBuf::from(format!("/Volumes/OrbisNotMounted-{}/a.flac", std::process::id()));
    db.store(StoreWrite::UserTracks(vec![track("local-offline", offline)])).unwrap();
    assert_eq!(pass(&db), (0, Vec::new()));
    assert_eq!(missing(&raw, "local-offline"), Some(0), "an unmounted volume is offline, not missing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_hides_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("unreadable");
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let locked = dir.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("a.flac"), b"fLaC").unwrap();
    db.store(StoreWrite::UserTracks(vec![track("local-locked", locked.join("a.flac"))])).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let changed = reconcile_missing(&db, &mut |_: Vec<String>| {});
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(changed.unwrap(), 0);
    assert_eq!(missing(&raw, "local-locked"), Some(0), "a permission error is not a deletion");
    let _ = std::fs::remove_dir_all(&dir);
}
