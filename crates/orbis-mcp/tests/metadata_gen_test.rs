use orbis_mcp::lyrics_fetch::select_lrclib_search_lyrics;
use orbis_mcp::metadata_gen::{
    fast_metadata_cli_pref, parse_album_bundle_json, parse_album_metadata_json,
    parse_track_metadata_json,
};
use orbis_types::{AiCliKind, AiCliModelPref};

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
    let (lrc, src) = select_lrclib_search_lyrics(payload, "Aster Vale", 40.0).expect("picks synced matching track");
    assert_eq!(src, "LRCLIB Synced");
    assert!(lrc.contains("Correct synced line"));

    // Short 40s track must NOT match a 260s song even when artist is unknown.
    let mismatch_only = r#"[{"artistName":"Someone","duration":260.0,"instrumental":false,"syncedLyrics":"[00:01.00]Too long"}]"#;
    assert!(select_lrclib_search_lyrics(mismatch_only, "", 40.0).is_none());

    // Wrong artist rejected even with matching duration.
    let wrong_artist = r#"[{"artistName":"Totally Different","duration":40.0,"instrumental":false,"syncedLyrics":"[00:01.00]Nope"}]"#;
    assert!(select_lrclib_search_lyrics(wrong_artist, "Aster Vale", 40.0).is_none());
}

#[test]
fn parses_album_bundle_and_downgrades_cli_effort_for_fast_metadata() {
    let raw = r#"{"album":{"release_date":"2025","highlights":["Lush pads"]},"tracks":[{"track_id":"t1","bpm":92.0}]}"#;
    let (album, tracks) = parse_album_bundle_json(raw).expect("bundle parses");
    assert_eq!(album.release_date.as_deref(), Some("2025"));
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].track_id, "t1");

    // Plain album JSON without wrapper still succeeds.
    let (plain, empty) = parse_album_bundle_json(r#"{"release_date":"2024"}"#).expect("fallback parses");
    assert_eq!(plain.release_date.as_deref(), Some("2024"));
    assert!(empty.is_empty());

    let pref = AiCliModelPref { model_id: "gemini-4-neon-medium".into(), display_name: "Gemini".into(), effort: Some("medium".into()) };
    let fast = fast_metadata_cli_pref(AiCliKind::Agy, Some(&pref)).expect("fast pref");
    assert_eq!(fast.model_id, "gemini-4-neon-low");
    assert_eq!(fast.effort.as_deref(), Some("low"));
    assert_eq!(AiCliKind::Agy.label(), "Google Gemini");
}

#[test]
fn artist_profile_json_parses_with_nulls_and_fences() {
    let raw = "```json\n{\"tagline\":\"Cool jazz pioneer.\",\"biography\":\"P1\\n\\nP2\",\"eras\":[{\"period\":\"1959\",\"title\":\"Modal\",\"summary\":null}],\"members\":null,\"similar_artists\":[\"John Coltrane\"],\"fun_facts\":null}\n```";
    let m = orbis_mcp::metadata_gen::parse_artist_metadata_json(raw).expect("parse");
    assert_eq!(m.tagline, "Cool jazz pioneer.");
    assert_eq!(m.eras.len(), 1);
    assert_eq!(m.eras[0].summary, "");
    assert!(m.members.is_empty() && m.fun_facts.is_empty());
    assert_eq!(m.similar_artists, vec!["John Coltrane".to_string()]);
}
