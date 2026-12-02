use super::{grows_queue, is_remote_command_allowed};
use orbis_types::OrbisCommand;

#[test]
fn remote_allowlist_blocks_local_preview_and_fs_commands() {
    assert!(!is_remote_command_allowed(&OrbisCommand::PreviewFile { path: "/etc/passwd".into() }));
    assert!(!is_remote_command_allowed(&OrbisCommand::StopPreview));
    assert!(!is_remote_command_allowed(&OrbisCommand::IngestTracks { tracks: vec![], append_to_queue: false }));
    assert!(is_remote_command_allowed(&OrbisCommand::Play));
    assert!(is_remote_command_allowed(&OrbisCommand::TogglePlay));
}

#[test]
fn remote_allowlist_rejects_db_writes_dsp_and_oversized_queues() {
    let denied = [
        OrbisCommand::SaveTrackCredits { credits: vec![] },
        OrbisCommand::DeleteLensBookmark { id: "b".into() },
        OrbisCommand::SetTrackTag { track_id: "t".into(), tag: "x".into(), attached: true },
        OrbisCommand::SwitchEdition { cluster_key: "c".into(), edition_label: "e".into() },
        OrbisCommand::SwitchOutput { uid: "BuiltInSpeakerDevice".into() },
        OrbisCommand::ApplyDsp { config: Default::default() },
    ];
    for cmd in &denied {
        assert!(!is_remote_command_allowed(cmd), "{cmd:?} must be local-only");
    }
    assert!(is_remote_command_allowed(&OrbisCommand::EnqueueTrack { track_id: "a".into() }));
    let ids = |n| orbis_types::QueueFill::Ids { ids: vec!["a".into(); n], pos: 0, shuffle_seed: None };
    assert!(is_remote_command_allowed(&OrbisCommand::ReplaceQueue { fill: ids(10_000), autoplay: true, start_sec: 0.0 }));
    assert!(!is_remote_command_allowed(&OrbisCommand::ReplaceQueue { fill: ids(10_001), autoplay: true, start_sec: 0.0 }));
    let query = orbis_types::QueueFill::Query { query: Default::default(), start_id: None, shuffle_seed: None };
    assert!(is_remote_command_allowed(&OrbisCommand::ReplaceQueue { fill: query, autoplay: true, start_sec: 0.0 }));
    let append = |n| OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::Append { ids: vec!["a".into(); n] } };
    assert!(is_remote_command_allowed(&append(10_000)));
    assert!(!is_remote_command_allowed(&append(10_001)));
    assert!(is_remote_command_allowed(&OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::Undo }));
    assert!(is_remote_command_allowed(&OrbisCommand::QueueJump { slot: 3, autoplay: true }));
    assert!(is_remote_command_allowed(&OrbisCommand::QueueWindow { start: 0, limit: 50 }));
    assert!(grows_queue(&append(1)) && grows_queue(&OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::InsertNext { id: "a".into() } }));
    assert!(!grows_queue(&OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::Dedupe }));
    // Allowed only because no gear profile can switch the output device.
    assert!(is_remote_command_allowed(&OrbisCommand::ApplyGearProfile { profile_id: "hd650-harman".into() }));
    assert!(orbis_control::gear_profiles::GearProfileStore::new().list().iter().all(|g| g.output_device_uid.is_none()));
}
