#![allow(clippy::unwrap_used)]
use orbis_remote::{PairError, PairingManager, is_remote_command_allowed};
use orbis_types::OrbisCommand;
use std::net::{IpAddr, Ipv4Addr};

#[test]
fn remote_command_allowlist_blocks_local_privilege_commands() {
    assert!(!is_remote_command_allowed(&OrbisCommand::IngestTracks { tracks: Vec::new(), append_to_queue: false }));
    assert!(!is_remote_command_allowed(&OrbisCommand::StageTagEdits { patches: Vec::new(), dry_run: false }));
    assert!(!is_remote_command_allowed(&OrbisCommand::ApplyGeneratedDeck { slug: "evil".into(), layout_json: "{}".into(), theme_json: None, widget_js: None }));
    assert!(!is_remote_command_allowed(&OrbisCommand::LoadIr { path: Some("/etc/passwd".into()) }));
    assert!(!is_remote_command_allowed(&OrbisCommand::SwitchOutput { uid: "BuiltInSpeakerDevice".into() }));
    assert!(is_remote_command_allowed(&OrbisCommand::Play));
    assert!(is_remote_command_allowed(&OrbisCommand::Pause));
    assert!(is_remote_command_allowed(&OrbisCommand::SetVolume { volume: 65 }));
    assert!(is_remote_command_allowed(&OrbisCommand::GetSnapshot));
}

#[test]
fn pin_is_single_use_and_lockout_does_not_extend_window() {
    let auth = PairingManager::new(None);
    let pin = auth.current_pin();
    assert!(auth.pair_with_pin(&pin, "Phone 1").is_ok());
    // Reusing the same PIN must fail immediately (single-use atomic consumption).
    assert_eq!(auth.pair_with_pin(&pin, "Phone 2"), Err(PairError::Expired));

    // 5 wrong guesses lock out only the guessing client; the PIN window stays open for everyone else.
    let pin = auth.rotate_pin();
    let attacker = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 66));
    for _ in 0..4 {
        assert!(matches!(auth.pair_with_pin_for_ip(attacker, "000000", "Attacker"), Err(PairError::InvalidPin { .. })));
    }
    assert_eq!(auth.pair_with_pin_for_ip(attacker, "000000", "Attacker"), Err(PairError::LockedOut));
    assert_eq!(auth.pair_with_pin_for_ip(attacker, &pin, "Attacker"), Err(PairError::RateLimited), "locked client can't pair even with the right PIN");
    let phone = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
    assert!(auth.pair_with_pin_for_ip(phone, &pin, "Phone").is_ok(), "another client still pairs during the attacker's lockout");
}

#[test]
fn pairing_is_closed_until_opened() {
    let auth = PairingManager::new(None);
    assert_eq!(auth.pair_with_pin("123456", "Phone"), Err(PairError::Expired));
}

#[test]
fn ipv6_clients_share_a_slash64_rate_limit() {
    let auth = PairingManager::new(None);
    let _ = auth.rotate_pin();
    for i in 0..5_u16 {
        let ip: IpAddr = format!("fd00:1:2:3::{:x}", i + 1).parse().unwrap();
        let _ = auth.pair_with_pin_for_ip(ip, "000000", "Scanner");
    }
    let other_addr_same_prefix: IpAddr = "fd00:1:2:3:aaaa::9".parse().unwrap();
    assert_eq!(auth.pair_with_pin_for_ip(other_addr_same_prefix, "000000", "Scanner"), Err(PairError::RateLimited));
}

#[test]
fn per_ip_rate_limit_and_ws_ticket_single_use_work() {
    let auth = PairingManager::new(None);
    let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 99));
    for _ in 0..5 {
        let _ = auth.rotate_pin();
        let _ = auth.pair_with_pin_for_ip(ip, "000000", "Scanner");
    }
    let _ = auth.rotate_pin();
    assert_eq!(auth.pair_with_pin_for_ip(ip, "000000", "Scanner"), Err(PairError::RateLimited));

    let valid_pin = auth.rotate_pin();
    let (dev, tok) = auth.pair_with_pin(&valid_pin, "Browser").unwrap();
    let ticket = auth.issue_ws_ticket(&tok).expect("ws ticket");
    assert_eq!(auth.consume_ws_ticket(&ticket).map(|d| d.id), Some(dev.id.clone()));
    assert!(auth.consume_ws_ticket(&ticket).is_none(), "ws ticket must be single-use");

    let ticket2 = auth.issue_ws_ticket(&tok).expect("ws ticket 2");
    assert!(auth.revoke_device(&dev.id).unwrap());
    assert!(auth.consume_ws_ticket(&ticket2).is_none(), "revoked device ticket must fail");
}

#[test]
fn lockout_survives_pin_rotation_by_ui_redraw() {
    let auth = PairingManager::new(None);
    let _ = auth.current_pin();
    for _ in 0..4 {
        assert!(matches!(auth.pair_with_pin("000000", "Attacker"), Err(PairError::InvalidPin { .. })));
    }
    assert_eq!(auth.pair_with_pin("000000", "Attacker"), Err(PairError::LockedOut));
    // Pairing modal redraw calls current_pin(), which rotates the expired PIN — it must NOT lift the lockout.
    let fresh = auth.current_pin();
    assert_eq!(auth.pair_with_pin(&fresh, "Attacker"), Err(PairError::RateLimited));
    let manual = auth.rotate_pin();
    assert_eq!(auth.pair_with_pin(&manual, "Attacker"), Err(PairError::RateLimited));
}

#[test]
fn phone_may_read_track_names_in_bounded_batches() {
    let ids = |n: usize| (0..n).map(|i| format!("local-{i}")).collect::<Vec<_>>();
    assert!(is_remote_command_allowed(&OrbisCommand::GetTracks { track_ids: ids(200) }));
    assert!(!is_remote_command_allowed(&OrbisCommand::GetTracks { track_ids: ids(201) }), "one queue window, not the whole library");
}
