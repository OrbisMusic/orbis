use crate::ai_engine::read_response_bounded;
use serde::Deserialize;
use std::sync::LazyLock;
use std::time::Duration;

const MAX_SEARCH_DURATION_DIFF_SEC: f64 = 15.0;

static LRCLIB_CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    crate::ai_http::ensure_tls_provider();
    reqwest::Client::builder().timeout(Duration::from_secs(3)).redirect(reqwest::redirect::Policy::none()).user_agent(orbis_catalog::USER_AGENT).build().ok()
});
/// LRCLIB lookups in flight at once, over every album being enriched.
static LRCLIB_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
const MAX_LRCLIB_RESPONSE_BYTES: usize = 256 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibRecord {
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    duration: Option<f64>,
}

/// Sends one request; no answer, 429 and 5xx count as a failure, not as "no lyrics".
async fn ask(req: reqwest::RequestBuilder) -> Option<reqwest::Response> {
    let resp = req.send().await.ok();
    if resp.as_ref().is_none_or(|r| r.status().is_server_error() || r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS) {
        crate::metadata_online::note_failure();
    }
    resp
}

/// Queries the public zero-key LRCLIB database for synced LRC (or plain) lyrics.
/// Prefers exact `/api/get` lookup and falls back to `/api/search` guarded by artist & duration tolerance.
pub async fn fetch_lrclib_lyrics(artist: &str, title: &str, album: &str, duration_sec: f64) -> Option<(String, String)> {
    let clean_title = title.trim();
    let clean_artist = artist.trim();
    if clean_title.is_empty() {
        return None;
    }
    let client = LRCLIB_CLIENT.as_ref()?;
    let _slot = LRCLIB_SLOTS.acquire().await.ok()?;

    // 1. Exact lookup via /api/get
    let mut get_params = vec![("track_name", clean_title.to_string()), ("artist_name", clean_artist.to_string())];
    if !album.trim().is_empty() {
        get_params.push(("album_name", album.trim().to_string()));
    }
    if duration_sec.is_finite() && duration_sec > 1.0 {
        get_params.push(("duration", format!("{}", duration_sec.round() as u64)));
    }
    if let Some(resp) = ask(client.get("https://lrclib.net/api/get").query(&get_params)).await
        && resp.status().is_success()
        && let Ok(body) = read_response_bounded(resp, MAX_LRCLIB_RESPONSE_BYTES).await
        && let Ok(rec) = serde_json::from_str::<LrclibRecord>(&body)
        && let Some(found) = extract_record_lyrics(&rec)
    {
        return Some(found);
    }

    // 2. Fuzzy search fallback via /api/search with artist + duration sanity checks
    let mut search_params = vec![("track_name", clean_title.to_string())];
    if !clean_artist.is_empty() {
        search_params.push(("artist_name", clean_artist.to_string()));
    }
    if let Some(resp) = ask(client.get("https://lrclib.net/api/search").query(&search_params)).await
        && resp.status().is_success()
        && let Ok(body) = read_response_bounded(resp, MAX_LRCLIB_RESPONSE_BYTES).await
    {
        return select_lrclib_search_lyrics(&body, clean_artist, duration_sec);
    }

    None
}

/// Parses and filters LRCLIB `/api/search` JSON results, preferring synced LRC within `15s` of track duration.
pub fn select_lrclib_search_lyrics(raw_json: &str, artist: &str, duration_sec: f64) -> Option<(String, String)> {
    let mut records: Vec<LrclibRecord> = serde_json::from_str(raw_json).ok()?;
    let norm_artist = norm_token(artist);
    records.retain(|rec| {
        if rec.instrumental {
            return false;
        }
        if duration_sec.is_finite() && duration_sec > 5.0 {
            match rec.duration {
                Some(d) if (d - duration_sec).abs() <= MAX_SEARCH_DURATION_DIFF_SEC => {}
                _ => return false,
            }
        }
        if !norm_artist.is_empty() {
            let rec_art = rec.artist_name.as_deref().map(norm_token).unwrap_or_default();
            if rec_art.is_empty() || (!rec_art.contains(&norm_artist) && !norm_artist.contains(&rec_art)) {
                return false;
            }
        }
        true
    });
    records.sort_by(|a, b| {
        let a_sync = a.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
        let b_sync = b.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
        b_sync.cmp(&a_sync).then_with(|| {
            let da = a.duration.map(|d| (d - duration_sec).abs()).unwrap_or(9999.0);
            let db = b.duration.map(|d| (d - duration_sec).abs()).unwrap_or(9999.0);
            da.total_cmp(&db)
        })
    });
    records.iter().find_map(extract_record_lyrics)
}

fn norm_token(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn extract_record_lyrics(rec: &LrclibRecord) -> Option<(String, String)> {
    if rec.instrumental {
        return None;
    }
    if let Some(synced) = rec.synced_lyrics.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some((synced.to_string(), "LRCLIB Synced".into()));
    }
    if let Some(plain) = rec.plain_lyrics.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some((plain.to_string(), "LRCLIB Plain".into()));
    }
    None
}
