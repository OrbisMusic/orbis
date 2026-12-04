#![allow(clippy::unwrap_used)]

use orbis_types::{AggregatedValue, CoreEvent, FieldEdit, OrbisCommand, OrbisResponse, TagFieldId, TagFormPatch, TagPatch, TagPlan, TagTarget};
use std::collections::BTreeMap;

#[test]
fn legacy_tag_patch_json_deserializes_cleanly() {
    let raw = r#"{"track_id":"t1","title":"New Title","artist":null,"album":null,"genre":"Jazz"}"#;
    let patch: TagPatch = serde_json::from_str(raw).unwrap();
    assert_eq!(patch.track_id, "t1");
    assert_eq!(patch.title.as_deref(), Some("New Title"));
    assert_eq!(patch.genre.as_deref(), Some("Jazz"));
}

#[test]
fn field_edit_and_tag_target_round_trip() {
    let mut form = TagFormPatch::default();
    form.set(TagFieldId::Composer, "J.S. Bach");
    form.clear(TagFieldId::Comment);
    let plan = TagPlan::Form(form);
    let target = TagTarget::Album { cluster_key: "bach::goldberg".into() };
    let cmd = OrbisCommand::StartTagJob { target, plan, label: "Set composer".into() };
    let json = serde_json::to_string(&cmd).unwrap();
    let decoded: OrbisCommand = serde_json::from_str(&json).unwrap();
    assert_eq!(cmd, decoded);
}

#[test]
fn core_event_tag_job_finished_round_trips() {
    let ev = CoreEvent::TagJobFinished {
        job_id: 7,
        tx_id: Some("tx-1".into()),
        applied: 12,
        failed: 0,
        failures_sample: Vec::new(),
        touched_cover_paths: Vec::new(),
        renames: Default::default(),
    };
    let raw = serde_json::to_string(&ev).unwrap();
    let back: CoreEvent = serde_json::from_str(&raw).unwrap();
    assert_eq!(ev, back);
}

#[test]
fn aggregated_value_and_preview_response_round_trip() {
    let mut values = BTreeMap::new();
    values.insert(TagFieldId::Artist, AggregatedValue::Mixed { distinct: 3 });
    assert!(matches!(values[&TagFieldId::Artist], AggregatedValue::Mixed { distinct: 3 }));
    let resp = OrbisResponse::TagJobStarted { job_id: 42 };
    let raw = serde_json::to_string(&resp).unwrap();
    assert_eq!(serde_json::from_str::<OrbisResponse>(&raw).unwrap(), resp);
    assert_eq!(FieldEdit::<String>::Keep, FieldEdit::default());
}
