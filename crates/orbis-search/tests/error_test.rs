#![allow(clippy::unwrap_used)]
use orbis_search::{Error, SearchIndex};

#[test]
fn opening_an_index_under_a_regular_file_is_an_io_error() {
    let file = std::env::temp_dir().join(format!("orbis-search-not-a-dir-{}", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    assert!(matches!(SearchIndex::open(&file.join("index")), Err(Error::Io(_))));
    let _ = std::fs::remove_file(&file);
}
