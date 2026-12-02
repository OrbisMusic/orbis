#![allow(clippy::unwrap_used)]

use crate::album_logic::AlbumDates;
use crate::mix_engine::{MixInputs, MixSection, build_mixes, mix_section};
use orbis_types::{LocaleId, PlayHistoryEntry, Track};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

const TRACK_COUNT: usize = 2_000;
const DAY: u64 = 86_400;
const NOW: u64 = 1_800_000_000;

const ARTISTS: [&str; 18] =
    ["A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "A9", "Đạt", "Miles Davis", "Nils Frahm", "Vela North", "Zeta", "Alpha", "Unknown Artist", ""];

const GENRES: [&str; 10] = ["Jazz", "Classical", "Electronic", "Rock", "Ambient", "Pop", "Folk", "Hip-Hop", "Indie / Alternative", ""];

fn oracle_tracks() -> Vec<Track> {
    (0..TRACK_COUNT)
        .map(|i| Track {
            id: format!("t{i}"),
            title: format!("Song {i}"),
            album: format!("Album {}", i / 4),
            artist: ARTISTS[i % ARTISTS.len()].into(),
            genre: GENRES[(i * 3) % GENRES.len()].into(),
            duration: 180.0 + (i % 120) as f64,
            sample_rate: if i % 4 == 0 { 96_000 } else { 44_100 },
            bit_depth: if i % 4 == 0 { 24 } else { 16 },
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: PathBuf::from(format!("/x/{i}.flac")),
        })
        .collect()
}

fn digest_ids(ids: &[String]) -> String {
    let mut h = blake3::Hasher::new();
    for id in ids {
        h.update(id.as_bytes());
        h.update(b"\n");
    }
    h.finalize().to_hex()[..16].to_string()
}

fn section_tag(s: MixSection) -> &'static str {
    match s {
        MixSection::Daylist => "Daylist",
        MixSection::Daily => "Daily",
        MixSection::Top => "Top",
        MixSection::Discover => "Discover",
        MixSection::TimeCapsule => "TimeCapsule",
        MixSection::Moods => "Moods",
        MixSection::Other => "Other",
    }
}

const GOLDEN: &str = "";

#[test]
fn mixes_match_old_selection() {
    let tracks = oracle_tracks();
    let liked: Vec<String> = (0..TRACK_COUNT).step_by(7).map(|i| format!("t{i}")).collect();
    let mut ratings = BTreeMap::new();
    for i in (0..TRACK_COUNT).step_by(6) {
        ratings.insert(format!("t:t{i}"), ((i % 5) + 1) as u8);
    }

    let mut history = Vec::new();
    let mut hid = 1_u64;
    for i in 0..120 {
        for k in 0..3_u64 {
            history.push(PlayHistoryEntry {
                id: hid,
                track_id: format!("t{i}"),
                played_at_unix: NOW - (i % 10) as u64 * DAY - k * 3_600,
                played_pct: if i % 15 == 0 { 20 } else { 90 },
                duration: 200.0,
            });
            hid += 1;
        }
    }
    for i in 200..260 {
        for k in 0..3_u64 {
            history.push(PlayHistoryEntry {
                id: hid,
                track_id: format!("t{i}"),
                played_at_unix: NOW - (120 + (i - 200) as u64) * DAY - k * 3_600,
                played_pct: 85,
                duration: 200.0,
            });
            hid += 1;
        }
    }
    for i in 200..205 {
        history.push(PlayHistoryEntry { id: hid, track_id: format!("t{i}"), played_at_unix: NOW - 3 * DAY, played_pct: 90, duration: 200.0 });
        hid += 1;
    }
    for i in 260..280 {
        for k in 0..3_u64 {
            history.push(PlayHistoryEntry { id: hid, track_id: format!("t{i}"), played_at_unix: NOW - 400 * DAY - k * 3_600, played_pct: 95, duration: 200.0 });
            hid += 1;
        }
    }

    let dates: AlbumDates =
        (0..TRACK_COUNT).map(|i| (format!("t{i}"), (((i * 13) % TRACK_COUNT) as i64, (i % 11 != 0).then(|| 1970 + (i % 56) as u16), 0))).collect();
    let measured: HashMap<String, (Option<f32>, Option<String>)> = (0..TRACK_COUNT)
        .map(|i| {
            let bpm = match i % 3 {
                0 => 72.0 + (i % 20) as f32,
                1 => 100.0 + (i % 20) as f32,
                _ => 126.0 + (i % 30) as f32,
            };
            (format!("t{i}"), (Some(bpm), None))
        })
        .collect();
    let nonces = BTreeMap::from([("favorites".to_string(), 2), ("daylist".to_string(), 1)]);

    let inp = MixInputs {
        tracks: &tracks,
        liked: &liked,
        ratings: &ratings,
        history: &history,
        dates: &dates,
        measured: &measured,
        now_unix: NOW,
        utc_offset_secs: 0,
        nonces: &nonces,
        locale: LocaleId::En,
    };

    let mixes = build_mixes(&inp);
    assert_eq!(mixes, build_mixes(&inp), "build_mixes must be deterministic for fixed inputs");

    if GOLDEN.is_empty() {
        let mut out = String::new();
        for m in &mixes {
            let first20 = m.ids.iter().take(20).cloned().collect::<Vec<_>>().join(",");
            out.push_str(&format!("{}|{}|{}|{}|{}|{}|{first20}\n", m.key, section_tag(mix_section(&m.key)), m.first, m.last, m.ids.len(), digest_ids(&m.ids),));
        }
        panic!("GOLDEN:\n{out}");
    }

    let lines: Vec<&str> = GOLDEN.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(mixes.len(), lines.len(), "mix count");
    for (m, line) in mixes.iter().zip(lines) {
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(parts.len(), 7, "bad golden row: {line}");
        let (exp_key, exp_sec, exp_first, exp_last, exp_total, exp_digest, exp_first20) =
            (parts[0], parts[1], parts[2], parts[3], parts[4].parse::<usize>().unwrap(), parts[5], parts[6]);
        assert_eq!(m.key, exp_key, "mix key");
        assert_eq!(section_tag(mix_section(&m.key)), exp_sec, "{exp_key}: section");
        assert_eq!(m.first, exp_first, "{exp_key}: first");
        assert_eq!(m.last, exp_last, "{exp_key}: last");
        assert_eq!(m.ids.len(), exp_total, "{exp_key}: total");
        assert_eq!(digest_ids(&m.ids), exp_digest, "{exp_key}: digest");
        assert_eq!(m.ids.iter().take(20).cloned().collect::<Vec<_>>().join(","), exp_first20, "{exp_key}: first 20");
    }
}
