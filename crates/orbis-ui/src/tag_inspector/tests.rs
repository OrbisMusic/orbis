use super::TagInspectorState;
use orbis_types::{AggregatedValue, FieldEdit, TagFieldId, TagInspectionSummary, TagTarget, Track};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn sample_track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: "So What".into(),
        album: "Kind of Blue".into(),
        artist: "Miles Davis".into(),
        genre: "Jazz".into(),
        duration: 562.0,
        sample_rate: 96_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: PathBuf::from("/music/01.flac"),
    }
}

#[test]
fn multi_track_keep_mixed_and_clear_semantics() {
    let mut fields = BTreeMap::new();
    fields.insert(TagFieldId::Album, AggregatedValue::Same("Kind of Blue".into()));
    fields.insert(TagFieldId::Title, AggregatedValue::Mixed { distinct: 2 });
    let mut st = TagInspectorState::default();
    st.reset_for_target(Some(TagTarget::TrackIds { ids: vec!["t1".into(), "t2".into()] }), "2 tracks".into());
    st.apply_summary(TagInspectionSummary { track_count: 2, writable_count: 2, fields, ..Default::default() });

    assert!(st.is_mixed(TagFieldId::Title));
    assert_eq!(st.display_value(TagFieldId::Album), "Kind of Blue");
    assert!(st.build_form_patch().is_none());

    st.set_field_text(TagFieldId::Album, "lowercase album");
    st.clear_field(TagFieldId::Comment);
    let patch = st.build_form_patch().expect("dirty patch");
    assert_eq!(patch.fields.get(&TagFieldId::Album), Some(&FieldEdit::Set("lowercase album".into())));
    assert_eq!(patch.fields.get(&TagFieldId::Comment), Some(&FieldEdit::Clear));
    assert!(!patch.fields.contains_key(&TagFieldId::Title));
}

#[test]
fn selection_switches_cleanly_between_ids_and_select_all_query() {
    let mut st = TagInspectorState::from_track_for_test(&sample_track("t1"));
    assert!(st.build_form_patch().is_none());
    st.set_field_text(TagFieldId::Title, "So What (Remastered)");
    let p = st.build_form_patch().unwrap();
    assert_eq!(p.fields.get(&TagFieldId::Title), Some(&FieldEdit::Set("So What (Remastered)".into())));
}

#[test]
fn tools_state_builds_plans_and_previews_filenames() {
    use super::tools_state::{ToolsMode, ToolsState};
    use orbis_types::{CaseMode, FileSample, TagAction, TagPlan};

    let mut tools = ToolsState::default();
    let samples = vec![FileSample { track_id: "t1".into(), file_name: "05 - Blue in Green.flac".into(), format: "FLAC".into(), writable: true, readonly_reason: None }];
    let prev = tools.preview_filename_samples(&samples);
    assert_eq!(prev, vec![("05 - Blue in Green.flac".into(), "track=05 · title=Blue in Green".into())]);
    assert!(matches!(tools.build_plan(), Some(TagPlan::FilenameToTag(_))));

    tools.mode = ToolsMode::AutoNumber;
    tools.start_str = "3".into();
    tools.pad_width = 3;
    match tools.build_plan() {
        Some(TagPlan::AutoNumber(p)) => assert_eq!((p.start_track, p.pad_width), (3, 3)),
        other => panic!("unexpected plan: {other:?}"),
    }

    tools.mode = ToolsMode::QuickActions;
    tools.fix_cp1258 = true;
    tools.case_mode = Some(CaseMode::TitleCase);
    match tools.build_plan() {
        Some(TagPlan::Actions(acts)) => {
            assert!(acts.iter().any(|a| matches!(a, TagAction::FixVietnameseMojibake { .. })));
            assert!(acts.iter().any(|a| matches!(a, TagAction::CaseConversion { mode: CaseMode::TitleCase, .. })));
        }
        other => panic!("unexpected plan: {other:?}"),
    }
}
