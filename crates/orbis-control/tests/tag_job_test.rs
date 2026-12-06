#![allow(clippy::unwrap_used)]

use orbis_control::OrbisCore;
use orbis_db::OrbisDb;
use orbis_library::read_file_tag_snapshot;
use orbis_types::{
    AggregatedValue, CoreEvent, InspectTagsRequest, OrbisCommand, OrbisPaths, OrbisResponse, QueryHandle, QueryRequest, StoreWrite, TagFieldId, TagFormPatch,
    TagPlan, TagTarget, Track, track_id_for_path,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn minimal_flac(title: &str, artist: &str, album: &str, path: &Path) {
    let mut out = Vec::new();
    out.extend_from_slice(b"fLaC");
    out.push(0x00);
    out.extend_from_slice(&[0, 0, 34]);
    let mut info = [0_u8; 34];
    info[0..2].copy_from_slice(&4096_u16.to_be_bytes());
    info[2..4].copy_from_slice(&4096_u16.to_be_bytes());
    info[10] = 0x0A;
    info[11] = 0xC4;
    info[12] = 0x42;
    info[13] = 0xF0;
    out.extend_from_slice(&info);
    out.push(0x81);
    out.extend_from_slice(&[0, 0, 4]);
    out.extend_from_slice(&[0; 4]);
    fs::write(path, &out).unwrap();

    let tr = flac_track(path.to_path_buf(), title, artist, album);
    let mut init = TagFormPatch::default();
    init.set(TagFieldId::Title, title);
    init.set(TagFieldId::Artist, artist);
    init.set(TagFieldId::Album, album);
    orbis_library::apply_tag_form_one(&tr, &init, false).unwrap();
}

fn ask_sync<T: Send + 'static>(queries: &QueryHandle, build: impl FnOnce(orbis_types::Reply<T>) -> QueryRequest) -> Option<T> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
    rt.block_on(queries.ask(build))
}

fn wait_for_tag_finish(rx: &async_channel::Receiver<CoreEvent>, expected_job: u64) -> CoreEvent {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(ev) = rx.recv_blocking()
            && matches!(&ev, CoreEvent::TagJobFinished { job_id, .. } if *job_id == expected_job)
        {
            return ev;
        }
    }
    panic!("timed out waiting for TagJobFinished({expected_job})");
}

fn flac_track(path: PathBuf, title: &str, artist: &str, album: &str) -> Track {
    Track {
        id: track_id_for_path(&path),
        title: title.into(),
        album: album.into(),
        artist: artist.into(),
        genre: "Jazz".into(),
        duration: 180.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: path,
    }
}

#[test]
fn inspect_preview_batch_write_undo_and_external_edit_guard() {
    let dir = std::env::temp_dir().join(format!("orbis-tag-job-it-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let p1 = dir.join("01.flac");
    let p2 = dir.join("02.flac");
    minimal_flac("First Song", "Shared Artist", "Old Album", &p1);
    minimal_flac("Second Song", "Shared Artist", "Old Album", &p2);

    let t1 = flac_track(p1.clone(), "First Song", "Shared Artist", "Old Album");
    let t2 = flac_track(p2.clone(), "Second Song", "Shared Artist", "Old Album");
    let paths = OrbisPaths::from_root(&dir);
    let db = OrbisDb::open(&paths.db_file).unwrap();
    db.store(StoreWrite::UserTracks(vec![t1.clone(), t2.clone()])).unwrap();

    let core = OrbisCore::start(&dir, db, vec![t1.clone(), t2.clone()]).unwrap();
    let queries = core.queries().unwrap();
    let events = core.subscribe_events();
    let target = TagTarget::TrackIds { ids: vec![t1.id.clone(), t2.id.clone()] };

    // 1. InspectTags aggregates SQL + file reads cleanly.
    let summary = ask_sync(&queries, |r| QueryRequest::InspectTags(InspectTagsRequest { target: target.clone(), cancel: Arc::new(AtomicBool::new(false)) }, r))
        .expect("inspect summary");
    assert_eq!(summary.track_count, 2);
    assert_eq!(summary.writable_count, 2);
    assert_eq!(summary.fields.get(&TagFieldId::Artist), Some(&AggregatedValue::Same("Shared Artist".into())));
    assert!(matches!(summary.fields.get(&TagFieldId::Title), Some(AggregatedValue::Mixed { .. })));

    // 2. PreviewTagPlan computes dry-run diff without modifying files and rejects invalid integers.
    let mut bad_form = TagFormPatch::default();
    bad_form.set(TagFieldId::TrackNumber, "abc");
    assert!(matches!(core.send_blocking(OrbisCommand::PreviewTagPlan { target: target.clone(), plan: TagPlan::Form(bad_form) }), OrbisResponse::Error { .. }));

    let mut form = TagFormPatch::default();
    form.set(TagFieldId::Album, "lowercase album");
    form.set(TagFieldId::Composer, "Bach");
    let preview = core.send_blocking(OrbisCommand::PreviewTagPlan { target: target.clone(), plan: TagPlan::Form(form.clone()) });
    let OrbisResponse::TagPlanPreview(p) = preview else { panic!("expected preview, got {preview:?}") };
    assert_eq!(p.affected_tracks, 2);
    assert_eq!(p.diffs.len(), 4);
    assert_eq!(read_file_tag_snapshot(&p1).unwrap().fields.get(&TagFieldId::Composer), None);

    // 3. StartTagJob writes disk + DB + undo history + rename keys.
    let started = core.send_blocking(OrbisCommand::StartTagJob { target: target.clone(), plan: TagPlan::Form(form), label: "Rename Album".into() });
    let OrbisResponse::TagJobStarted { job_id } = started else { panic!("expected TagJobStarted, got {started:?}") };
    let CoreEvent::TagJobFinished { applied, failed, tx_id, renames, .. } = wait_for_tag_finish(&events, job_id) else { unreachable!() };
    assert_eq!((applied, failed), (2, 0));
    let tx_id = tx_id.expect("tx_id recorded");
    assert_eq!(renames.albums.len(), 1);
    assert_eq!(renames.albums.iter().next().unwrap().title, "lowercase album");
    assert_eq!(read_file_tag_snapshot(&p1).unwrap().fields.get(&TagFieldId::Composer).map(String::as_str), Some("Bach"));

    // Exact lowercase title edit on one track is preserved in DB display rows.
    let single_target = TagTarget::TrackIds { ids: vec![t1.id.clone()] };
    let mut lower_title = TagFormPatch::default();
    lower_title.set(TagFieldId::Title, "lowercase track one");
    let OrbisResponse::TagJobStarted { job_id: j2 } =
        core.send_blocking(OrbisCommand::StartTagJob { target: single_target, plan: TagPlan::Form(lower_title), label: "Lowercase Title".into() })
    else {
        panic!("expected start");
    };
    let _ = wait_for_tag_finish(&events, j2);
    let rows = ask_sync(&queries, |r| QueryRequest::Rows(vec![t1.id.clone()], r)).unwrap();
    assert_eq!(rows[0].title, "lowercase track one");

    // 4. Undo latest transaction succeeds.
    let undo_meta = ask_sync(&queries, QueryRequest::RecentTagUndo).flatten().expect("undo entry");
    let OrbisResponse::TagJobStarted { job_id: j3 } = core.send_blocking(OrbisCommand::UndoTagTransaction { tx_id: undo_meta.tx_id }) else {
        panic!("expected undo start");
    };
    let CoreEvent::TagJobFinished { applied: u_applied, failed: u_failed, .. } = wait_for_tag_finish(&events, j3) else { unreachable!() };
    assert_eq!((u_applied, u_failed), (1, 0));
    assert_eq!(read_file_tag_snapshot(&p1).unwrap().fields.get(&TagFieldId::Title).map(String::as_str), Some("First Song"));

    // 5. External modification guard skips modified file during earlier tx undo.
    minimal_flac("Externally Altered", "Shared Artist", "Other", &p2);
    let OrbisResponse::TagJobStarted { job_id: j4 } = core.send_blocking(OrbisCommand::UndoTagTransaction { tx_id }) else {
        panic!("expected undo start");
    };
    let CoreEvent::TagJobFinished { applied: u2_applied, failed: u2_failed, .. } = wait_for_tag_finish(&events, j4) else { unreachable!() };
    assert_eq!((u2_applied, u2_failed), (1, 1));
    assert_eq!(read_file_tag_snapshot(&p2).unwrap().fields.get(&TagFieldId::Title).map(String::as_str), Some("Externally Altered"));

    // 6. CancelTagJob completes cleanly even if requested immediately after start.
    let mut cancel_form = TagFormPatch::default();
    cancel_form.set(TagFieldId::Genre, "Ambient");
    let OrbisResponse::TagJobStarted { job_id: j5 } =
        core.send_blocking(OrbisCommand::StartTagJob { target, plan: TagPlan::Form(cancel_form), label: "Cancel Test".into() })
    else {
        panic!("expected start");
    };
    let _ = core.send_blocking(OrbisCommand::CancelTagJob { job_id: j5 });
    let _ = wait_for_tag_finish(&events, j5);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn form_and_cover_plan_applies_atomically_across_db_and_undo() {
    use orbis_library::read_embedded_cover;
    use orbis_types::CoverEdit;

    let dir = std::env::temp_dir().join(format!("orbis-tag-job-fc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let p1 = dir.join("01.flac");
    minimal_flac("Track One", "Old Artist", "Old Album", &p1);
    let t1 = flac_track(p1.clone(), "Track One", "Old Artist", "Old Album");
    let paths = OrbisPaths::from_root(&dir);
    let db = OrbisDb::open(&paths.db_file).unwrap();
    db.store(StoreWrite::UserTracks(vec![t1.clone()])).unwrap();
    let core = OrbisCore::start(&dir, db, vec![t1.clone()]).unwrap();
    let queries = core.queries().unwrap();
    let events = core.subscribe_events();

    let png = vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE, 0,
        0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut form = TagFormPatch::default();
    form.set(TagFieldId::Album, "Renamed Album");
    let plan = TagPlan::FormAndCover { form, cover: CoverEdit::Replace { bytes: png.clone(), mime: "image/png".into() } };
    let target = TagTarget::Album { cluster_key: t1.cluster_key() };
    let OrbisResponse::TagPlanPreview(prev) = core.send_blocking(OrbisCommand::PreviewTagPlan { target: target.clone(), plan: plan.clone() }) else {
        panic!("expected preview");
    };
    assert_eq!(prev.diffs.len(), 2);

    let OrbisResponse::TagJobStarted { job_id } = core.send_blocking(OrbisCommand::StartTagJob { target, plan, label: "Form + Cover".into() }) else {
        panic!("expected start");
    };
    let CoreEvent::TagJobFinished { applied, failed, touched_cover_paths, .. } = wait_for_tag_finish(&events, job_id) else { unreachable!() };
    assert_eq!((applied, failed), (1, 0));
    assert!(!touched_cover_paths.is_empty());
    assert_eq!(read_file_tag_snapshot(&p1).unwrap().fields.get(&TagFieldId::Album).map(String::as_str), Some("Renamed Album"));
    assert_eq!(read_embedded_cover(&p1).unwrap().map(|(b, _)| b), Some(png));
    let rows = ask_sync(&queries, |r| QueryRequest::Rows(vec![t1.id], r)).unwrap();
    assert_eq!(rows[0].album, "Renamed Album");
    let _ = fs::remove_dir_all(&dir);
}
