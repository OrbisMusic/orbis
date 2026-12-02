//! "Made for you" mixes built from the local library, modelled on Spotify Daily Mix / Apple Music
//! personal mixes / Plexamp Time Travel: favourites, heavy rotation, new additions, forgotten
//! favourites, per-genre blends, a decade and two tempo moods. Rebuilt once a day (seeded by date),
//! so the selection changes daily but stays put within a day.
// Reads the local UTC offset through libc `localtime_r`: the `time` crate refuses it in multi-threaded processes.
#![allow(unsafe_code)]

use crate::album_logic::AlbumDates;
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::{t, tf};
use crate::library_logic::fisher_yates_shuffle;
use orbis_db::fnv1a;
use orbis_types::{LocaleId, Mix, PlayHistoryEntry, Track};
use std::collections::{BTreeMap, HashMap, HashSet};

const MIN_TRACKS: usize = 8;
const MAX_TRACKS: usize = 40;
const DAY: u64 = 86_400;
const SLOW_BPM: f32 = 95.0;
const FAST_BPM: f32 = 124.0;

pub struct MixInputs<'a> {
    pub tracks: &'a [Track],
    pub liked: &'a [String],
    pub ratings: &'a BTreeMap<String, u8>,
    pub history: &'a [PlayHistoryEntry],
    pub dates: &'a AlbumDates,
    pub measured: &'a HashMap<String, (Option<f32>, Option<String>)>,
    pub now_unix: u64,
    pub utc_offset_secs: i64,
    pub nonces: &'a BTreeMap<String, u32>,
    pub locale: LocaleId,
}

#[derive(Default, Clone, Copy)]
struct Stat {
    plays: u32,
    recent: u32,
    /// Plays 60-365 days ago.
    old: u32,
    last: u64,
}

pub fn build_mixes(inp: &MixInputs<'_>) -> Vec<Mix> {
    let loc = inp.locale;
    // Local calendar day, so daily/weekly mixes turn over at local midnight / Monday.
    let day = inp.now_unix.saturating_add_signed(inp.utc_offset_secs) / DAY;
    let liked: HashSet<&str> = inp.liked.iter().map(String::as_str).collect();
    let mut stats: HashMap<&str, Stat> = HashMap::new();
    for h in inp.history.iter().filter(|h| h.played_pct >= 30) {
        let s = stats.entry(h.track_id.as_str()).or_default();
        s.plays += 1;
        s.last = s.last.max(h.played_at_unix);
        if inp.now_unix.saturating_sub(h.played_at_unix) <= 30 * DAY {
            s.recent += 1;
        }
        if (60 * DAY..=365 * DAY).contains(&inp.now_unix.saturating_sub(h.played_at_unix)) {
            s.old += 1;
        }
    }
    let stat = |t: &Track| stats.get(t.id.as_str()).copied().unwrap_or_default();
    let stars = |t: &Track| inp.ratings.get(&format!("t:{}", t.id)).copied().unwrap_or(0);
    // Familiar first, with a per-day random nudge so the same library yields a different cut each day.
    let affinity = |t: &Track| {
        let s = stat(t);
        f64::from(liked.contains(t.id.as_str()) as u8) * 3.0 + f64::from(stars(t)) * 0.6 + f64::from(s.plays + 1).ln()
    };
    let all: Vec<&Track> = inp.tracks.iter().collect();
    let mut out = Vec::new();
    let mut push = |key: String, art: u8, first: String, last: &str, desc: String, ids: Vec<&Track>| {
        if ids.len() < MIN_TRACKS {
            return;
        }
        out.push(Mix {
            genre: artist_line(&ids, loc),
            ids: ids.iter().map(|t| t.id.clone()).collect(),
            key,
            art,
            first,
            last: last.to_string(),
            description: desc,
            cover_path: None,
        });
    };

    let nonce = |k: &str| inp.nonces.get(k).copied().unwrap_or(0);
    let bpm = |t: &Track| inp.measured.get(&t.id).and_then(|m| m.0).filter(|b| *b > 0.0);

    // daylist: what you play at this time of day, re-cut every few hours.
    let local = inp.now_unix.saturating_add_signed(inp.utc_offset_secs);
    let slot = day_slot(local);
    // shortcut: today's UTC offset is applied to all history, so a DST change can misplace a play by an hour; store the offset per play if it matters.
    let in_slot: HashSet<&str> = inp
        .history
        .iter()
        .filter(|h| h.played_pct >= 30 && day_slot(h.played_at_unix.saturating_add_signed(inp.utc_offset_secs)) == slot)
        .map(|h| h.track_id.as_str())
        .collect();
    let mut pool: Vec<&Track> = all.iter().copied().filter(|t| in_slot.contains(t.id.as_str())).collect();
    if pool.len() < MIN_TRACKS {
        pool = all.clone();
    }
    let cut = daily_cut(pool, &format!("daylist:{slot}"), day, nonce("daylist"), &affinity);
    let mut genre_count: BTreeMap<String, usize> = BTreeMap::new();
    for tr in &cut {
        *genre_count.entry(resolve_track_genre(tr)).or_default() += 1;
    }
    let top_genre = genre_count.into_iter().max_by_key(|(_, n)| *n).map(|(g, _)| g).unwrap_or_default();
    let bpms: Vec<f32> = cut.iter().filter_map(|t| bpm(t)).collect();
    let tempo = match bpms.iter().sum::<f32>() / bpms.len().max(1) as f32 {
        _ if bpms.is_empty() => "",
        b if b < SLOW_BPM => t(loc, "tempo.slow"),
        b if b >= FAST_BPM => t(loc, "tempo.upbeat"),
        _ => t(loc, "tempo.mid"),
    };
    let weekday = t(loc, DAY_KEYS[((local / DAY + 4) % 7) as usize]);
    let first = tf(loc, "mix.daylist.first", &[("day", weekday), ("slot", t(loc, SLOT_KEYS[usize::from(slot)]))]);
    push("daylist".into(), 3, first, format!("{top_genre} {tempo}").trim(), t(loc, "mix.daylist.desc").into(), cut);

    // One blend per top genre (weighted by listening, then size): Spotify's Daily Mix 1–6.
    let mut by_genre: HashMap<String, Vec<&Track>> = HashMap::new();
    for tr in &all {
        by_genre.entry(resolve_track_genre(tr)).or_default().push(tr);
    }
    let mut genres: Vec<(String, Vec<&Track>)> = by_genre.into_iter().filter(|(_, v)| v.len() >= MIN_TRACKS).collect();
    let weight = |v: &[&Track]| v.iter().map(|t| 1.0 + affinity(t)).sum::<f64>();
    genres.sort_by(|a, b| weight(&b.1).total_cmp(&weight(&a.1)).then_with(|| a.0.cmp(&b.0)));
    for (i, (g, v)) in genres.into_iter().take(6).enumerate() {
        let key = format!("genre:{g}");
        let desc = tf(loc, "mix.daily.desc", &[("genre", &g)]);
        let cut = daily_cut(v, &key, day, nonce(&key), &affinity);
        push(key, (4 + i as u8) % 10, t(loc, "mix.daily.first").into(), &(i + 1).to_string(), desc, cut);
    }

    // On Repeat: this month's most played, as a chart (no shuffle).
    let mut repeat: Vec<&Track> = all.iter().copied().filter(|t| stat(t).recent >= 2).collect();
    repeat.sort_by_key(|t| (std::cmp::Reverse(stat(t).recent), std::cmp::Reverse(stat(t).last)));
    repeat.truncate(MAX_TRACKS);
    push("repeat".into(), 1, t(loc, "mix.repeat.first").into(), t(loc, "mix.repeat.last"), t(loc, "mix.repeat.desc").into(), spread_artists(repeat));

    // Repeat Rewind: played on repeat 2–12 months ago, nothing since last month.
    let rewind: Vec<&Track> = all.iter().copied().filter(|t| stat(t).old >= 3 && stat(t).recent == 0).collect();
    push(
        "rediscover".into(),
        3,
        t(loc, "mix.rewind.first").into(),
        t(loc, "mix.rewind.last"),
        t(loc, "mix.rewind.desc").into(),
        daily_cut(rewind, "rediscover", day, nonce("rediscover"), &affinity),
    );

    // Favourites: liked, highly rated or played often.
    let favs: Vec<&Track> = all.iter().copied().filter(|t| liked.contains(t.id.as_str()) || stars(t) >= 4 || stat(t).plays >= 3).collect();
    push(
        "favorites".into(),
        0,
        t(loc, "mix.favorites.first").into(),
        t(loc, "mix.favorites.last"),
        t(loc, "mix.favorites.desc").into(),
        daily_cut(favs, "favorites", day, nonce("favorites"), &affinity),
    );

    // Discover Weekly: barely-played tracks from the artists and genres you love most; changes every Monday.
    let mut by_artist: HashMap<String, f64> = HashMap::new();
    let mut genre_aff: HashMap<String, f64> = HashMap::new();
    for tr in &all {
        *by_artist.entry(tr.artist.clone()).or_default() += affinity(tr);
        *genre_aff.entry(resolve_track_genre(tr)).or_default() += affinity(tr);
    }
    let top = |m: HashMap<String, f64>, n: usize| -> HashSet<String> {
        let mut m: Vec<_> = m.into_iter().filter(|e| e.1 > 0.0).collect();
        m.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        m.into_iter().take(n).map(|e| e.0).collect()
    };
    let (fav_artists, fav_genres) = (top(by_artist, 10), top(genre_aff, 3));
    let unheard: Vec<&Track> =
        all.iter().copied().filter(|t| stat(t).plays <= 1 && (fav_artists.contains(&t.artist) || fav_genres.contains(&resolve_track_genre(t)))).collect();
    push(
        "discover".into(),
        6,
        t(loc, "mix.discover.first").into(),
        t(loc, "mix.discover.last"),
        t(loc, "mix.discover.desc").into(),
        daily_cut(unheard, "discover", (day + 3) / 7, nonce("discover"), &|_| 0.0),
    );

    // Release Radar: the most recently added tracks.
    let mut fresh = all.clone();
    fresh.sort_by_key(|t| std::cmp::Reverse(inp.dates.get(&t.id).map_or(i64::MIN, |d| d.0)));
    fresh.truncate(MAX_TRACKS);
    push(
        "fresh".into(),
        2,
        t(loc, "mix.fresh.first").into(),
        t(loc, "mix.fresh.last"),
        t(loc, "mix.fresh.desc").into(),
        daily_cut(fresh, "fresh", day, nonce("fresh"), &|_| 0.0),
    );

    // Time Capsule: one mix per decade the library covers.
    let mut decades: BTreeMap<u16, Vec<&Track>> = BTreeMap::new();
    for tr in &all {
        if let Some(y) = inp.dates.get(&tr.id).and_then(|d| d.1).filter(|y| (1900..=2100).contains(y)) {
            decades.entry(y / 10 * 10).or_default().push(tr);
        }
    }
    for (dec, v) in decades.into_iter().filter(|(_, v)| v.len() >= MIN_TRACKS) {
        let label = if dec < 2000 { format!("{}s", dec % 100) } else { format!("{dec}s") };
        let desc = tf(loc, "mix.decade.desc", &[("decade", &label)]);
        let key = format!("decade:{dec}");
        let cut = daily_cut(v, &key, day, nonce(&key), &affinity);
        push(key, 7, label, t(loc, "mix.decade.last"), desc, cut);
    }

    // Tempo moods from the analyser's measured BPM.
    let slow: Vec<&Track> = all.iter().copied().filter(|t| bpm(t).is_some_and(|b| b < SLOW_BPM)).collect();
    let n = (SLOW_BPM as u32).to_string();
    push(
        "slow".into(),
        8,
        t(loc, "mix.slow.first").into(),
        t(loc, "mix.slow.last"),
        tf(loc, "mix.slow.desc", &[("bpm", &n)]),
        daily_cut(slow, "slow", day, nonce("slow"), &affinity),
    );
    let fast: Vec<&Track> = all.iter().copied().filter(|t| bpm(t).is_some_and(|b| b >= FAST_BPM)).collect();
    let n = (FAST_BPM as u32).to_string();
    push(
        "energy".into(),
        9,
        t(loc, "mix.energy.first").into(),
        t(loc, "mix.energy.last"),
        tf(loc, "mix.energy.desc", &[("bpm", &n)]),
        daily_cut(fast, "energy", day, nonce("energy"), &affinity),
    );

    out
}

/// Which of the six parts of the day (from 0, 5, 9, 12, 17 and 21 h) a local time falls in.
pub fn day_slot(local_secs: u64) -> u8 {
    let hour = local_secs % DAY / 3600;
    [0, 5, 9, 12, 17, 21].iter().rposition(|&h| hour >= h).unwrap_or(0) as u8
}

const DAY_KEYS: [&str; 7] = ["day.0", "day.1", "day.2", "day.3", "day.4", "day.5", "day.6"];
const SLOT_KEYS: [&str; 6] = ["slot.0", "slot.1", "slot.2", "slot.3", "slot.4", "slot.5"];

/// Which section of the "Made for you" hub a mix key belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixSection {
    Daylist,
    Daily,
    Top,
    Discover,
    TimeCapsule,
    Moods,
    Other,
}

pub fn mix_section(key: &str) -> MixSection {
    match key {
        "daylist" => MixSection::Daylist,
        "repeat" | "rediscover" | "favorites" => MixSection::Top,
        "discover" | "fresh" => MixSection::Discover,
        "slow" | "energy" => MixSection::Moods,
        k if k.starts_with("genre:") => MixSection::Daily,
        k if k.starts_with("decade:") => MixSection::TimeCapsule,
        _ => MixSection::Other,
    }
}

/// Offset of the local time zone from UTC, in seconds (0 if it cannot be read).
fn local_utc_offset_secs(now_unix: u64) -> i64 {
    #[repr(C)]
    struct Tm {
        ints: [i32; 9],
        gmtoff: i64,
        zone: *const u8,
    }
    unsafe extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let t = now_unix as i64;
    let mut tm = Tm { ints: [0; 9], gmtoff: 0, zone: std::ptr::null() };
    // SAFETY: `Tm` matches the BSD/glibc `struct tm` layout; `localtime_r` is thread-safe and only writes into `tm`.
    if unsafe { localtime_r(&t, &mut tm) }.is_null() { 0 } else { tm.gmtoff }
}

/// Keeps the best `MAX_TRACKS` by `score` plus a daily random nudge (re-rolled by `nonce`), shuffles them and spreads artists.
fn daily_cut<'a>(mut pool: Vec<&'a Track>, key: &str, day: u64, nonce: u32, score: &dyn Fn(&Track) -> f64) -> Vec<&'a Track> {
    let seed = fnv1a(key.as_bytes()) ^ day.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(nonce).wrapping_mul(0xA24B_AED4_963E_E407);
    let jitter = |t: &Track| (splitmix(fnv1a(t.id.as_bytes()) ^ seed) >> 11) as f64 / (1u64 << 53) as f64 * 1.5;
    let mut scored: Vec<(f64, &Track)> = pool.drain(..).map(|t| (score(t) + jitter(t), t)).collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut picked: Vec<&Track> = scored.into_iter().take(MAX_TRACKS).map(|(_, t)| t).collect();
    fisher_yates_shuffle(&mut picked, seed);
    spread_artists(picked)
}

/// Reorders so the same artist never plays twice in a row when that is possible: each step takes the
/// next track of the artist with the most tracks left (other than the last one played).
fn spread_artists(mut rest: Vec<&Track>) -> Vec<&Track> {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for t in &rest {
        *left.entry(t.artist.as_str()).or_default() += 1;
    }
    let mut out: Vec<&Track> = Vec::with_capacity(rest.len());
    while !rest.is_empty() {
        let prev = out.last().map(|t| t.artist.as_str());
        let i = rest
            .iter()
            .enumerate()
            .filter(|(_, t)| Some(t.artist.as_str()) != prev)
            .max_by_key(|&(i, t)| (left[t.artist.as_str()], std::cmp::Reverse(i)))
            .map_or(0, |(i, _)| i);
        let t = rest.remove(i);
        if let Some(n) = left.get_mut(t.artist.as_str()) {
            *n -= 1;
        }
        out.push(t);
    }
    out
}

/// "A, B, C and more" from the mix's most frequent artists.
fn artist_line(tracks: &[&Track], loc: LocaleId) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for tr in tracks {
        let a = tr.artist.trim();
        if a.is_empty() || a.eq_ignore_ascii_case("unknown artist") {
            continue;
        }
        match counts.iter_mut().find(|(n, _)| *n == a) {
            Some(c) => c.1 += 1,
            None => counts.push((a, 1)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    let names: Vec<&str> = counts.iter().take(3).map(|c| c.0).collect();
    match counts.len() {
        0 => String::new(),
        n if n <= 3 => names.join(", "),
        _ => tf(loc, "mix.artists_more", &[("names", &names.join(", "))]),
    }
}

impl crate::state::OrbisApp {
    /// Rebuilds the mixes when the library, the day or the language changed. Called every frame; cheap when nothing did.
    /// Big libraries build on a worker (a full sort of the library); the current mixes stay until the new ones land.
    // shortcut: the build copies `measured` (one entry per analysed track); share it behind an Arc if rebuilds hitch.
    pub fn refresh_mixes(&mut self) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let offset = local_utc_offset_secs(now);
        let local = now.saturating_add_signed(offset);
        let stamp = (self.tracks_rev, local / DAY, day_slot(local), self.session.locale);
        if self.mixes_stamp == Some(stamp) {
            return;
        }
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (stamp.0, stamp.1, stamp.2, stamp.3 as u8).hash(&mut h);
            h.finish()
        };
        let inline = self.tracks.len() < crate::bg_cache::BG_MIN_ITEMS;
        let Some(built) = self.mixes_bg.try_get(key, 0, inline, || {
            let tracks = std::sync::Arc::clone(&self.tracks);
            let (liked, ratings, history) = (self.session.liked.clone(), self.session.ratings.clone(), self.session.play_history.clone());
            let (dates, measured) = (std::sync::Arc::clone(&self.album_dates), self.engine_ui.meta.measured.clone());
            let (nonces, locale) = (self.session.mix_nonces.clone(), self.session.locale);
            move || {
                build_mixes(&MixInputs {
                    tracks: &tracks,
                    liked: &liked,
                    ratings: &ratings,
                    history: &history,
                    dates: &dates,
                    measured: &measured,
                    now_unix: now,
                    utc_offset_secs: offset,
                    nonces: &nonces,
                    locale,
                })
            }
        }) else {
            return;
        };
        self.mixes_stamp = Some(stamp);
        let built = (*built).clone();
        // A library too small for any mix keeps the bundled demo mixes.
        if !built.is_empty() || self.mixes.iter().any(|m| !m.key.starts_with("seed:")) {
            self.mixes = built;
        }
    }
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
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
}
