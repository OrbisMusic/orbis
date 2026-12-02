use super::http::get_json;
use super::text::{itunes_big_artwork, mb_credit_name, mb_term, similarity, str_at, u16_at};
use super::{OnlineRelease, OnlineTrack};
use orbis_types::Track;
use serde_json::Value;
use std::path::Path;

/// Tag pairs to try: the tags as-is, then "Artist - Title" (and the reverse) split out of a ripped title
/// whose artist tag is only the uploader, e.g. title "Bond - viva!", artist "BONDshineOficial".
pub(super) fn track_query_candidates(artist: &str, title: &str) -> Vec<(String, String)> {
    let mut out = vec![(artist.to_string(), title.to_string())];
    if let Some((l, r)) = title.split_once(" - ").map(|(l, r)| (l.trim(), r.trim()))
        && !l.is_empty()
        && !r.is_empty()
    {
        out.push((l.to_string(), r.to_string()));
        out.push((r.to_string(), l.to_string()));
    }
    out
}

/// Single-track lookup (when there is no album context), trying each candidate tag pair in order.
pub async fn lookup_track(artist: &str, title: &str) -> Option<(OnlineTrack, OnlineRelease)> {
    for (a, t) in track_query_candidates(artist, title) {
        if let Some(found) = lookup_track_once(&a, &t).await {
            return Some(found);
        }
    }
    None
}

/// iTunes song search, then MusicBrainz recording search.
async fn lookup_track_once(artist: &str, title: &str) -> Option<(OnlineTrack, OnlineRelease)> {
    if artist.trim().is_empty() || title.trim().is_empty() {
        return None;
    }
    let term = format!("{artist} {title}");
    if let Some(found) = get_json("https://itunes.apple.com/search", &[("term", &term), ("media", "music"), ("entity", "song"), ("limit", "15")]).await
        && let Some(t) = found.get("results").and_then(Value::as_array).and_then(|rs| {
            rs.iter()
                .map(|r| (similarity(str_at(r, "/trackName").unwrap_or(""), title), similarity(str_at(r, "/artistName").unwrap_or(""), artist), r))
                .filter(|(a, b, _)| *a > 0 && *b > 0)
                // Prefer the album release over a single/EP carrying the same song.
                .max_by_key(|(a, b, r)| {
                    let coll = str_at(r, "/collectionName").unwrap_or("");
                    (a * 2 + b) * 2 + u8::from(!(coll.ends_with(" - Single") || coll.ends_with(" - EP")))
                })
                .map(|x| x.2)
        })
    {
        let track = OnlineTrack {
            title: str_at(t, "/trackName").unwrap_or(title).to_string(),
            track_number: u16_at(t, "/trackNumber"),
            disc_number: u16_at(t, "/discNumber"),
            duration_secs: t.get("trackTimeMillis").and_then(Value::as_f64).map(|ms| ms / 1000.0),
            isrc: None,
            credits: Vec::new(),
        };
        let rel = OnlineRelease {
            source: "iTunes",
            album_title: str_at(t, "/collectionName").unwrap_or("").to_string(),
            artist: str_at(t, "/artistName").unwrap_or(artist).to_string(),
            release_date: str_at(t, "/releaseDate").map(|d| d.get(..10).unwrap_or(d).to_string()),
            genre: str_at(t, "/primaryGenreName").map(str::to_string),
            itunes_collection_id: t.get("collectionId").and_then(Value::as_u64),
            cover_url: str_at(t, "/artworkUrl100").map(itunes_big_artwork),
            ..Default::default()
        };
        return Some((track, rel));
    }
    let q = format!("recording:\"{}\" AND artist:\"{}\"", mb_term(title), mb_term(artist));
    let found = get_json("https://musicbrainz.org/ws/2/recording", &[("query", &q), ("fmt", "json"), ("limit", "8")]).await?;
    let r = found
        .get("recordings")?
        .as_array()?
        .iter()
        .map(|r| (similarity(str_at(r, "/title").unwrap_or(""), title), similarity(&mb_credit_name(r), artist), r))
        .filter(|(a, b, _)| *a > 0 && *b > 0)
        .max_by_key(|(a, b, _)| a * 2 + b)?
        .2;
    mb_recording(r)
}

/// Identifies the file by its sound: Chromaprint -> AcoustID -> MusicBrainz recording. Opt-in: the caller passes
/// the user's AcoustID application key, since the fingerprint is sent to api.acoustid.org.
pub async fn lookup_track_acoustic(path: &Path, duration_secs: f64, key: &str) -> Option<(OnlineTrack, OnlineRelease)> {
    if key.trim().is_empty() {
        return None;
    }
    let p = path.to_path_buf();
    let fp = tokio::task::spawn_blocking(move || orbis_analysis::chromaprint_base64(&p)).await.ok()??;
    let dur = format!("{:.0}", duration_secs.max(1.0));
    let found =
        get_json("https://api.acoustid.org/v2/lookup", &[("client", key.trim()), ("meta", "recordingids"), ("duration", &dur), ("fingerprint", &fp)]).await?;
    let id = acoustid_best_recording(&found)?;
    let r = get_json(&format!("https://musicbrainz.org/ws/2/recording/{id}"), &[("inc", "releases+artist-credits+isrcs"), ("fmt", "json")]).await?;
    mb_recording(&r)
}

/// Recording id of the best AcoustID match; weak matches (< 0.8) are ignored so a wrong song never wins.
pub(super) fn acoustid_best_recording(found: &Value) -> Option<String> {
    found
        .get("results")?
        .as_array()?
        .iter()
        .filter(|r| r.get("score").and_then(Value::as_f64).unwrap_or(0.0) >= 0.8)
        .max_by(|a, b| a["score"].as_f64().unwrap_or(0.0).total_cmp(&b["score"].as_f64().unwrap_or(0.0)))
        .and_then(|r| str_at(r, "/recordings/0/id"))
        // MBIDs are UUIDs; anything else must not be spliced into the next URL.
        .filter(|id| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .map(str::to_string)
}

/// One MusicBrainz recording (search hit or direct lookup) as track + its first release.
fn mb_recording(r: &Value) -> Option<(OnlineTrack, OnlineRelease)> {
    let rel_id = str_at(r, "/releases/0/id");
    Some((
        OnlineTrack {
            title: str_at(r, "/title")?.to_string(),
            duration_secs: r.get("length").and_then(Value::as_f64).map(|ms| ms / 1000.0),
            isrc: str_at(r, "/isrcs/0").map(str::to_string),
            ..Default::default()
        },
        OnlineRelease {
            source: "MusicBrainz",
            album_title: str_at(r, "/releases/0/title").unwrap_or("").to_string(),
            artist: mb_credit_name(r),
            release_date: str_at(r, "/first-release-date").map(str::to_string),
            mb_release_id: rel_id.map(str::to_string),
            cover_url: rel_id.map(|id| format!("https://coverartarchive.org/release/{id}/front-1200")),
            ..Default::default()
        },
    ))
}

/// Matches each library track (album order) to the online tracklist; `None` when nothing is confident.
/// Title match counts most; duration and position settle files with placeholder titles ("Track 01").
pub fn match_tracks(local: &[Track], online: &[OnlineTrack]) -> Vec<Option<usize>> {
    let same_len = local.len() == online.len();
    let mut cand: Vec<(u8, usize, usize)> = Vec::new();
    for (li, l) in local.iter().enumerate() {
        for (oi, o) in online.iter().enumerate() {
            let mut s = similarity(&l.title, &o.title) * 2;
            if let Some(d) = o.duration_secs.filter(|_| l.duration > 0.0) {
                let diff = (d - l.duration).abs();
                s += if diff <= 2.0 {
                    2
                } else if diff <= 6.0 {
                    1
                } else {
                    0
                };
            }
            if same_len && li == oi {
                s += 1;
            }
            if s >= 3 {
                cand.push((s, li, oi));
            }
        }
    }
    cand.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out = vec![None; local.len()];
    let mut used = vec![false; online.len()];
    for (_, li, oi) in cand {
        if out[li].is_none() && !used[oi] {
            out[li] = Some(oi);
            used[oi] = true;
        }
    }
    out
}
