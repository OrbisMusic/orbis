use orbis_types::{AlbumMetadata, MetadataCredit, TrackMetadata, parse_lrc};

#[test]
fn parses_standard_synced_lrc_and_sweeps_karaoke_words() {
    let raw = "[offset:0]\n[00:01.00]Hello bright world\n[00:05.00]Second lyric line\n";
    let parsed = parse_lrc(raw);
    assert!(parsed.synced);
    assert_eq!(parsed.lines.len(), 2);
    assert_eq!(parsed.active_index(0.5), None);
    assert_eq!(parsed.active_index(1.2), Some(0));
    assert_eq!(parsed.active_index(5.1), Some(1));

    let words = parsed.karaoke_words(0, 3.0, 20.0);
    assert_eq!(words.len(), 3);
    // Halfway through 4-second line: first word finished, last word not yet started.
    assert!(words[0].1 >= 0.99);
    assert!(words[2].1 < 0.5);
    let prog = parsed.line_progress(0, 3.0, 20.0);
    assert!((prog - 0.5).abs() < 0.05);
}

#[test]
fn parses_enhanced_word_timed_lrc_and_plain_fallback() {
    let enhanced = "[offset:1000]\n[00:10.00] <00:10.00>Shine <00:10.50>on <00:11.00>tonight\n[00:14.00] Next line\n";
    let parsed = parse_lrc(enhanced);
    assert!(parsed.synced);
    assert!((parsed.offset_sec - 1.0).abs() < 1e-6);
    assert_eq!(parsed.lines[0].words.len(), 3);
    // Final word "tonight" must stretch to next line start (14.0s), not stop at 11.45s.
    assert!((parsed.lines[0].words[2].end_sec - 14.0).abs() < 1e-6);
    let words = parsed.karaoke_words(0, 9.75, 30.0); // elapsed 9.75 + offset 1.0 = 10.75
    assert!(words[0].1 >= 0.99);
    assert!(words[1].1 > 0.4 && words[1].1 < 0.7);
    assert_eq!(words[2].1, 0.0);
    // At t = 12.5s (elapsed 11.5 + offset 1.0), final word is halfway through its 3s sustain.
    let mid_final = parsed.karaoke_words(0, 11.5, 30.0);
    assert!(mid_final[2].1 > 0.4 && mid_final[2].1 < 0.6);

    let plain = parse_lrc("Line one without timestamps\nLine two\n");
    assert!(!plain.synced);
    assert_eq!(plain.lines.len(), 2);
    assert_eq!(plain.active_index(5.0), None);
}

#[test]
fn album_and_track_metadata_hold_rich_audiophile_fields() {
    let album = AlbumMetadata {
        cluster_key: "milesdavis::kindofblue".into(),
        album_title: "Kind of Blue".into(),
        artist: "Miles Davis".into(),
        release_date: Some("1959-08-17".into()),
        record_label: Some("Columbia".into()),
        catalog_number: Some("CL 1355".into()),
        country: Some("United States".into()),
        recording_studio: Some("Columbia 30th Street Studio".into()),
        genres: vec!["Jazz".into(), "Modal Jazz".into()],
        moods: vec!["Nocturnal".into(), "Cool".into()],
        personnel: vec![MetadataCredit { name: "Bill Evans".into(), role: "Performer".into(), instrument: Some("Piano".into()) }],
        review_summary: "Landmark modal jazz masterwork.".into(),
        generated_by: "Claude Code".into(),
        ..Default::default()
    };
    assert_eq!(album.personnel[0].instrument.as_deref(), Some("Piano"));
    assert_eq!(album.record_label.as_deref(), Some("Columbia"));

    let mut track = TrackMetadata {
        track_id: "t1".into(),
        title: "So What".into(),
        artist: "Miles Davis".into(),
        album: "Kind of Blue".into(),
        bpm: Some(136.0),
        musical_key: Some("D Dorian".into()),
        energy: Some(48),
        lyrics_lrc: None,
        lyrics_source: None,
        ..Default::default()
    };
    assert!(!track.has_lyrics());
    track.lyrics_lrc = Some("[00:01.00] First vocal line".into());
    track.lyrics_source = Some("Local .lrc".into());
    assert!(track.has_lyrics());
    assert!(!track.wants_lyrics());
    track.lyrics_source = Some("AI Synced LRC".into());
    assert!(track.wants_lyrics(), "an AI's times are a guess");
}

#[test]
fn keeps_empty_timed_lines_as_instrumental_breaks() {
    let parsed = parse_lrc("[00:01.00]Verse one\n[00:05.00]\n[00:20.00]Verse two\n");
    assert_eq!(parsed.lines.len(), 3);
    assert!(parsed.lines[1].text.is_empty());
    // The break ends the line before it, so verse one stops lighting up at 0:05.
    assert_eq!(parsed.lines[0].end_sec, Some(5.0));
    assert_eq!(parsed.active_index(10.0), Some(1));
}
