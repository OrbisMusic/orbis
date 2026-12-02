#![allow(clippy::unwrap_used)]

use super::refresh::local_utc_offset_secs;
use super::*;

fn track(i: usize, artist: &str, genre: &str) -> Track {
    Track {
        id: format!("t{i}"),
        title: format!("Song {i}"),
        album: format!("Album {}", i / 4),
        artist: artist.into(),
        genre: genre.into(),
        duration: 200.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/x/{i}.flac").into(),
    }
}

#[test]
fn builds_daily_stable_mixes_with_spread_artists() {
    let tracks: Vec<Track> = (0..60).map(|i| track(i, ["A", "B", "C"][i % 3], if i < 30 { "Jazz" } else { "Classical" })).collect();
    let liked: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
    let now = 1_800_000_000;
    let history: Vec<PlayHistoryEntry> = (0..20)
        .flat_map(|i| {
            (0..3).map(move |k| PlayHistoryEntry {
                id: i * 3 + k,
                track_id: format!("t{i}"),
                played_at_unix: now - 3600 * (k + 1),
                played_pct: 90,
                duration: 200.0,
            })
        })
        .collect();
    let dates: AlbumDates = (0..60).map(|i| (format!("t{i}"), (i as i64, Some(1990 + (i as u16 % 2) * 10), 0))).collect();
    let measured = HashMap::new();
    let ratings = BTreeMap::new();
    let inp = MixInputs {
        tracks: &tracks,
        liked: &liked,
        ratings: &ratings,
        history: &history,
        dates: &dates,
        measured: &measured,
        now_unix: now,
        utc_offset_secs: 0,
        nonces: &BTreeMap::new(),
        locale: LocaleId::En,
    };
    let a = build_mixes(&inp);
    let keys: Vec<&str> = a.iter().map(|m| m.key.as_str()).collect();
    for k in ["daylist", "favorites", "repeat", "genre:Jazz", "genre:Classical", "fresh", "decade:1990", "decade:2000"] {
        assert!(keys.contains(&k), "missing {k} in {keys:?}");
    }
    assert!(!keys.contains(&"rediscover") && !keys.contains(&"slow"), "nothing qualifies: {keys:?}");
    assert!(a.iter().all(|m| (MIN_TRACKS..=MAX_TRACKS).contains(&m.ids.len())));
    let by_id: HashMap<&str, &Track> = tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    for m in &a {
        assert!(m.ids.windows(2).all(|w| by_id[w[0].as_str()].artist != by_id[w[1].as_str()].artist), "{} repeats an artist", m.key);
    }
    assert_eq!(a, build_mixes(&inp), "same day, same mixes");
    let tomorrow = build_mixes(&MixInputs { now_unix: now + DAY, ..inp });
    assert_ne!(a.iter().find(|m| m.key == "fresh").unwrap().ids, tomorrow.iter().find(|m| m.key == "fresh").unwrap().ids);
}

const NOW: u64 = 1_800_000_000;

fn mixes(tracks: &[Track], liked: &[String], history: &[PlayHistoryEntry], now: u64, nonces: &BTreeMap<String, u32>) -> Vec<Mix> {
    let (dates, measured, ratings) = (AlbumDates::new(), HashMap::new(), BTreeMap::new());
    build_mixes(&MixInputs {
        tracks,
        liked,
        ratings: &ratings,
        history,
        dates: &dates,
        measured: &measured,
        now_unix: now,
        utc_offset_secs: 0,
        nonces,
        locale: LocaleId::En,
    })
}

fn plays(id: &str, n: u64, age_days: u64) -> Vec<PlayHistoryEntry> {
    (0..n).map(|k| PlayHistoryEntry { id: 0, track_id: id.into(), played_at_unix: NOW - age_days * DAY - k, played_pct: 90, duration: 200.0 }).collect()
}

fn key<'a>(m: &'a [Mix], k: &str) -> Option<&'a Mix> {
    m.iter().find(|m| m.key == k)
}

#[test]
fn six_daily_mixes() {
    let tracks: Vec<Track> = (0..80).map(|i| track(i, ["A", "B"][i % 2], &format!("G{}", i / 10))).collect();
    let m = mixes(&tracks, &[], &[], NOW, &BTreeMap::new());
    let daily: Vec<&Mix> = m.iter().filter(|m| m.key.starts_with("genre:")).collect();
    assert_eq!(daily.len(), 6);
    for (i, d) in daily.iter().enumerate() {
        assert_eq!(d.last, (i + 1).to_string());
        assert_eq!(d.first, "Daily Mix");
    }
}

#[test]
fn repeat_rewind_rule() {
    let tracks: Vec<Track> = (0..40).map(|i| track(i, ["A", "B", "C"][i % 3], "Jazz")).collect();
    let mut h = Vec::new();
    for i in 0..10 {
        h.extend(plays(&format!("t{i}"), 3, 200)); // t0..t9 qualify ...
    }
    h.extend(plays("t0", 1, 5)); // ... except t0, played again last week
    for i in 10..20 {
        h.extend(plays(&format!("t{i}"), 3, 400)); // too old
    }
    let m = mixes(&tracks, &[], &h, NOW, &BTreeMap::new());
    let ids = &key(&m, "rediscover").expect("rewind").ids;
    assert!(!ids.contains(&"t0".to_string()) && ids.contains(&"t1".to_string()));
    assert!((10..20).all(|i| !ids.contains(&format!("t{i}"))));
}

#[test]
fn discover_weekly() {
    let tracks: Vec<Track> = (0..20).map(|i| track(i, if i < 10 { "A" } else { "Z" }, if i < 10 { "Jazz" } else { "Metal" })).collect();
    let liked: Vec<String> = vec!["t0".into()];
    let m = mixes(&tracks, &liked, &[], NOW, &BTreeMap::new());
    let d = key(&m, "discover").expect("discover");
    assert!(d.ids.iter().all(|id| id[1..].parse::<usize>().unwrap() < 10), "only A's tracks");
    let monday = (NOW / DAY + 3) / 7 * 7 - 3; // a day number that starts a Monday-based week
    let at = |day: u64| key(&mixes(&tracks, &liked, &[], day * DAY, &BTreeMap::new()), "discover").unwrap().ids.clone();
    assert_eq!(at(monday), at(monday + 6));
    assert_ne!(at(monday), at(monday + 7));
}

#[test]
fn nonce_changes_cut() {
    let tracks: Vec<Track> = (0..60).map(|i| track(i, ["A", "B", "C"][i % 3], "Jazz")).collect();
    let liked: Vec<String> = (0..50).map(|i| format!("t{i}")).collect();
    let base = mixes(&tracks, &liked, &[], NOW, &BTreeMap::new());
    let bumped = mixes(&tracks, &liked, &[], NOW, &BTreeMap::from([("favorites".to_string(), 1)]));
    assert_ne!(key(&base, "favorites").unwrap().ids, key(&bumped, "favorites").unwrap().ids);
    assert_eq!(key(&base, "fresh"), key(&bumped, "fresh"));
    assert_eq!(key(&base, "daylist"), key(&bumped, "daylist"));
}

#[test]
fn daylist_slot_and_fallback() {
    let tracks: Vec<Track> = (0..20).map(|i| track(i, ["A", "B"][i % 2], "Jazz")).collect();
    let m = mixes(&tracks, &[], &[], NOW, &BTreeMap::new());
    let d = key(&m, "daylist").expect("daylist without history");
    let title = format!("{} {}", d.first, d.last);
    for bad in ["{", "mix.", "day.", "slot.", "tempo."] {
        assert!(!title.contains(bad), "{bad} in {title}");
    }
    assert_eq!(day_slot(4 * 3600), 0);
    assert_eq!(day_slot(5 * 3600), 1);
    assert_eq!(day_slot(23 * 3600), 5);
}

#[test]
fn local_offset_is_a_real_time_zone() {
    // A wrong `struct tm` layout would read garbage here instead of a zone between UTC−12 and UTC+14.
    assert!((-12 * 3600..=14 * 3600).contains(&local_utc_offset_secs(NOW)));
}

#[test]
fn mix_section_mapping() {
    for (k, s) in [
        ("daylist", MixSection::Daylist),
        ("genre:Jazz", MixSection::Daily),
        ("repeat", MixSection::Top),
        ("rediscover", MixSection::Top),
        ("favorites", MixSection::Top),
        ("discover", MixSection::Discover),
        ("fresh", MixSection::Discover),
        ("decade:1990", MixSection::TimeCapsule),
        ("slow", MixSection::Moods),
        ("energy", MixSection::Moods),
        ("seed:1", MixSection::Other),
    ] {
        assert_eq!(mix_section(k), s, "{k}");
    }
}
