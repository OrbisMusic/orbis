use super::*;
use crate::i18n::t;
use orbis_types::LocaleId;
use std::path::PathBuf;

fn mk(id: &str, title: &str, artist: &str, dur: f64) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: "Session".into(),
        artist: artist.into(),
        genre: "Jazz".into(),
        duration: dur,
        sample_rate: 96_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![64; 8],
        cover_path: None,
        audio_path: PathBuf::from("demo.flac"),
    }
}

#[test]
fn resolves_sorts_filters_and_ranks_candidates() {
    let tracks = vec![
        mk("1", "So What", "Miles", 240.0),
        mk("2", "Blue", "Bill", 180.0),
        mk("3", "Autumn", "Chet", 200.0),
    ];
    let ids = vec!["1".into(), "2".into()];
    let lookup = |id: &str| tracks.iter().find(|t| t.id == id);

    let custom = resolve_playlist_rows(&ids, PlaylistSort::Custom, "", lookup);
    assert_eq!(
        custom
            .iter()
            .map(|(_, t)| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["1", "2"]
    );
    let by_title = resolve_playlist_rows(&ids, PlaylistSort::Title, "", lookup);
    assert_eq!(
        by_title
            .iter()
            .map(|(_, t)| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["2", "1"]
    );
    let filtered = resolve_playlist_rows(&ids, PlaylistSort::Custom, "miles", lookup);
    assert_eq!(filtered.len(), 1);

    let cands = filter_add_candidates(&tracks, &ids, "", 8);
    assert_eq!(cands[0].0.id, "3");
    assert!(!cands[0].1);
    assert!(cands[1].1);
}

#[test]
fn all_playlist_locale_keys_resolve_across_locales() {
    let keys = [
        "playlist.badge",
        "playlist.sort_custom",
        "playlist.sort_title",
        "playlist.sort_artist",
        "playlist.sort_duration",
        "playlist.add_tracks",
        "playlist.add_placeholder",
        "playlist.add_btn",
        "playlist.added_btn",
        "playlist.done_adding",
        "playlist.rename",
        "playlist.rename_hint",
        "playlist.duplicate",
        "playlist.remove_dupes",
        "playlist.delete",
        "playlist.remove_track",
        "playlist.empty_title",
        "playlist.empty_desc",
        "playlist.empty_filtered",
        "playlist.no_candidates",
        "playlist.toast_renamed",
        "playlist.toast_duplicated",
        "playlist.toast_deleted",
        "playlist.toast_removed_track",
        "playlist.toast_no_dupes",
        "playlist.toast_deduped",
        "playlist.toast_queued_all",
    ];
    for loc in [LocaleId::En, LocaleId::Vi, LocaleId::Ja] {
        for key in keys {
            assert_ne!(t(loc, key), key, "missing locale key {key} for {loc:?}");
        }
    }
}
