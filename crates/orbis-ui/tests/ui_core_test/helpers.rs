use orbis_types::{OrbisCommand, OrbisResponse, QueueFill, Track};
use orbis_ui::core_facade::CoreAudioFacade;

pub(super) fn write_test_wav(path: &std::path::Path, sr: u32, secs: u32) {
    let samples = (sr * secs * 2) as usize;
    let data_bytes = (samples * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2_u16.to_le_bytes()); // stereo
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 4).to_le_bytes());
    out.extend_from_slice(&4_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.resize(44 + data_bytes as usize, 0);
    std::fs::write(path, out).expect("write test wav");
}

pub(super) fn sample_tracks(dir: &std::path::Path) -> Vec<Track> {
    let wav = dir.join("so_what.wav");
    write_test_wav(&wav, 48_000, 2);
    vec![
        Track {
            id: "tr-flac".into(),
            title: "So What".into(),
            album: "Kind of Blue".into(),
            artist: "Miles Davis".into(),
            genre: "Jazz".into(),
            duration: 540.0,
            sample_rate: 96_000,
            bit_depth: 24,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![120; 32],
            cover_path: None,
            audio_path: wav,
        },
        Track {
            id: "tr-dsd".into(),
            title: "Blue in Green".into(),
            album: "Kind of Blue (DSD64)".into(),
            artist: "Miles Davis".into(),
            genre: "Jazz".into(),
            duration: 320.0,
            sample_rate: 2_822_400,
            bit_depth: 1,
            format: "DSD64".into(),
            is_lossy: false,
            is_dsd: true,
            wave: vec![90; 32],
            cover_path: None,
            audio_path: dir.join("missing-dsd.dsf"),
        },
    ]
}

pub(super) fn replace(facade: &CoreAudioFacade, ids: &[&str], pos: u64, autoplay: bool) -> orbis_types::CoreSnapshot {
    let ids = ids.iter().map(|s| s.to_string()).collect();
    match facade.handle().send_blocking(OrbisCommand::ReplaceQueue { fill: QueueFill::Ids { ids, pos, shuffle_seed: None }, autoplay, start_sec: 0.0 }) {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

pub(super) fn snap(facade: &CoreAudioFacade, cmd: OrbisCommand) -> orbis_types::CoreSnapshot {
    match facade.handle().send_blocking(cmd) {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

pub(super) fn cur(s: &orbis_types::CoreSnapshot) -> String {
    s.current_track.as_ref().map(|t| t.id.clone()).unwrap_or_default()
}
