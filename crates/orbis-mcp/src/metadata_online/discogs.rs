use super::http::discogs_get_json;
use super::text::str_at;
use super::{OnlineRelease, OnlineTrack, ReleaseCandidate};
use orbis_types::{CreditRole, MetadataCredit};
use serde_json::Value;

pub async fn discogs_candidates(
    artist: &str,
    album: &str,
    title: Option<&str>,
    barcode: Option<&str>,
    limit: usize,
    token: Option<&str>,
) -> Vec<ReleaseCandidate> {
    let cap = limit.clamp(1, 25).to_string();
    let mut params: Vec<(&str, String)> = vec![("type", "release".into()), ("per_page", cap)];
    if let Some(bc) = barcode.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(("barcode", bc.into()));
    } else {
        if !artist.trim().is_empty() {
            params.push(("artist", artist.trim().into()));
        }
        if !album.trim().is_empty() {
            params.push(("release_title", album.trim().into()));
        }
        if let Some(tr) = title.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("track", tr.into()));
        }
    }
    let refs: Vec<(&str, &str)> = params.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let Some(val) = discogs_get_json("https://api.discogs.com/database/search", &refs, token).await else {
        return Vec::new();
    };
    let Some(results) = val.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|r| {
            let id = r.get("id").and_then(Value::as_u64)?.to_string();
            let raw_title = str_at(r, "/title")?.trim();
            let (cand_artist, cand_title) = match raw_title.split_once(" - ") {
                Some((a, t)) => (strip_discogs_num(a.trim()), t.trim().to_string()),
                None => (artist.trim().to_string(), raw_title.to_string()),
            };
            let year = r.get("year").and_then(|y| y.as_u64().or_else(|| y.as_str().and_then(|s| s.parse().ok()))).and_then(|n| u16::try_from(n).ok());
            Some(ReleaseCandidate {
                source: "Discogs",
                id,
                title: cand_title,
                artist: cand_artist,
                year,
                track_count: None,
                label: str_at(r, "/label/0").map(str::to_string),
                country: str_at(r, "/country").map(str::to_string),
                format: str_at(r, "/format/0").map(str::to_string),
            })
        })
        .collect()
}

pub async fn discogs_release_by_id(id: &str, token: Option<&str>) -> Option<OnlineRelease> {
    let num_id = id.trim().parse::<u64>().ok()?;
    let url = format!("https://api.discogs.com/releases/{num_id}");
    let d = discogs_get_json(&url, &[], token).await?;
    let album_title = str_at(&d, "/title")?.trim().to_string();
    let artist = join_discogs_artists(d.get("artists").and_then(Value::as_array));
    let release_date = d
        .get("released")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| d.get("year").and_then(Value::as_u64).filter(|&y| y > 0).map(|y| y.to_string()));
    let genre = str_at(&d, "/genres/0").or_else(|| str_at(&d, "/styles/0")).map(str::to_string);
    let label = str_at(&d, "/labels/0/name").map(strip_discogs_num);
    let catalog_number = str_at(&d, "/labels/0/catno").filter(|s| !s.eq_ignore_ascii_case("none")).map(str::to_string);
    let barcode = d
        .get("identifiers")
        .and_then(Value::as_array)
        .and_then(|arr| arr.iter().find(|it| str_at(it, "/type").is_some_and(|t| t.eq_ignore_ascii_case("Barcode"))))
        .and_then(|it| str_at(it, "/value"))
        .map(str::to_string);
    let cover_url = pick_discogs_image(d.get("images").and_then(Value::as_array));
    let credits = parse_discogs_credits(d.get("extraartists").and_then(Value::as_array));
    let (tracks, max_disc) = parse_discogs_tracklist(d.get("tracklist").and_then(Value::as_array));

    Some(OnlineRelease {
        source: "Discogs",
        album_title,
        artist,
        release_date,
        genre,
        label,
        country: str_at(&d, "/country").map(str::to_string),
        catalog_number,
        barcode,
        release_type: str_at(&d, "/formats/0/name").map(str::to_string),
        total_tracks: u16::try_from(tracks.len()).ok().filter(|&n| n > 0),
        total_discs: (max_disc > 0).then_some(max_disc),
        cover_url,
        tracks,
        credits,
        ..Default::default()
    })
}

fn strip_discogs_num(s: &str) -> String {
    let trimmed = s.trim();
    if let Some(open) = trimmed.rfind(" (")
        && let Some(inner) = trimmed[open + 2..].strip_suffix(')')
        && inner.chars().all(|c| c.is_ascii_digit())
    {
        return trimmed[..open].trim().to_string();
    }
    trimmed.to_string()
}

fn join_discogs_artists(arr: Option<&Vec<Value>>) -> String {
    let Some(items) = arr else { return String::new() };
    items.iter().filter_map(|a| str_at(a, "/name").map(strip_discogs_num)).collect::<Vec<_>>().join(", ")
}

fn pick_discogs_image(arr: Option<&Vec<Value>>) -> Option<String> {
    let items = arr?;
    items
        .iter()
        .find(|i| str_at(i, "/type") == Some("primary"))
        .or_else(|| items.first())
        .and_then(|i| str_at(i, "/uri"))
        .map(str::to_string)
}

fn parse_discogs_credits(arr: Option<&Vec<Value>>) -> Vec<MetadataCredit> {
    let Some(items) = arr else { return Vec::new() };
    items
        .iter()
        .filter_map(|c| {
            let person = str_at(c, "/name").map(strip_discogs_num)?;
            let role_str = str_at(c, "/role").unwrap_or("");
            let role = match role_str.to_lowercase().as_str() {
                s if s.contains("producer") => CreditRole::Producer,
                s if s.contains("conductor") => CreditRole::Conductor,
                s if s.contains("master") => CreditRole::Mastering,
                s if s.contains("engineer") || s.contains("mixed") || s.contains("recorded") => CreditRole::Engineer,
                s if s.contains("composer") || s.contains("written") => CreditRole::Composer,
                s if s.contains("arrang") => CreditRole::Arranger,
                _ => CreditRole::Performer,
            };
            Some(MetadataCredit { person, role })
        })
        .collect()
}

fn parse_discogs_tracklist(arr: Option<&Vec<Value>>) -> (Vec<OnlineTrack>, u16) {
    let Some(items) = arr else { return (Vec::new(), 0) };
    let (mut tracks, mut seq, mut max_disc) = (Vec::new(), 0_u16, 1_u16);
    for t in items {
        if str_at(t, "/type_") == Some("heading") {
            continue;
        }
        let Some(title) = str_at(t, "/title").map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        seq += 1;
        let (disc, trk) = parse_discogs_pos(str_at(t, "/position").unwrap_or(""), seq);
        max_disc = max_disc.max(disc.unwrap_or(1));
        tracks.push(OnlineTrack {
            title: title.to_string(),
            track_number: Some(trk),
            disc_number: disc,
            duration_secs: str_at(t, "/duration").and_then(parse_mm_ss),
            isrc: None,
            credits: parse_discogs_credits(t.get("extraartists").and_then(Value::as_array)),
        });
    }
    (tracks, max_disc)
}

fn parse_discogs_pos(pos: &str, fallback_seq: u16) -> (Option<u16>, u16) {
    let clean = pos.trim();
    if let Some((d, n)) = clean.split_once(['-', '.'])
        && let (Ok(dn), Ok(tn)) = (d.trim().parse::<u16>(), n.trim().parse::<u16>())
    {
        return (Some(dn), tn);
    }
    if let Ok(tn) = clean.parse::<u16>() {
        return (None, tn);
    }
    (None, fallback_seq)
}

fn parse_mm_ss(raw: &str) -> Option<f64> {
    let (m, s) = raw.trim().split_once(':')?;
    let mins: f64 = m.trim().parse().ok()?;
    let secs: f64 = s.trim().parse().ok()?;
    Some(mins * 60.0 + secs)
}
