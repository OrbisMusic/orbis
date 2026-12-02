use super::http::get_json;
use super::text::{itunes_big_artwork, mb_credit_name, mb_relation_credits, mb_term, similarity, str_at, u16_at, year_at};
use super::{MatchHints, OnlineRelease, OnlineTrack, ReleaseCandidate, plausible};
use serde_json::Value;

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

pub(super) async fn mb_release(artist: &str, album: &str, hints: &MatchHints) -> Option<OnlineRelease> {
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
