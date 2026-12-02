//! "Made for you" mixes built from the local library, modelled on Spotify Daily Mix / Apple Music
//! personal mixes / Plexamp Time Travel: favourites, heavy rotation, new additions, forgotten
//! favourites, per-genre blends, a decade and two tempo moods. Rebuilt once a day (seeded by date),
//! so the selection changes daily but stays put within a day. `refresh` feeds `build_mixes` a bounded pool, never
//! the whole library.

mod cut;
mod refresh;
mod section;
#[cfg(test)]
mod tests;

pub use section::{MixSection, day_slot, mix_section};

use crate::album_logic::AlbumDates;
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::{t, tf};
use cut::{artist_line, daily_cut, spread_artists};
use orbis_types::{LocaleId, Mix, PlayHistoryEntry, Track};
use section::{DAY_KEYS, SLOT_KEYS};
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
