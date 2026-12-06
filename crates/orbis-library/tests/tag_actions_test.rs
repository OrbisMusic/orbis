#![allow(clippy::unwrap_used)]

use orbis_library::tag_fields::FileTagSnapshot;
use orbis_library::{apply_actions_to_snapshot, compute_autonumber_patch, eval_format_string, extract_filename_to_tag, fix_cp1258_mojibake};
use orbis_types::{AutoNumberPlan, CaseMode, FieldEdit, TagAction, TagFieldId, Track};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn sample_track(path: &str) -> Track {
    Track {
        id: "t1".into(),
        title: "Old Title".into(),
        album: "Album".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 180.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: PathBuf::from(path),
    }
}

#[test]
fn eval_format_string_supports_optional_vars_and_functions() {
    let mut fields = BTreeMap::new();
    fields.insert(TagFieldId::TrackNumber, "3".into());
    fields.insert(TagFieldId::Artist, "miles davis".into());
    fields.insert(TagFieldId::Title, "so what".into());
    let snap = FileTagSnapshot { fields, ..Default::default() };
    let tr = sample_track("/Music/Kind Of Blue/03 So What.flac");
    assert_eq!(eval_format_string("$num(%track%,2) - $caps(%artist%) - %title%[ (%year%)]", &snap, &tr), "03 - Miles Davis - so what");
    assert_eq!(eval_format_string("%_directory% / %_filename%", &snap, &tr), "Kind Of Blue / 03 So What");
}

#[test]
fn filename_to_tag_extracts_nested_and_flat_patterns() {
    let p = extract_filename_to_tag(
        std::path::Path::new("/Music/Bill Evans/Waltz for Debby/02 - My Foolish Heart.flac"),
        "%albumartist%/%album%/%track% - %title%",
    )
    .unwrap();
    assert_eq!(p.fields.get(&TagFieldId::AlbumArtist), Some(&FieldEdit::Set("Bill Evans".into())));
    assert_eq!(p.fields.get(&TagFieldId::Album), Some(&FieldEdit::Set("Waltz for Debby".into())));
    assert_eq!(p.fields.get(&TagFieldId::TrackNumber), Some(&FieldEdit::Set("02".into())));
    assert_eq!(p.fields.get(&TagFieldId::Title), Some(&FieldEdit::Set("My Foolish Heart".into())));

    let p2 = extract_filename_to_tag(std::path::Path::new("/tmp/1-04 - Dummy Tag - Song Name.mp3"), "%disc%-%track% - %dummy% - %title%").unwrap();
    assert_eq!(p2.fields.get(&TagFieldId::DiscNumber), Some(&FieldEdit::Set("1".into())));
    assert_eq!(p2.fields.get(&TagFieldId::TrackNumber), Some(&FieldEdit::Set("04".into())));
    assert!(!p2.fields.contains_key(&TagFieldId::Artist));
    assert_eq!(p2.fields.get(&TagFieldId::Title), Some(&FieldEdit::Set("Song Name".into())));
}

#[test]
fn actions_transform_case_strip_split_and_cp1258() {
    let mut fields = BTreeMap::new();
    fields.insert(TagFieldId::Title, "  04 - the   dark  side of   the moon  ".into());
    fields.insert(TagFieldId::Genre, "Rock / Jazz / Rock".into());
    fields.insert(TagFieldId::Artist, "NgÆ°á»\u{009d}i HÃ\u{00a0} Ná»\u{0099}i".into());
    fields.insert(TagFieldId::Comment, "tmp".into());
    let snap = FileTagSnapshot { fields, ..Default::default() };
    let tr = sample_track("/tmp/track.flac");
    let patch = apply_actions_to_snapshot(
        &snap,
        &tr,
        &[
            TagAction::StripTrackPrefixes { fields: vec![TagFieldId::Title] },
            TagAction::TrimWhitespace { fields: vec![TagFieldId::Title] },
            TagAction::RemoveDuplicateSpaces { fields: vec![TagFieldId::Title] },
            TagAction::CaseConversion { fields: vec![TagFieldId::Title], mode: CaseMode::TitleCase },
            TagAction::SplitFieldBySeparator { field: TagFieldId::Genre, separator: "/".into() },
            TagAction::MergeDuplicateTags { fields: vec![TagFieldId::Genre], separator: "; ".into() },
            TagAction::FixVietnameseMojibake { fields: vec![TagFieldId::Artist] },
            TagAction::RemoveFields { fields: vec![TagFieldId::Comment] },
        ],
    );
    assert_eq!(patch.fields.get(&TagFieldId::Title), Some(&FieldEdit::Set("The Dark Side of the Moon".into())));
    assert_eq!(patch.fields.get(&TagFieldId::Genre), Some(&FieldEdit::Set("Rock; Jazz".into())));
    assert_eq!(patch.fields.get(&TagFieldId::Artist), Some(&FieldEdit::Set("Người Hà Nội".into())));
    assert_eq!(patch.fields.get(&TagFieldId::Comment), Some(&FieldEdit::Clear));
}

#[test]
fn cp1258_repairs_combining_and_preserves_clean_unicode() {
    let raw_cp1258 = "T\u{00EC}nh \u{00F0}a\u{00EC}u";
    let fixed = fix_cp1258_mojibake(raw_cp1258);
    assert!(fixed.contains('đ'), "expected đ in {fixed}");
    assert_eq!(fix_cp1258_mojibake("Trịnh Công Sơn — Hạ Trắng"), "Trịnh Công Sơn — Hạ Trắng");
}

#[test]
fn autonumber_formats_padded_track_and_total() {
    let snap = FileTagSnapshot::default();
    let patch = compute_autonumber_patch(
        &snap,
        3,
        Some(12),
        &AutoNumberPlan { start_track: 1, pad_width: 2, reset_per_disc: true, write_total: true, target_disc: Some(2) },
    );
    assert_eq!(patch.fields.get(&TagFieldId::TrackNumber), Some(&FieldEdit::Set("03".into())));
    assert_eq!(patch.fields.get(&TagFieldId::TrackTotal), Some(&FieldEdit::Set("12".into())));
    assert_eq!(patch.fields.get(&TagFieldId::DiscNumber), Some(&FieldEdit::Set("2".into())));
}

#[test]
fn replace_case_insensitive_handles_unicode_len_mismatch() {
    let mut fields = BTreeMap::new();
    fields.insert(TagFieldId::Title, "İstanbul LIVE ß mix".into());
    let snap = FileTagSnapshot { fields, ..Default::default() };
    let tr = sample_track("/tmp/track.flac");
    let patch = apply_actions_to_snapshot(
        &snap,
        &tr,
        &[TagAction::Replace { fields: vec![TagFieldId::Title], from: "live".into(), to: "Studio".into(), case_sensitive: false }],
    );
    assert_eq!(patch.fields.get(&TagFieldId::Title), Some(&FieldEdit::Set("İstanbul Studio ß mix".into())));
}
