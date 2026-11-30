//! "Made for you" mixes built from the local library, modelled on Spotify Daily Mix / Apple Music
//! personal mixes / Plexamp Time Travel: favourites, heavy rotation, new additions, forgotten
//! favourites, per-genre blends, a decade and two tempo moods. Rebuilt once a day (seeded by date),
//! so the selection changes daily but stays put within a day.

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
    pub locale: LocaleId,
}

#[derive(Default, Clone, Copy)]
struct Stat {
    plays: u32,
    recent: u32,
    last: u64,
}

pub fn build_mixes(inp: &MixInputs) -> Vec<Mix> {
    let loc = inp.locale;
    let day = inp.now_unix / DAY;
    let liked: HashSet<&str> = inp.liked.iter().map(String::as_str).collect();
    let mut stats: HashMap<&str, Stat> = HashMap::new();
    for h in inp.history.iter().filter(|h| h.played_pct >= 30) {
        let s = stats.entry(h.track_id.as_str()).or_default();
        s.plays += 1;
        s.last = s.last.max(h.played_at_unix);
        if inp.now_unix.saturating_sub(h.played_at_unix) <= 30 * DAY {
            s.recent += 1;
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
            key, art, first, last: last.to_string(), description: desc, cover_path: None,
        });
    };

    // Favourites: liked, highly rated or played often.
    let favs: Vec<&Track> = all.iter().copied().filter(|t| liked.contains(t.id.as_str()) || stars(t) >= 4 || stat(t).plays >= 3).collect();
    push("favorites".into(), 0, t(loc, "mix.favorites.first").into(), t(loc, "mix.favorites.last"), t(loc, "mix.favorites.desc").into(), daily_cut(favs, "favorites", day, &affinity));

    // On Repeat: this month's most played, as a chart (no shuffle).
    let mut repeat: Vec<&Track> = all.iter().copied().filter(|t| stat(t).recent >= 2).collect();
    repeat.sort_by_key(|t| (std::cmp::Reverse(stat(t).recent), std::cmp::Reverse(stat(t).last)));
    repeat.truncate(MAX_TRACKS);
    push("repeat".into(), 1, t(loc, "mix.repeat.first").into(), t(loc, "mix.repeat.last"), t(loc, "mix.repeat.desc").into(), spread_artists(repeat));

    // One blend per top genre (weighted by listening, then size): Spotify's Daily Mix 1–3.
    let mut by_genre: HashMap<String, Vec<&Track>> = HashMap::new();
    for tr in &all {
        by_genre.entry(resolve_track_genre(tr)).or_default().push(tr);
    }
    let mut genres: Vec<(String, Vec<&Track>)> = by_genre.into_iter().filter(|(_, v)| v.len() >= MIN_TRACKS).collect();
    let weight = |v: &[&Track]| v.iter().map(|t| 1.0 + affinity(t)).sum::<f64>();
    genres.sort_by(|a, b| weight(&b.1).total_cmp(&weight(&a.1)).then_with(|| a.0.cmp(&b.0)));
    for (i, (g, v)) in genres.into_iter().take(3).enumerate() {
        let key = format!("genre:{g}");
        let desc = tf(loc, "mix.genre.desc", &[("genre", &g)]);
        let cut = daily_cut(v, &key, day, &affinity);
        push(key, 4 + i as u8, g, t(loc, "mix.genre.last"), desc, cut);
    }

    // Fresh Arrivals: the most recently added tracks.
    let mut fresh = all.clone();
    fresh.sort_by_key(|t| std::cmp::Reverse(inp.dates.get(&t.id).map_or(i64::MIN, |d| d.0)));
    fresh.truncate(MAX_TRACKS);
    push("fresh".into(), 2, t(loc, "mix.fresh.first").into(), t(loc, "mix.fresh.last"), t(loc, "mix.fresh.desc").into(), daily_cut(fresh, "fresh", day, &|_| 0.0));

    // Forgotten Gems: loved or replayed once, silent for six weeks.
    let gems: Vec<&Track> = all
        .iter()
        .copied()
        .filter(|t| {
            let s = stat(t);
            (s.plays >= 2 || liked.contains(t.id.as_str())) && inp.now_unix.saturating_sub(s.last) > 42 * DAY
        })
        .collect();
    push("rediscover".into(), 3, t(loc, "mix.rediscover.first").into(), t(loc, "mix.rediscover.last"), t(loc, "mix.rediscover.desc").into(), daily_cut(gems, "rediscover", day, &affinity));

    // Time Travel: one decade a day, rotating through those the library covers.
    let mut decades: BTreeMap<u16, Vec<&Track>> = BTreeMap::new();
    for tr in &all {
        if let Some(y) = inp.dates.get(&tr.id).and_then(|d| d.1).filter(|y| (1900..=2100).contains(y)) {
            decades.entry(y / 10 * 10).or_default().push(tr);
        }
    }
    let decades: Vec<(u16, Vec<&Track>)> = decades.into_iter().filter(|(_, v)| v.len() >= MIN_TRACKS).collect();
    if !decades.is_empty() {
        let (dec, v) = decades[(day as usize) % decades.len()].clone();
        let label = if dec < 2000 { format!("{}s", dec % 100) } else { format!("{dec}s") };
        let desc = tf(loc, "mix.decade.desc", &[("decade", &label)]);
        push(format!("decade:{dec}"), 7, label, t(loc, "mix.decade.last"), desc, daily_cut(v, "decade", day, &affinity));
    }

    // Tempo moods from the analyser's measured BPM.
    let bpm = |t: &Track| inp.measured.get(&t.id).and_then(|m| m.0).filter(|b| *b > 0.0);
    let slow: Vec<&Track> = all.iter().copied().filter(|t| bpm(t).is_some_and(|b| b < SLOW_BPM)).collect();
    let n = (SLOW_BPM as u32).to_string();
    push("slow".into(), 8, t(loc, "mix.slow.first").into(), t(loc, "mix.slow.last"), tf(loc, "mix.slow.desc", &[("bpm", &n)]), daily_cut(slow, "slow", day, &affinity));
    let fast: Vec<&Track> = all.iter().copied().filter(|t| bpm(t).is_some_and(|b| b >= FAST_BPM)).collect();
    let n = (FAST_BPM as u32).to_string();
    push("energy".into(), 9, t(loc, "mix.energy.first").into(), t(loc, "mix.energy.last"), tf(loc, "mix.energy.desc", &[("bpm", &n)]), daily_cut(fast, "energy", day, &affinity));

    out
}

/// Keeps the best `MAX_TRACKS` by `score` plus a daily random nudge, shuffles them and spreads artists.
fn daily_cut<'a>(mut pool: Vec<&'a Track>, key: &str, day: u64, score: &dyn Fn(&Track) -> f64) -> Vec<&'a Track> {
    let seed = fnv1a(key.as_bytes()) ^ day.wrapping_mul(0x9E37_79B9_7F4A_7C15);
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
        *left.get_mut(t.artist.as_str()).expect("counted") -= 1;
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
    // shortcut: rebuilds on the UI thread (tens of ms on a 50k-track library) per library change; move to a background task if imports stutter.
    pub fn refresh_mixes(&mut self) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let stamp = (self.tracks_rev, now / DAY, self.session.locale);
        if self.mixes_stamp == Some(stamp) {
            return;
        }
        self.mixes_stamp = Some(stamp);
        let built = build_mixes(&MixInputs {
            tracks: &self.tracks, liked: &self.session.liked, ratings: &self.session.ratings, history: &self.session.play_history,
            dates: &self.album_dates, measured: &self.engine_ui.meta.measured, now_unix: now, locale: self.session.locale,
        });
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
            id: format!("t{i}"), title: format!("Song {i}"), album: format!("Album {}", i / 4), artist: artist.into(),
            genre: genre.into(), duration: 200.0, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(),
            is_lossy: false, is_dsd: false, wave: Vec::new(), cover_path: None, audio_path: format!("/x/{i}.flac").into(),
        }
    }

    #[test]
    fn builds_daily_stable_mixes_with_spread_artists() {
        let tracks: Vec<Track> = (0..60).map(|i| track(i, ["A", "B", "C"][i % 3], if i < 30 { "Jazz" } else { "Classical" })).collect();
        let liked: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
        let now = 1_800_000_000;
        let history: Vec<PlayHistoryEntry> = (0..20)
            .flat_map(|i| (0..3).map(move |k| PlayHistoryEntry { id: i * 3 + k, track_id: format!("t{i}"), played_at_unix: now - 3600 * (k + 1), played_pct: 90, duration: 200.0 }))
            .collect();
        let dates: AlbumDates = (0..60).map(|i| (format!("t{i}"), (i as i64, Some(1990 + (i as u16 % 2) * 10)))).collect();
        let measured = HashMap::new();
        let ratings = BTreeMap::new();
        let inp = MixInputs { tracks: &tracks, liked: &liked, ratings: &ratings, history: &history, dates: &dates, measured: &measured, now_unix: now, locale: LocaleId::En };
        let a = build_mixes(&inp);
        let keys: Vec<&str> = a.iter().map(|m| m.key.as_str()).collect();
        for k in ["favorites", "repeat", "genre:Jazz", "genre:Classical", "fresh"] {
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
}
