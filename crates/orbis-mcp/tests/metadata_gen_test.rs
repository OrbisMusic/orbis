use orbis_mcp::lyrics_fetch::select_lrclib_search_lyrics;
use orbis_mcp::metadata_gen::{parse_album_metadata_json, parse_track_metadata_json};

#[test]
fn parses_fenced_metadata_json_with_null_collections_and_strings() {
    let album_raw = "```json\n{\n  \"release_date\": \"2024\",\n  \"record_label\": null,\n  \"genres\": null,\n  \"producers\": null,\n  \"personnel\": null,\n  \"review_summary\": null,\n  \"highlights\": [\"Warm bassline\"]\n}\n```";
    let album = parse_album_metadata_json(album_raw).expect("album json tolerates nulls");
    assert_eq!(album.release_date.as_deref(), Some("2024"));
    assert!(album.genres.is_empty());
    assert!(album.producers.is_empty());
    assert_eq!(album.review_summary, "");
    assert_eq!(album.highlights, vec!["Warm bassline"]);

    let track_raw = "Here is the JSON:\n{\n  \"bpm\": 118.0,\n  \"musical_key\": \"D minor\",\n  \"is_instrumental\": null,\n  \"composers\": null,\n  \"performers\": null,\n  \"sonic_profile\": null,\n  \"liner_notes\": null,\n  \"lyrics_lrc\": null\n}";
    let track = parse_track_metadata_json(track_raw).expect("track json tolerates nulls");
    assert_eq!(track.bpm, Some(118.0));
    assert!(!track.is_instrumental);
    assert!(track.composers.is_empty());
    assert_eq!(track.liner_notes, "");
    assert!(!track.has_lyrics());
}

#[test]
fn lrclib_search_filter_rejects_mismatched_duration_artist_and_instrumental() {
    let payload = r#"[
        {"artistName":"Other Metal Band","duration":260.0,"instrumental":false,"syncedLyrics":"[00:01.00]Wrong song"},
        {"artistName":"Aster Vale","duration":41.0,"instrumental":true,"syncedLyrics":"[00:01.00]Ignored"},
        {"artistName":"Aster Vale","duration":42.0,"instrumental":false,"plainLyrics":"Plain line"},
        {"artistName":"Aster Vale","duration":40.5,"instrumental":false,"syncedLyrics":"[00:01.00]Correct synced line"}
    ]"#;
    let (lrc, src) = select_lrclib_search_lyrics(payload, "Aster Vale", 40.0)
        .expect("picks synced matching track");
    assert_eq!(src, "LRCLIB Synced");
    assert!(lrc.contains("Correct synced line"));

    // Short 40s track must NOT match a 260s song even when artist is unknown.
    let mismatch_only = r#"[{"artistName":"Someone","duration":260.0,"instrumental":false,"syncedLyrics":"[00:01.00]Too long"}]"#;
    assert!(select_lrclib_search_lyrics(mismatch_only, "", 40.0).is_none());

    // Wrong artist rejected even with matching duration.
    let wrong_artist = r#"[{"artistName":"Totally Different","duration":40.0,"instrumental":false,"syncedLyrics":"[00:01.00]Nope"}]"#;
    assert!(select_lrclib_search_lyrics(wrong_artist, "Aster Vale", 40.0).is_none());
}
