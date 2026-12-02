#![allow(clippy::unwrap_used)]
//! Device-switch loudness rules on a real core. The core opens the default output, so these are ignored.

use orbis_control::{CoreHandle, OrbisCore};
use orbis_types::{CoreSnapshot, OrbisCommand, OrbisResponse, VolumeMode};

const MISSING_UID: &str = "no-such-device-uid";

fn core(tag: &str) -> CoreHandle {
    let dir = std::env::temp_dir().join(format!("orbis-device-switch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), Vec::new()).unwrap()
}

fn snapshot(core: &CoreHandle) -> CoreSnapshot {
    match core.send_blocking(OrbisCommand::GetSnapshot) {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("{other:?}"),
    }
}

fn switch_failed(res: &OrbisResponse) -> bool {
    matches!(res, OrbisResponse::Error { code, .. } if code == "output_switch_failed")
}

#[test]
#[ignore = "opens the default CoreAudio output"]
fn a_switch_caps_the_volume_and_drops_fixed_mode_before_it_happens() {
    let core = core("switch");
    core.send_blocking(OrbisCommand::SetVolume { volume: 90 });
    core.send_blocking(OrbisCommand::SetVolumeMode { mode: VolumeMode::Fixed });
    // A UID with no profile is a new device: the cap and the DSP volume path apply before the switch,
    // and stay when the switch fails (the safe side).
    let res = core.send_blocking(OrbisCommand::SwitchOutput { uid: MISSING_UID.into() });
    assert!(switch_failed(&res), "{res:?}");
    let snap = snapshot(&core);
    assert_eq!((snap.volume, snap.volume_mode), (50, VolumeMode::Dsp64Bit));
}

#[test]
#[ignore = "opens the default CoreAudio output"]
fn select_target_reports_a_failed_switch_and_keeps_the_old_target() {
    let core = core("select");
    let before = snapshot(&core).target;
    let res = core.send_blocking(OrbisCommand::SelectTarget { uid: MISSING_UID.into(), exclusive: true, resync_delay_ms: 50 });
    assert!(switch_failed(&res), "{res:?}");
    let after = snapshot(&core).target;
    assert_eq!(after.uid, before.uid);
    assert!(!after.exclusive_hog, "a failed switch must not take the old device exclusive");
}
