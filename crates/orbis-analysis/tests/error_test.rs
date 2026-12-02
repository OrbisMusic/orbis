use orbis_analysis::{Error, analyze_track_file};

#[test]
fn analysing_a_missing_file_is_a_decode_error() {
    let missing = std::env::temp_dir().join(format!("orbis-analysis-missing-{}.flac", std::process::id()));
    assert!(matches!(analyze_track_file("t", &missing), Err(Error::Decode(_))));
}
