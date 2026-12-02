//! How a mix cuts its pool: the best `MAX_TRACKS` with a daily nudge, shuffled, artists spread out.

use super::MAX_TRACKS;
use crate::i18n::tf;
use crate::library_logic::fisher_yates_shuffle;
use orbis_control::db::fnv1a;
use orbis_types::{LocaleId, Track};
use std::collections::HashMap;

/// Keeps the best `MAX_TRACKS` by `score` plus a daily random nudge (re-rolled by `nonce`), shuffles them and spreads artists.
pub(super) fn daily_cut<'a>(mut pool: Vec<&'a Track>, key: &str, day: u64, nonce: u32, score: &dyn Fn(&Track) -> f64) -> Vec<&'a Track> {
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
pub(super) fn spread_artists(mut rest: Vec<&Track>) -> Vec<&Track> {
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
pub(super) fn artist_line(tracks: &[&Track], loc: LocaleId) -> String {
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

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
