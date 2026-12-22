use super::*;

fn track(album: &str) -> Track {
    Track {
        id: "1".into(),
        title: "Track 1".into(),
        album: album.into(),
        artist: "Artist".into(),
        genre: "Pop".into(),
        duration: 180.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: "/music/1.flac".into(),
    }
}

#[test]
fn catalogs_are_asked_only_for_an_album_not_identified_yet() {
    let identified = AlbumMetadata { online_source: Some("iTunes".into()), ..Default::default() };
    let ai_only = AlbumMetadata { review_summary: "A review".into(), ..Default::default() };
    let pin = orbis_types::PinnedRelease { source: "itunes".into(), id: "1".into() };
    let pinned = AlbumMetadata { pinned_release: Some(pin), ..Default::default() };
    assert_eq!(what_to_ask(&track("Alb"), None, false, false), Ask::Catalogs, "local lyrics do not end the lookup");
    assert_eq!(what_to_ask(&track("Alb"), Some(&ai_only), true, false), Ask::Catalogs);
    assert_eq!(what_to_ask(&track("Alb"), Some(&identified), true, false), Ask::Lyrics);
    assert_eq!(what_to_ask(&track("Alb"), Some(&identified), false, false), Ask::Nothing);
    assert_eq!(what_to_ask(&track("Local Library"), None, true, false), Ask::Lyrics);
    assert_eq!(what_to_ask(&track("Local Library"), None, false, false), Ask::Nothing);
    assert_eq!(what_to_ask(&track("Local Library"), Some(&pinned), false, false), Ask::Catalogs, "the user chose a release for it");
    assert_eq!(what_to_ask(&track("Alb"), Some(&identified), false, true), Ask::Catalogs, "the first lookup was cut short");
    assert_eq!(what_to_ask(&track("Local Library"), None, true, true), Ask::Lyrics);
}

#[test]
fn a_track_with_untimed_lyrics_is_asked_for_again_later() {
    let with = |lrc: &str| TrackMetadata { lyrics_lrc: Some(lrc.into()), ..Default::default() };
    assert_eq!(lyrics_outcome(true, &[with("[00:01.00]La"), TrackMetadata::default()]), EnrichOutcome::Done);
    assert_eq!(lyrics_outcome(true, &[with("[00:01.00]La"), with("La")]), EnrichOutcome::NoMatch);
    assert_eq!(lyrics_outcome(false, &[]), EnrichOutcome::NoMatch);
}

#[test]
fn failures_in_a_row_rest_longer_up_to_ten_minutes() {
    let secs: Vec<u64> = [1, 2, 3, 8, u32::MAX].into_iter().map(|n| rest_after(n).as_secs()).collect();
    assert_eq!(secs, [5, 10, 20, 600, 600]);
}

#[test]
fn an_answer_cut_short_is_tried_again() {
    use EnrichOutcome::{Done, Failed, Gone, NoMatch};
    let artist = || Some(Found::Artist(Box::default()));
    let tracks = || Some(Found::Tracks(vec![TrackMetadata::default()], HashMap::new()));
    let after = |answer: Answer, failed, tries| {
        let (found, outcome) = judge(answer, failed, tries);
        (found.is_some(), outcome)
    };
    assert_eq!(after((None, NoMatch), true, 0), (false, Failed), "no answer is not \"nobody knows it\"");
    assert_eq!(after((None, NoMatch), false, 0), (false, NoMatch));
    assert_eq!(after((tracks(), Done), true, 0), (true, Failed), "what was found is kept, the rest asked again");
    assert_eq!(after((tracks(), Done), false, 0), (true, Done));
    assert_eq!(after((artist(), Done), true, 0), (false, Failed), "a thin profile would never be completed");
    assert_eq!(after((artist(), Done), true, ARTIST_RETRIES), (true, Done), "but it is better than none for good");
    assert_eq!((after((None, Done), true, 0), after((None, Gone), true, 0)), ((false, Done), (false, Gone)));
}
