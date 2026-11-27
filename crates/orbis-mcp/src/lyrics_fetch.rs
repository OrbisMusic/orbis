use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibRecord {
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    duration: Option<f64>,
}

/// Queries the public zero-key LRCLIB database for synced LRC (or plain) lyrics.
/// Prefers exact `/api/get` lookup and falls back to `/api/search` matched by closest duration.
pub async fn fetch_lrclib_lyrics(
    artist: &str,
    title: &str,
    album: &str,
    duration_sec: f64,
) -> Option<(String, String)> {
    let clean_title = title.trim();
    let clean_artist = artist.trim();
    if clean_title.is_empty() {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .user_agent("Orbis-Music/0.1 (https://orbis.music)")
        .build()
        .ok()?;

    // 1. Exact lookup via /api/get
    let mut get_params = vec![
        ("track_name", clean_title.to_string()),
        ("artist_name", clean_artist.to_string()),
    ];
    if !album.trim().is_empty() {
        get_params.push(("album_name", album.trim().to_string()));
    }
    if duration_sec.is_finite() && duration_sec > 1.0 {
        get_params.push(("duration", format!("{}", duration_sec.round() as u64)));
    }
    if let Ok(resp) = client.get("https://lrclib.net/api/get").query(&get_params).send().await
        && resp.status().is_success()
        && let Ok(rec) = resp.json::<LrclibRecord>().await
        && let Some(found) = extract_record_lyrics(&rec)
    {
        return Some(found);
    }

    // 2. Fuzzy search fallback via /api/search
    let mut search_params = vec![("track_name", clean_title.to_string())];
    if !clean_artist.is_empty() {
        search_params.push(("artist_name", clean_artist.to_string()));
    }
    if let Ok(resp) = client.get("https://lrclib.net/api/search").query(&search_params).send().await
        && resp.status().is_success()
        && let Ok(mut records) = resp.json::<Vec<LrclibRecord>>().await
    {
        records.sort_by(|a, b| {
            let a_sync = a.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
            let b_sync = b.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
            b_sync.cmp(&a_sync).then_with(|| {
                let da = a.duration.map(|d| (d - duration_sec).abs()).unwrap_or(9999.0);
                let db = b.duration.map(|d| (d - duration_sec).abs()).unwrap_or(9999.0);
                da.total_cmp(&db)
            })
        });
        for rec in &records {
            if let Some(found) = extract_record_lyrics(rec) {
                return Some(found);
            }
        }
    }

    None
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
