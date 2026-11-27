use orbis_db::{OrbisStore, PersistedSession};
use orbis_types::DeckThemeId;
use std::path::PathBuf;

#[test]
fn sqlite_session_roundtrips_cleanly() {
    let tmp = std::env::temp_dir().join(format!("orbis-test-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let store = OrbisStore::open(&tmp, PathBuf::from(".")).expect("open store");
    let ids = vec!["blue-hour".to_string(), "solaris".to_string()];
    let mut session = PersistedSession::default_for(&ids);
    session.volume = 88;
    session.theme = DeckThemeId::WarmAnalogAmber;
    session.liked.push("solaris".into());
    store.save_session(&session).expect("save session");

    let loaded = store.load_session(&ids);
    assert_eq!(loaded.volume, 88);
    assert_eq!(loaded.theme, DeckThemeId::WarmAnalogAmber);
    assert_eq!(loaded.liked, vec!["solaris".to_string()]);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn seeded_catalog_hydrates_tracks_and_mixes() {
    let store = OrbisStore::open_default().expect("open default store");
    if OrbisStore::app_support_dir().join("seed/seed.json").exists() {
        let (tracks, mixes) = store.load_catalog();
        assert!(tracks.len() >= 6);
        assert_eq!(mixes.len(), 3);
    }
}
