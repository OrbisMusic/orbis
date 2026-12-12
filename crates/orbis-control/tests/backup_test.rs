#![allow(clippy::unwrap_used)]

use orbis_control::{CoreHandle, LocalCatalog, backup};
use orbis_types::{BackupConfig, BackupScope, OrbisPaths, PersistedSession, Playlist, StoreWrite, Track};
use std::fs;

fn track(id: &str, title: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: "Album".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 120.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/m/{id}.flac").into(),
    }
}

#[test]
fn backup_and_selective_restore_preserve_unselected_scopes() {
    let root = std::env::temp_dir().join(format!("orbis-backup-it-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let paths = OrbisPaths::from_root(&root);
    let local = LocalCatalog::open(&paths.db_file, root.clone()).unwrap();
    let (tx, _rx) = async_channel::unbounded();
    let core = local.attach(CoreHandle::from_channel(tx, Default::default()), true);
    let db = local.writer();

    db.store(StoreWrite::UserTracks(vec![track("t1", "Song One")])).unwrap();
    let mut sess = PersistedSession {
        liked: vec!["t1".into()],
        playlists: vec![Playlist { key: "p1".into(), name: "Old PL".into(), songs: vec!["t1".into()], smart: None }],
        ..Default::default()
    };
    db.store(StoreWrite::Session(Box::new(sess.clone()))).unwrap();

    let packs_dir = root.join("packs");
    fs::create_dir_all(packs_dir.join("themes")).unwrap();
    fs::write(packs_dir.join("themes/custom.json"), r#"{"id":"custom"}"#).unwrap();

    let backup_dir = root.join("backups");
    let cfg = BackupConfig { local_dir: Some(backup_dir.clone()), retention: 2, ..Default::default() };

    let snap = backup::create_backup(&core, &cfg, &sess, &packs_dir, "v1").unwrap();
    assert!(snap.size_bytes > 0);
    assert_eq!(db.track_count().unwrap(), 1);
    assert_eq!(backup::list_backups(&cfg, false).len(), 1);

    // Mutate catalog + user data after snapshot.
    db.store(StoreWrite::UserTracks(vec![track("t2", "Song Two")])).unwrap();
    assert_eq!(db.track_count().unwrap(), 2);
    sess.liked.push("t2".into());
    db.store(StoreWrite::Session(Box::new(sess.clone()))).unwrap();

    // Restore ONLY Catalog: current liked list (`["t1", "t2"]`) must survive!
    let catalog_only = BackupScope { catalog: true, user_data: false, settings: false, packs: false };
    let out = backup::restore_backup(&core, &cfg, &snap, catalog_only, &sess, &packs_dir).unwrap();
    assert!(out.restored_catalog);
    assert!(out.auto_snapshot.is_some());
    assert_eq!(db.track_count().unwrap(), 1);
    let reloaded = LocalCatalog::open(&paths.db_file, root.clone()).unwrap();
    assert_eq!(reloaded.session(&[]).expect("load session").liked, vec!["t1".to_string(), "t2".to_string()]);

    // Retention keeps at most 2 archives (pre-restore + v1 = 2; adding one more trims oldest).
    backup::create_backup(&core, &cfg, &sess, &packs_dir, "v2").unwrap();
    assert!(backup::list_backups(&cfg, false).len() <= 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn restore_with_retention_one_keeps_source_backup() {
    let root = std::env::temp_dir().join(format!("orbis-backup-ret1-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let paths = OrbisPaths::from_root(&root);
    let local = LocalCatalog::open(&paths.db_file, root.clone()).unwrap();
    let (tx, _rx) = async_channel::unbounded();
    let core = local.attach(CoreHandle::from_channel(tx, Default::default()), true);
    let db = local.writer();
    db.store(StoreWrite::UserTracks(vec![track("t1", "Song One")])).unwrap();

    let sess = PersistedSession::default();
    let packs_dir = root.join("packs");
    let cfg = BackupConfig { local_dir: Some(root.join("backups")), retention: 1, ..Default::default() };
    let snap = backup::create_backup(&core, &cfg, &sess, &packs_dir, "v1").unwrap();
    db.store(StoreWrite::UserTracks(vec![track("t2", "Song Two")])).unwrap();
    assert_eq!(db.track_count().unwrap(), 2);

    let out = backup::restore_backup(&core, &cfg, &snap, BackupScope { catalog: true, ..Default::default() }, &sess, &packs_dir).unwrap();
    assert!(out.restored_catalog);
    assert!(snap.local_path.as_ref().is_some_and(|p| p.exists()), "restored backup must not be pruned by pre-restore");
    assert_eq!(db.track_count().unwrap(), 1);
    let _ = fs::remove_dir_all(&root);
}
