//! Verified metadata from public catalogs: iTunes Search first, MusicBrainz (+ Cover Art Archive) as fallback
//! for albums and tracks; MusicBrainz + Wikidata + Wikipedia for artists. Results are only used inside the app
//! (DB + app-support image files); nothing here writes to the user's audio files.

use orbis_types::{MetadataCredit, Track};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;
/// MusicBrainz asks for at most one request per second per client.
const MB_INTERVAL: Duration = Duration::from_millis(1_050);

fn host_allowed(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    let exact = ["itunes.apple.com", "musicbrainz.org", "coverartarchive.org", "archive.org", "www.wikidata.org", "api.acoustid.org"];
    exact.contains(&h.as_str()) || [".mzstatic.com", ".archive.org", ".wikipedia.org", ".wikimedia.org"].iter().any(|s| h.ends_with(s))
}

fn url_allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(host_allowed)
}

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    crate::ai_http::ensure_tls_provider();
    // Cover Art Archive and Commons answer with redirects to their storage hosts; only follow known hosts.
    let policy = reqwest::redirect::Policy::custom(|a| if a.previous().len() >= 5 || !url_allowed(a.url()) { a.stop() } else { a.follow() });
    reqwest::Client::builder()
        .user_agent(orbis_catalog::USER_AGENT)
        .redirect(policy)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

static MB_NEXT_SLOT: Mutex<Option<Instant>> = Mutex::new(None);

async fn get_bytes(url: reqwest::Url, max: usize) -> Option<Vec<u8>> {
    if !url_allowed(&url) {
        return None;
    }
    let is_mb = url.host_str() == Some("musicbrainz.org");
    // MusicBrainz answers 503 when it is busy or throttling; spaced retries usually get through.
    for attempt in 0..if is_mb { 3 } else { 1 } {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(2_000)).await;
        }
        match fetch_once(url.clone(), max, is_mb).await {
            Err(true) => continue,
            Err(false) => return None,
            Ok(bytes) => return Some(bytes),
        }
    }
    None
}

/// `Err(true)` = retryable (503), `Err(false)` = give up.
async fn fetch_once(url: reqwest::Url, max: usize, is_mb: bool) -> Result<Vec<u8>, bool> {
    if is_mb {
        let wait = {
            let mut next = MB_NEXT_SLOT.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let slot = next.map_or(now, |t| t.max(now));
            *next = Some(slot + MB_INTERVAL);
            slot - now
        };
        tokio::time::sleep(wait).await;
    }
    let resp = CLIENT.get(url).send().await.map_err(|_| false)?;
    if resp.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE {
        return Err(true);
    }
    if !resp.status().is_success() {
        return Err(false);
    }
    orbis_catalog::read_response_bounded(resp, max).await.map_err(|_| false)
}

async fn get_json(base: &str, query: &[(&str, &str)]) -> Option<Value> {
    let url = reqwest::Url::parse_with_params(base, query).ok()?;
    serde_json::from_slice(&get_bytes(url, MAX_JSON_BYTES).await?).ok()
}

/// Lower-case alphanumerics with bracketed parts and " - Remastered"-style suffixes removed.
pub fn norm(s: &str) -> String {
    let s = strip_track_prefix(s);
    let base = s.split(" - ").next().unwrap_or(s);
    let mut out = String::new();
    let mut depth = 0_i32;
    for c in base.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase().map(fold_accent)),
            _ => {}
        }
    }
    out
}

/// "03 - Title" / "1-03 Title" -> "Title": a track number, not "Title - 2011 Remaster", so it goes before the suffix cut.
fn strip_track_prefix(s: &str) -> &str {
    let lead = |x: &str| x.chars().take_while(char::is_ascii_digit).count();
    let t = s.trim_start();
    let digits = lead(t);
    if !(1..=3).contains(&digits) {
        return s;
    }
    if let Some(after) = t[digits..].strip_prefix('-') {
        let d2 = lead(after);
        if (1..=3).contains(&d2) && after[d2..].starts_with(' ') {
            return after[d2..].trim_start();
        }
    }
    t[digits..].trim_start().strip_prefix(['-', '.', '_']).map_or(s, str::trim_start)
}

/// Base letter of an accented lowercase letter, so "Tìm Em Là Của Anh" matches an unaccented "Tim Em La Cua Anh".
fn fold_accent(c: char) -> char {
    const GROUPS: [(&str, char); 8] = [
        ("àáạảãâầấậẩẫăằắặẳẵäåā", 'a'),
        ("èéẹẻẽêềếệểễëē", 'e'),
        ("ìíịỉĩïîī", 'i'),
        ("òóọỏõôồốộổỗơờớợởỡöøō", 'o'),
        ("ùúụủũưừứựửữüûū", 'u'),
        ("ỳýỵỷỹÿ", 'y'),
        ("đ", 'd'),
        ("ñ", 'n'),
    ];
    if c.is_ascii() {
        return c;
    }
    GROUPS.iter().find(|(set, _)| set.contains(c)).map_or(c, |&(_, base)| base)
}

/// 2 = same, 1 = one contains the other, 0 = different.
pub(crate) fn similarity(a: &str, b: &str) -> u8 {
    let (a, b) = (norm(a), norm(b));
    if a.is_empty() || b.is_empty() {
        0
    } else if a == b {
        2
    } else if a.len().min(b.len()) >= 3 && (a.contains(&b) || b.contains(&a)) {
        1
    } else {
        0
    }
}

/// Strips characters that would change a Lucene query's meaning in MusicBrainz search.
fn mb_term(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '"' | '\\')).collect()
}

fn str_at<'a>(v: &'a Value, ptr: &str) -> Option<&'a str> {
    v.pointer(ptr).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn u16_at(v: &Value, ptr: &str) -> Option<u16> {
    v.pointer(ptr).and_then(|x| x.as_u64().or_else(|| x.as_str()?.parse().ok())).and_then(|n| u16::try_from(n).ok())
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OnlineTrack {
    pub title: String,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub duration_secs: Option<f64>,
    pub isrc: Option<String>,
    /// MusicBrainz recording-level relationships for this track only.
    pub credits: Vec<MetadataCredit>,
}

#[derive(Debug, Clone, Default)]
pub struct OnlineRelease {
    pub source: &'static str,
    pub album_title: String,
    pub artist: String,
    pub release_date: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub copyright: Option<String>,
    pub country: Option<String>,
    pub catalog_number: Option<String>,
    pub barcode: Option<String>,
    pub release_type: Option<String>,
    pub total_tracks: Option<u16>,
    pub total_discs: Option<u16>,
    pub mb_release_id: Option<String>,
    pub itunes_collection_id: Option<u64>,
    pub cover_url: Option<String>,
    pub tracks: Vec<OnlineTrack>,
    /// MusicBrainz release-level relationships (whole album); per-track ones live on `OnlineTrack::credits`.
    pub credits: Vec<MetadataCredit>,
}

/// What the local files say about the release, used to reject text matches that cannot be it.
#[derive(Debug, Clone, Copy, Default)]
pub struct MatchHints {
    /// Files of this album in the library (a lower bound on the release's track count).
    pub local_tracks: usize,
    /// `TOTALTRACKS` from the tags, when tagged.
    pub tag_total: Option<u16>,
    /// Release year from the tags, when tagged.
    pub year: Option<u16>,
}

/// Whether a catalog release with this track count and year could hold the local files. Unknown values never reject.
pub fn plausible(candidate_tracks: Option<u16>, candidate_year: Option<u16>, hints: &MatchHints) -> bool {
    let tracks_ok = match (candidate_tracks, hints.tag_total) {
        (Some(c), Some(t)) => c.abs_diff(t) <= 1,
        // Partial albums are common: without a tagged total the files only set a minimum.
        (Some(c), None) => usize::from(c) >= hints.local_tracks,
        (None, _) => true,
    };
    let year_ok = match (candidate_year, hints.year) {
        (Some(c), Some(y)) => c.abs_diff(y) <= 1,
        _ => true,
    };
    tracks_ok && year_ok
}

fn year_at(v: &Value, ptr: &str) -> Option<u16> {
    str_at(v, ptr).and_then(|d| d.get(..4)?.parse().ok())
}

/// iTunes first; MusicBrainz when iTunes has no confident match.
pub async fn lookup_release(artist: &str, album: &str, hints: &MatchHints) -> Option<OnlineRelease> {
    if artist.trim().is_empty() || album.trim().is_empty() {
        return None;
    }
    match itunes_release(artist, album, hints).await {
        Some(r) => Some(r),
        None => mb_release(artist, album, hints).await,
    }
}

/// `lookup_release` plus MusicBrainz credits; costs an extra MB round trip when iTunes won the match.
pub async fn lookup_release_with_credits(artist: &str, album: &str, hints: &MatchHints) -> Option<OnlineRelease> {
    let mut rel = lookup_release(artist, album, hints).await?;
    if rel.source == "iTunes"
        && let Some(mb) = mb_release(artist, album, hints).await
    {
        // shortcut: pairs tracks by disc+track number, so a different MB edition can misalign bonus tracks; match by title if that shows up.
        for t in &mut rel.tracks {
            if let Some(m) = mb
                .tracks
                .iter()
                .find(|m| m.disc_number.unwrap_or(1) == t.disc_number.unwrap_or(1) && m.track_number.is_some() && m.track_number == t.track_number)
            {
                t.credits.clone_from(&m.credits);
            }
        }
        rel.credits = mb.credits;
        rel.mb_release_id = mb.mb_release_id;
    }
    Some(rel)
}

/// Artist credits from one MusicBrainz `relations` array (release or recording), deduped.
fn mb_relation_credits(rels: Option<&Value>) -> Vec<MetadataCredit> {
    let mut out: Vec<MetadataCredit> = Vec::new();
    for r in rels.and_then(Value::as_array).into_iter().flatten() {
        let (Some(name), Some(kind)) = (str_at(r, "/artist/name"), str_at(r, "/type")) else { continue };
        let attrs: Vec<&str> = r
            .get("attributes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|a| !matches!(*a, "guest" | "additional" | "solo" | "minor"))
            .collect();
        let (role, instrument) = match kind {
            "instrument" | "vocal" => ("performer", Some(attrs.join(", ")).filter(|s| !s.is_empty()).or_else(|| (kind == "vocal").then(|| "vocals".into()))),
            other => (other, None),
        };
        if out.len() >= 40 {
            break;
        }
        if !out.iter().any(|c| c.name.eq_ignore_ascii_case(name) && c.role == role && c.instrument == instrument) {
            out.push(MetadataCredit { name: name.to_string(), role: role.to_string(), instrument });
        }
    }
    out
}

fn itunes_big_artwork(url: &str) -> String {
    // artworkUrl100 ends in `/100x100bb.jpg`; the CDN renders any size on request.
    url.replace("100x100bb", "1400x1400bb")
}

async fn itunes_release(artist: &str, album: &str, hints: &MatchHints) -> Option<OnlineRelease> {
    let term = format!("{artist} {album}");
    let found = get_json("https://itunes.apple.com/search", &[("term", &term), ("media", "music"), ("entity", "album"), ("limit", "15")]).await?;
    let best = found
        .get("results")?
        .as_array()?
        .iter()
        .filter(|r| plausible(u16_at(r, "/trackCount"), year_at(r, "/releaseDate"), hints))
        .map(|r| {
            let a = similarity(str_at(r, "/collectionName").unwrap_or(""), album);
            let b = similarity(str_at(r, "/artistName").unwrap_or(""), artist);
            (a * 2 + b, a, b, r)
        })
        .filter(|(_, a, b, _)| *a > 0 && *b > 0)
        .max_by_key(|(score, ..)| *score)?
        .3;
    itunes_release_by_id(best.get("collectionId")?.as_u64()?).await
}

/// One iTunes album with its songs, by collection id (a pinned or chosen candidate).
pub async fn itunes_release_by_id(id: u64) -> Option<OnlineRelease> {
    let detail = get_json("https://itunes.apple.com/lookup", &[("id", &id.to_string()), ("entity", "song"), ("limit", "200")]).await?;
    let results = detail.get("results")?.as_array()?;
    let best = results.iter().find(|r| str_at(r, "/wrapperType") == Some("collection"))?;
    let mut tracks = Vec::new();
    let mut total_discs = None::<u16>;
    for t in results {
        if str_at(t, "/wrapperType") != Some("track") {
            continue;
        }
        let Some(title) = str_at(t, "/trackName") else { continue };
        total_discs = total_discs.max(u16_at(t, "/discCount"));
        tracks.push(OnlineTrack {
            title: title.to_string(),
            track_number: u16_at(t, "/trackNumber"),
            disc_number: u16_at(t, "/discNumber"),
            duration_secs: t.get("trackTimeMillis").and_then(Value::as_f64).map(|ms| ms / 1000.0),
            isrc: None,
            credits: Vec::new(),
        });
    }
    Some(OnlineRelease {
        source: "iTunes",
        album_title: str_at(best, "/collectionName")?.to_string(),
        artist: str_at(best, "/artistName").unwrap_or("").to_string(),
        release_date: str_at(best, "/releaseDate").map(|d| d.get(..10).unwrap_or(d).to_string()),
        genre: str_at(best, "/primaryGenreName").map(str::to_string),
        copyright: str_at(best, "/copyright").map(str::to_string),
        release_type: str_at(best, "/collectionType").map(str::to_string),
        total_tracks: u16_at(best, "/trackCount"),
        total_discs,
        itunes_collection_id: Some(id),
        cover_url: str_at(best, "/artworkUrl100").map(itunes_big_artwork),
        tracks,
        ..Default::default()
    })
}

fn mb_credit_name(v: &Value) -> String {
    v.get("artist-credit")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|c| format!("{}{}", str_at(c, "/name").unwrap_or(""), c.get("joinphrase").and_then(Value::as_str).unwrap_or(""))).collect())
        .unwrap_or_default()
}

async fn mb_release(artist: &str, album: &str, hints: &MatchHints) -> Option<OnlineRelease> {
    let q = format!("release:\"{}\" AND artist:\"{}\"", mb_term(album), mb_term(artist));
    let found = get_json("https://musicbrainz.org/ws/2/release", &[("query", &q), ("fmt", "json"), ("limit", "8")]).await?;
    let best = found
        .get("releases")?
        .as_array()?
        .iter()
        .filter(|r| plausible(u16_at(r, "/track-count"), year_at(r, "/date"), hints))
        .map(|r| {
            let a = similarity(str_at(r, "/title").unwrap_or(""), album);
            let b = similarity(&mb_credit_name(r), artist);
            let mb_score = r.get("score").and_then(Value::as_u64).unwrap_or(0);
            ((a * 2 + b) as u64 * 1000 + mb_score, a, b, r)
        })
        .filter(|(_, a, b, _)| *a > 0 && *b > 0)
        .max_by_key(|(score, ..)| *score)?
        .3;
    mb_release_by_id(str_at(best, "/id")?).await
}

/// One MusicBrainz release with tracklist, ISRCs, labels and relations, by MBID (tag, fingerprint, pin or search hit).
pub async fn mb_release_by_id(id: &str) -> Option<OnlineRelease> {
    if !orbis_types::is_mbid(id) {
        return None;
    }
    let url = format!("https://musicbrainz.org/ws/2/release/{id}");
    let base_inc = "recordings+isrcs+labels+artist-credits+genres+release-groups";
    // Huge box sets can blow MAX_JSON_BYTES once relationships are included: retry lean so the tracklist survives.
    let detail = match get_json(&url, &[("inc", &format!("{base_inc}+artist-rels+recording-level-rels")), ("fmt", "json")]).await {
        Some(d) => Some(d),
        None => get_json(&url, &[("inc", base_inc), ("fmt", "json")]).await,
    };
    let d = detail.as_ref()?;
    let media = d.get("media").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut tracks = Vec::new();
    for m in &media {
        let disc = u16_at(m, "/position");
        for t in m.get("tracks").and_then(Value::as_array).into_iter().flatten() {
            let Some(title) = str_at(t, "/title") else { continue };
            tracks.push(OnlineTrack {
                title: title.to_string(),
                track_number: u16_at(t, "/position"),
                disc_number: disc,
                duration_secs: t.get("length").and_then(Value::as_f64).map(|ms| ms / 1000.0),
                isrc: str_at(t, "/recording/isrcs/0").map(str::to_string),
                credits: mb_relation_credits(t.pointer("/recording/relations")),
            });
        }
    }
    let genre = d
        .get("genres")
        .and_then(Value::as_array)
        .and_then(|g| g.iter().max_by_key(|x| x.get("count").and_then(Value::as_u64).unwrap_or(0)))
        .and_then(|g| str_at(g, "/name"))
        .map(str::to_string);
    let cover = format!("https://coverartarchive.org/release/{id}/front-1200");
    Some(OnlineRelease {
        source: "MusicBrainz",
        album_title: str_at(d, "/title")?.to_string(),
        artist: mb_credit_name(d),
        release_date: str_at(d, "/date").map(str::to_string),
        genre,
        label: str_at(d, "/label-info/0/label/name").map(str::to_string),
        country: str_at(d, "/country").map(str::to_string),
        catalog_number: str_at(d, "/label-info/0/catalog-number").map(str::to_string),
        barcode: str_at(d, "/barcode").map(str::to_string),
        release_type: str_at(d, "/release-group/primary-type").map(str::to_string),
        total_tracks: Some(tracks.len()).filter(|&n| n > 0).and_then(|n| u16::try_from(n).ok()),
        total_discs: Some(media.len()).filter(|&n| n > 0).and_then(|n| u16::try_from(n).ok()),
        mb_release_id: Some(id.to_string()),
        cover_url: Some(cover),
        tracks,
        credits: mb_relation_credits(d.get("relations")),
        ..Default::default()
    })
}

/// One release a user can pick in the "Wrong match?" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseCandidate {
    pub source: &'static str,
    /// MusicBrainz release MBID, or the iTunes collection id as text.
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u16>,
    pub track_count: Option<u16>,
    pub label: Option<String>,
    pub country: Option<String>,
    pub format: Option<String>,
}

/// Up to `limit` releases for the picker: MusicBrainz search hits first, then iTunes. Search results only, no detail fetches.
pub async fn release_candidates(artist: &str, album: &str, limit: usize) -> Vec<ReleaseCandidate> {
    let mut out = Vec::new();
    let q = format!("release:\"{}\" AND artist:\"{}\"", mb_term(album), mb_term(artist));
    if let Some(found) = get_json("https://musicbrainz.org/ws/2/release", &[("query", &q), ("fmt", "json"), ("limit", "8")]).await {
        for r in found.get("releases").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = str_at(r, "/id").filter(|id| orbis_types::is_mbid(id)) else { continue };
            out.push(ReleaseCandidate {
                source: "MusicBrainz",
                id: id.to_string(),
                title: str_at(r, "/title").unwrap_or("").to_string(),
                artist: mb_credit_name(r),
                year: year_at(r, "/date"),
                track_count: u16_at(r, "/track-count"),
                label: str_at(r, "/label-info/0/label/name").map(str::to_string),
                country: str_at(r, "/country").map(str::to_string),
                format: str_at(r, "/media/0/format").map(str::to_string),
            });
        }
    }
    let term = format!("{artist} {album}");
    if let Some(found) = get_json("https://itunes.apple.com/search", &[("term", &term), ("media", "music"), ("entity", "album"), ("limit", "8")]).await {
        for r in found.get("results").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = r.get("collectionId").and_then(Value::as_u64) else { continue };
            out.push(ReleaseCandidate {
                source: "iTunes",
                id: id.to_string(),
                title: str_at(r, "/collectionName").unwrap_or("").to_string(),
                artist: str_at(r, "/artistName").unwrap_or("").to_string(),
                year: year_at(r, "/releaseDate"),
                track_count: u16_at(r, "/trackCount"),
                label: None,
                country: str_at(r, "/country").map(str::to_string),
                format: Some("Digital".into()),
            });
        }
    }
    out.truncate(limit);
    out
}

/// Tag pairs to try: the tags as-is, then "Artist - Title" (and the reverse) split out of a ripped title
/// whose artist tag is only the uploader, e.g. title "Bond - viva!", artist "BONDshineOficial".
fn track_query_candidates(artist: &str, title: &str) -> Vec<(String, String)> {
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
fn acoustid_best_recording(found: &Value) -> Option<String> {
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

fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else {
        None
    }
}

/// Downloads a JPEG/PNG into `dir` (content-addressed, so re-runs reuse the file). Returns the saved path.
pub async fn download_image(url: &str, dir: &Path) -> Option<PathBuf> {
    let bytes = get_bytes(reqwest::Url::parse(url).ok()?, MAX_IMAGE_BYTES).await?;
    save_content_addressed(&bytes, image_ext(&bytes)?, dir)
}

fn save_content_addressed(bytes: &[u8], ext: &str, dir: &Path) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let hash = blake3::hash(bytes).to_hex();
    let path = dir.join(format!("{hash}.{ext}"));
    if !path.exists() {
        // Temp named by content: concurrent writers of the same hash write identical bytes.
        let tmp = dir.join(format!(".{hash}.{}.part", std::process::id()));
        std::fs::write(&tmp, bytes).ok()?;
        std::fs::rename(&tmp, &path).ok()?;
    }
    Some(path)
}

#[derive(Debug, Clone, Default)]
pub struct OnlineArtist {
    pub name: String,
    pub artist_type: Option<String>,
    pub country: Option<String>,
    pub origin: Option<String>,
    pub active_from: Option<String>,
    pub active_until: Option<String>,
    pub members: Vec<String>,
    pub genres: Vec<String>,
    pub official_url: Option<String>,
    pub mb_id: String,
    pub wikidata_id: Option<String>,
    pub wiki_extract: Option<String>,
    pub wiki_url: Option<String>,
    pub image_url: Option<String>,
}

/// MusicBrainz artist (exact name match only, so a common name never pulls in the wrong person),
/// then Wikidata for the portrait and Wikipedia for the summary.
pub async fn lookup_artist(name: &str) -> Option<OnlineArtist> {
    if name.trim().is_empty() {
        return None;
    }
    let q = format!("artist:\"{}\"", mb_term(name));
    let found = get_json("https://musicbrainz.org/ws/2/artist", &[("query", &q), ("fmt", "json"), ("limit", "5")]).await?;
    let best = found
        .get("artists")?
        .as_array()?
        .iter()
        .filter(|a| similarity(str_at(a, "/name").unwrap_or(""), name) == 2)
        .max_by_key(|a| a.get("score").and_then(Value::as_u64).unwrap_or(0))?;
    let id = str_at(best, "/id")?.to_string();
    let detail = get_json(&format!("https://musicbrainz.org/ws/2/artist/{id}"), &[("inc", "url-rels+genres+artist-rels"), ("fmt", "json")]).await;
    let d = detail.as_ref().unwrap_or(best);
    let rels = d.get("relations").and_then(Value::as_array).cloned().unwrap_or_default();
    let rel_url = |kind: &str| rels.iter().find(|r| str_at(r, "/type") == Some(kind)).and_then(|r| str_at(r, "/url/resource")).map(str::to_string);
    let members: Vec<String> = rels
        .iter()
        .filter(|r| str_at(r, "/type") == Some("member of band") && str_at(r, "/direction") == Some("backward"))
        .filter_map(|r| str_at(r, "/artist/name").map(str::to_string))
        .fold(Vec::new(), |mut acc, n| {
            if !acc.contains(&n) {
                acc.push(n);
            }
            acc
        });
    let mut genres: Vec<(u64, String)> = d
        .get("genres")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| Some((g.get("count").and_then(Value::as_u64).unwrap_or(0), str_at(g, "/name")?.to_string())))
        .collect();
    genres.sort_by_key(|g| std::cmp::Reverse(g.0));
    let mut out = OnlineArtist {
        name: str_at(d, "/name").unwrap_or(name).to_string(),
        artist_type: str_at(d, "/type").map(str::to_string),
        country: str_at(d, "/area/name").or_else(|| str_at(d, "/country")).map(str::to_string),
        origin: str_at(d, "/begin-area/name").map(str::to_string),
        active_from: str_at(d, "/life-span/begin").map(str::to_string),
        active_until: str_at(d, "/life-span/end").map(str::to_string),
        members,
        genres: genres.into_iter().take(6).map(|g| g.1).collect(),
        official_url: rel_url("official homepage"),
        mb_id: id,
        ..Default::default()
    };
    let wikidata = rel_url("wikidata").and_then(|u| u.rsplit('/').next().map(str::to_string)).filter(|q| q.starts_with('Q'));
    if let Some(ref qid) = wikidata {
        let ent = get_json(&format!("https://www.wikidata.org/wiki/Special:EntityData/{qid}.json"), &[]).await;
        let e = ent.as_ref().and_then(|v| v.pointer(&format!("/entities/{qid}")));
        if let Some(file) = e.and_then(|e| str_at(e, "/claims/P18/0/mainsnak/datavalue/value")) {
            let mut u = reqwest::Url::parse("https://commons.wikimedia.org/wiki/Special:FilePath/").ok()?;
            u.path_segments_mut().ok()?.pop_if_empty().push(file);
            u.query_pairs_mut().append_pair("width", "1200");
            out.image_url = Some(u.to_string());
        }
        if let Some(title) = e.and_then(|e| str_at(e, "/sitelinks/enwiki/title")) {
            let mut u = reqwest::Url::parse("https://en.wikipedia.org/api/rest_v1/page/summary/").ok()?;
            u.path_segments_mut().ok()?.pop_if_empty().push(title);
            if let Some(sum) = get_bytes(u, MAX_JSON_BYTES).await.and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                && str_at(&sum, "/type") != Some("disambiguation")
            {
                out.wiki_extract = str_at(&sum, "/extract").map(str::to_string);
                out.wiki_url = str_at(&sum, "/content_urls/desktop/page").map(str::to_string);
                if out.image_url.is_none() {
                    out.image_url = str_at(&sum, "/originalimage/source").or_else(|| str_at(&sum, "/thumbnail/source")).map(str::to_string);
                }
            }
        }
    }
    out.wikidata_id = wikidata;
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn plausible_respects_tag_total_partial_albums_and_year() {
        use super::{MatchHints, plausible};
        let partial = MatchHints { local_tracks: 3, tag_total: None, year: None };
        assert!(plausible(Some(12), None, &partial), "3 of 12 files still match the 12-track release");
        assert!(!plausible(Some(2), None, &partial), "a 2-track single cannot hold 3 files");
        let tagged = MatchHints { local_tracks: 3, tag_total: Some(12), year: Some(1959) };
        assert!(plausible(Some(13), Some(1960), &tagged), "±1 bonus track and ±1 year");
        assert!(!plausible(Some(20), Some(1959), &tagged));
        assert!(!plausible(Some(12), Some(1997), &tagged), "a 1997 reissue is not the 1959 release");
        assert!(plausible(None, None, &tagged), "unknown values never reject");
    }

    use super::*;

    #[test]
    fn concurrent_saves_keep_each_file_matching_its_hash() {
        let dir = std::env::temp_dir().join(format!("orbis-ca-{}", std::process::id()));
        let blobs: Vec<Vec<u8>> = (0..16u8).map(|i| vec![i; 64 * 1024]).collect();
        let paths: Vec<PathBuf> = std::thread::scope(|s| {
            let hs: Vec<_> = blobs.iter().map(|b| s.spawn(|| save_content_addressed(b, "jpg", &dir).unwrap())).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for p in &paths {
            let stem = p.file_stem().unwrap().to_str().unwrap();
            assert_eq!(blake3::hash(&std::fs::read(p).unwrap()).to_hex().as_str(), stem);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn acoustid_picks_best_confident_uuid() {
        let good = "b1a9c0e9-d987-4042-ae91-78d6a3267d69";
        let found = serde_json::json!({"status": "ok", "results": [
            {"score": 0.95, "recordings": [{"id": good}]},
            {"score": 0.99, "recordings": [{"id": "../../evil?x=1"}]},
            {"score": 0.97},
            {"score": 0.5, "recordings": [{"id": "c1a9c0e9-d987-4042-ae91-78d6a3267d69"}]},
        ]});
        // Highest score has a non-UUID id -> rejected rather than falling back to a weaker match.
        assert_eq!(acoustid_best_recording(&found), None);
        let found = serde_json::json!({"results": [{"score": 0.95, "recordings": [{"id": good}]}, {"score": 0.4, "recordings": [{"id": good}]}]});
        assert_eq!(acoustid_best_recording(&found).as_deref(), Some(good));
        assert_eq!(acoustid_best_recording(&serde_json::json!({"status": "error"})), None);
    }

    #[test]
    fn mb_relation_credits_maps_roles_and_dedupes() {
        let rels = serde_json::json!([
            {"type": "producer", "artist": {"name": "Teo Macero"}, "attributes": []},
            {"type": "label", "label": {"name": "Columbia"}},
            {"type": "instrument", "artist": {"name": "Bill Evans"}, "attributes": ["guest", "piano"]},
            {"type": "producer", "artist": {"name": "teo macero"}},
            {"type": "vocal", "artist": {"name": "Singer"}, "attributes": []}
        ]);
        let got: Vec<(String, String, Option<String>)> = mb_relation_credits(Some(&rels)).into_iter().map(|c| (c.name, c.role, c.instrument)).collect();
        assert_eq!(
            got,
            vec![
                ("Teo Macero".into(), "producer".into(), None),
                ("Bill Evans".into(), "performer".into(), Some("piano".into())),
                ("Singer".into(), "performer".into(), Some("vocals".into())),
            ]
        );
        assert!(mb_relation_credits(None).is_empty());
    }

    fn tr(title: &str, dur: f64) -> Track {
        Track {
            id: title.into(),
            title: title.into(),
            album: String::new(),
            artist: String::new(),
            genre: String::new(),
            duration: dur,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: std::path::PathBuf::new(),
        }
    }

    fn ot(title: &str, dur: f64) -> OnlineTrack {
        OnlineTrack { title: title.into(), duration_secs: Some(dur), ..Default::default() }
    }

    #[test]
    fn norm_ignores_case_brackets_and_remaster_suffix() {
        assert_eq!(norm("So What (Remastered 2009)"), "sowhat");
        assert_eq!(norm("So What - 2011 Remaster"), "sowhat");
        assert_eq!(norm("Hạ Trắng [Live]"), "hatrang");
        assert_eq!(norm("03 - Tim Em La Cua Anh"), norm("Tìm Em Là Của Anh"));
        assert_eq!(norm("09 - Thu Xa (Song Ca Voi Tuong Van)"), "thuxa");
        assert_eq!(norm("1999 - Remaster"), "1999", "a year is not a track number");
        assert_eq!(norm("1-03 So What"), "sowhat");
        assert_eq!(similarity("Kind of Blue (Legacy Edition)", "kind of blue"), 2);
        assert_eq!(similarity("Blue", "Kind of Blue"), 1);
        assert_eq!(similarity("Fire", "Water"), 0);
    }

    #[test]
    fn tracks_match_by_title_and_fall_back_to_position_and_duration() {
        let local = [tr("so what", 545.0), tr("Track 02", 566.0), tr("Blue in Green", 337.0)];
        let online = [ot("So What", 545.6), ot("Freddie Freeloader", 566.2), ot("Blue in Green", 337.4)];
        assert_eq!(match_tracks(&local, &online), vec![Some(0), Some(1), Some(2)]);
        // Placeholder title with a wrong duration and no position hint stays unmatched.
        let lone = [tr("Track 09", 100.0)];
        assert_eq!(match_tracks(&lone, &online), vec![None]);
    }

    #[test]
    fn ripped_artist_title_is_split_into_query_candidates() {
        let c = super::track_query_candidates("BONDshineOficial", "Bond - viva!");
        assert_eq!(c[1], ("Bond".to_string(), "viva!".to_string()));
        assert_eq!(c[2], ("viva!".to_string(), "Bond".to_string()));
        assert_eq!(super::track_query_candidates("Radiohead", "Karma Police").len(), 1);
    }

    #[test]
    fn only_catalog_hosts_are_reachable() {
        for ok in [
            "https://itunes.apple.com/search",
            "https://is1-ssl.mzstatic.com/a.jpg",
            "https://ia800.us.archive.org/x",
            "https://en.wikipedia.org/api",
            "https://thumb.wikimedia.org/x.jpg",
        ] {
            assert!(url_allowed(&reqwest::Url::parse(ok).unwrap()), "{ok}");
        }
        for bad in ["http://itunes.apple.com/search", "https://evil.com/x", "https://mzstatic.com.evil.com/x", "https://127.0.0.1/"] {
            assert!(!url_allowed(&reqwest::Url::parse(bad).unwrap()), "{bad}");
        }
    }
}

/// Live catalog check: `cargo test -p orbis-mcp live_catalog -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    #[tokio::test]
    #[ignore = "hits iTunes / MusicBrainz / Wikipedia"]
    async fn live_catalog_lookups_return_real_data() {
        let it = lookup_release("Miles Davis", "Kind of Blue", &MatchHints::default()).await.expect("release");
        println!("{} | {} | {:?} | {:?} | {} tracks | cover {:?}", it.source, it.album_title, it.release_date, it.genre, it.tracks.len(), it.cover_url);
        assert!(!it.tracks.is_empty());
        let mb = mb_release("Miles Davis", "Kind of Blue", &MatchHints::default()).await;
        if let Some(mb) = &mb {
            println!(
                "MB {} | {:?} | {:?} | {:?} | {} tracks | isrc0 {:?}",
                mb.album_title,
                mb.label,
                mb.catalog_number,
                mb.barcode,
                mb.tracks.len(),
                mb.tracks.first().and_then(|t| t.isrc.clone())
            );
        } else {
            println!("MB release: none (server busy?)");
        }
        let (t, r) = lookup_track("Radiohead", "Karma Police").await.expect("track");
        println!("track {} #{:?} on {} ({:?})", t.title, t.track_number, r.album_title, r.release_date);
        let a = lookup_artist("Radiohead").await.expect("artist");
        println!(
            "artist {} {:?} {:?} from {:?} members {:?} img {:?} wiki {:?}",
            a.name,
            a.artist_type,
            a.active_from,
            a.origin,
            a.members,
            a.image_url,
            a.wiki_extract.as_deref().map(|s| &s[..s.len().min(80)])
        );
        assert!(a.image_url.is_some() && a.wiki_extract.is_some());
        let dir = std::env::temp_dir().join(format!("orbis-live-{}", std::process::id()));
        let img = download_image(a.image_url.as_deref().unwrap(), &dir).await;
        println!("downloaded {img:?}");
        assert!(img.is_some());
        if let Some(url) = mb.and_then(|m| m.cover_url) {
            println!("caa cover {:?}", download_image(&url, &dir).await);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
