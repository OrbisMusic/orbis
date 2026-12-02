#![allow(clippy::unwrap_used)]
use orbis_db::{Error, OrbisDb};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-db-error-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn open_under_a_regular_file_is_an_io_error() {
    let dir = scratch("io");
    let file = dir.join("not-a-dir");
    std::fs::write(&file, b"x").unwrap();
    assert!(matches!(OrbisDb::open(&file.join("orbis.sqlite")), Err(Error::Io(_))));
}

#[test]
fn opening_a_directory_as_the_database_is_a_sqlite_error() {
    let dir = scratch("sqlite");
    assert!(matches!(OrbisDb::open(&dir), Err(Error::Sqlite(_))));
}

#[test]
fn json_and_writer_errors_keep_their_messages() {
    let json = serde_json::from_str::<u8>("x").unwrap_err();
    let text = json.to_string();
    assert_eq!(Error::from(json).to_string(), text);
    assert_eq!(Error::WriterGone.to_string(), "db writer actor stopped");
}
