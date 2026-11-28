use anyhow::{Result, anyhow};
use orbis_types::{Credit, CreditRole};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MB_USER_AGENT: &str = "OrbisMusic/0.1.0 (https://orbis.audio)";

static MB_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
/// Next free request slot shared by every call, so concurrent/consecutive fetches stay at 1 req/s.
static MB_NEXT_SLOT: Mutex<Option<Instant>> = Mutex::new(None);
const MB_INTERVAL: Duration = Duration::from_millis(1_050);

fn mb_client() -> Result<&'static reqwest::Client> {
    if let Some(c) = MB_CLIENT.get() {
        return Ok(c);
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let built = reqwest::Client::builder().user_agent(MB_USER_AGENT).timeout(Duration::from_secs(10)).build()?;
    Ok(MB_CLIENT.get_or_init(|| built))
}

async fn mb_get(url: &str, query: &[(&str, &str)]) -> Result<Value> {
    let wait = {
        let mut next = MB_NEXT_SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let slot = next.map_or(now, |t| t.max(now));
        *next = Some(slot + MB_INTERVAL);
        slot - now
    };
    tokio::time::sleep(wait).await;
    Ok(mb_client()?.get(url).query(query).send().await?.error_for_status()?.json().await?)
}

/// Politely queries MusicBrainz WS/2 (1 req/sec) for album release & recording artist-relations (Producer, Engineer, Mastering, Composer, Conductor, Soloist, Label).
/// `track_ids` must be in album order: recording-level credits are mapped to tracks by position.
pub async fn fetch_album_credits_mb(artist: &str, album: &str, track_ids: &[String]) -> Result<Vec<Credit>> {
    let artist = artist.trim();
    let album = album.trim();
    if artist.is_empty() || album.is_empty() || track_ids.is_empty() {
        return Ok(Vec::new());
    }
    let q = format!(
        "artist:\"{}\" AND release:\"{}\"",
        artist.replace('"', " "),
        album.replace('"', " ")
    );
    let search_json = mb_get("https://musicbrainz.org/ws/2/release/", &[("query", q.as_str()), ("fmt", "json"), ("limit", "1")]).await?;

    let Some(mbid) = search_json
        .get("releases")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|r| r.get("id"))
        .and_then(Value::as_str)
    else {
        return Err(anyhow!("No MusicBrainz release found for '{album}'"));
    };

    let rel_url = format!("https://musicbrainz.org/ws/2/release/{mbid}");
    let detail_json = mb_get(&rel_url, &[("inc", "artist-rels+recording-level-rels+labels"), ("fmt", "json")]).await?;
    Ok(credits_from_release(&detail_json, track_ids))
}

/// Release-level labels/relations go to every track; recording relations only to the track at the same position.
pub fn credits_from_release(release: &Value, track_ids: &[String]) -> Vec<Credit> {
    let mut seen = HashSet::<(String, &'static str)>::new();
    let mut release_people = Vec::new();
    if let Some(labels) = release.get("label-info").and_then(Value::as_array) {
        for li in labels {
            if let Some(name) = li.get("label").and_then(|l| l.get("name")).and_then(Value::as_str) {
                push_unique(&mut seen, &mut release_people, name, CreditRole::Label);
            }
        }
    }
    collect_relations(release.get("relations"), &mut seen, &mut release_people);
    release_people.truncate(32);

    let mut out = Vec::new();
    let credit = |tid: &String, (person, role): &(String, CreditRole)| Credit { track_id: tid.clone(), person: person.clone(), role: *role };
    for tid in track_ids {
        out.extend(release_people.iter().map(|p| credit(tid, p)));
    }
    let recordings = release
        .get("media")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|m| m.get("tracks").and_then(Value::as_array).into_iter().flatten())
        .map(|tr| tr.get("recording").and_then(|r| r.get("relations")));
    for (tid, rels) in track_ids.iter().zip(recordings) {
        let mut track_seen = seen.clone();
        let mut people = Vec::new();
        collect_relations(rels, &mut track_seen, &mut people);
        people.truncate(32);
        out.extend(people.iter().map(|p| credit(tid, p)));
    }
    out
}

fn collect_relations(rels: Option<&Value>, seen: &mut HashSet<(String, &'static str)>, out: &mut Vec<(String, CreditRole)>) {
    let Some(arr) = rels.and_then(Value::as_array) else { return };
    for rel in arr {
        let Some(kind) = rel.get("type").and_then(Value::as_str) else { continue };
        let Some(name) = rel.get("artist").and_then(|a| a.get("name")).and_then(Value::as_str) else { continue };
        let role = match kind.to_ascii_lowercase().as_str() {
            "producer" | "co-producer" | "executive producer" => CreditRole::Producer,
            "mastering" => CreditRole::Mastering,
            "engineer" | "mix" | "recording" | "sound" | "balance" => CreditRole::Engineer,
            "composer" | "writer" | "arranger" => CreditRole::Composer,
            "conductor" => CreditRole::Conductor,
            "vocal" | "instrument" | "performer" => CreditRole::Soloist,
            _ => continue,
        };
        push_unique(seen, out, name, role);
    }
}

fn push_unique(seen: &mut HashSet<(String, &'static str)>, out: &mut Vec<(String, CreditRole)>, raw: &str, role: CreditRole) {
    let clean = raw.trim();
    if !clean.is_empty() && clean.len() <= 96 && seen.insert((clean.to_ascii_lowercase(), role.as_str())) {
        out.push((clean.to_string(), role));
    }
}

#[cfg(test)]
mod tests {
    use super::credits_from_release;
    use orbis_types::CreditRole;
    use serde_json::json;

    #[test]
    fn release_credits_go_to_all_tracks_and_recording_credits_only_to_their_track() {
        let sample = json!({
            "label-info": [{ "label": { "name": "Columbia" } }],
            "relations": [
                { "type": "producer", "artist": { "name": "Teo Macero" } },
                { "type": "mastering", "artist": { "name": "Mark Wilder" } }
            ],
            "media": [
                { "tracks": [{ "recording": { "relations": [
                    { "type": "engineer", "artist": { "name": "Fred Plaut" } },
                    { "type": "producer", "artist": { "name": "Teo Macero" } }
                ] } }] },
                { "tracks": [{ "recording": { "relations": [
                    { "type": "instrument", "artist": { "name": "Bill Evans" } }
                ] } }] }
            ]
        });
        let ids = vec!["t1".to_string(), "t2".to_string()];
        let credits = credits_from_release(&sample, &ids);
        let has = |tid: &str, person: &str, role: CreditRole| credits.iter().any(|c| c.track_id == tid && c.person == person && c.role == role);
        for tid in ["t1", "t2"] {
            assert!(has(tid, "Columbia", CreditRole::Label));
            assert!(has(tid, "Teo Macero", CreditRole::Producer));
            assert!(has(tid, "Mark Wilder", CreditRole::Mastering));
        }
        assert!(has("t1", "Fred Plaut", CreditRole::Engineer));
        assert!(!has("t2", "Fred Plaut", CreditRole::Engineer));
        assert!(has("t2", "Bill Evans", CreditRole::Soloist));
        assert!(!has("t1", "Bill Evans", CreditRole::Soloist));
        assert_eq!(credits.len(), 3 * 2 + 2, "duplicate producer on t1 must be deduped");
    }
}
