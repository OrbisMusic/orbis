use anyhow::{Result, anyhow};
use orbis_types::{Credit, CreditRole};
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

const MB_USER_AGENT: &str = "OrbisMusic/0.1.0 (https://orbis.audio)";

/// Politely queries MusicBrainz WS/2 (1 req/sec) for album release & recording artist-relations (Producer, Engineer, Mastering, Composer, Conductor, Soloist, Label).
pub async fn fetch_album_credits_mb(artist: &str, album: &str, track_ids: &[String]) -> Result<Vec<Credit>> {
    let artist = artist.trim();
    let album = album.trim();
    if artist.is_empty() || album.is_empty() || track_ids.is_empty() {
        return Ok(Vec::new());
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .user_agent(MB_USER_AGENT)
        .timeout(Duration::from_secs(10))
        .build()?;

    let q = format!(
        "artist:\"{}\" AND release:\"{}\"",
        artist.replace('"', " "),
        album.replace('"', " ")
    );
    let search_json: Value = client
        .get("https://musicbrainz.org/ws/2/release/")
        .query(&[("query", q.as_str()), ("fmt", "json"), ("limit", "1")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let Some(mbid) = search_json
        .get("releases")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|r| r.get("id"))
        .and_then(Value::as_str)
    else {
        return Err(anyhow!("No MusicBrainz release found for '{album}'"));
    };

    // Respect MusicBrainz 1 request / second rate limit.
    tokio::time::sleep(Duration::from_millis(1_050)).await;

    let rel_url = format!("https://musicbrainz.org/ws/2/release/{mbid}");
    let detail_json: Value = client
        .get(&rel_url)
        .query(&[("inc", "artist-rels+recording-level-rels+labels"), ("fmt", "json")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let people = extract_mb_people(&detail_json);
    let mut out = Vec::new();
    for (person, role) in people {
        for tid in track_ids {
            out.push(Credit { track_id: tid.clone(), person: person.clone(), role });
        }
    }
    Ok(out)
}

pub fn extract_mb_people(release: &Value) -> Vec<(String, CreditRole)> {
    let mut seen = HashSet::<(String, &'static str)>::new();
    let mut out = Vec::new();

    if let Some(labels) = release.get("label-info").and_then(Value::as_array) {
        for li in labels {
            if let Some(name) = li.get("label").and_then(|l| l.get("name")).and_then(Value::as_str) {
                push_unique(&mut seen, &mut out, name, CreditRole::Label);
            }
        }
    }

    collect_relations(release.get("relations"), &mut seen, &mut out);
    if let Some(media) = release.get("media").and_then(Value::as_array) {
        for medium in media {
            if let Some(tracks) = medium.get("tracks").and_then(Value::as_array) {
                for tr in tracks {
                    if let Some(rec) = tr.get("recording") {
                        collect_relations(rec.get("relations"), &mut seen, &mut out);
                    }
                }
            }
        }
    }
    out.truncate(32);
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
    use super::extract_mb_people;
    use orbis_types::CreditRole;
    use serde_json::json;

    #[test]
    fn extracts_deduplicated_roles_and_labels_from_musicbrainz_release() {
        let sample = json!({
            "label-info": [{ "label": { "name": "Columbia" } }],
            "relations": [
                { "type": "producer", "artist": { "name": "Teo Macero" } },
                { "type": "mastering", "artist": { "name": "Mark Wilder" } }
            ],
            "media": [{
                "tracks": [{
                    "recording": {
                        "relations": [
                            { "type": "engineer", "artist": { "name": "Fred Plaut" } },
                            { "type": "instrument", "artist": { "name": "Bill Evans" } },
                            { "type": "producer", "artist": { "name": "Teo Macero" } }
                        ]
                    }
                }]
            }]
        });
        let people = extract_mb_people(&sample);
        assert_eq!(people.len(), 5);
        assert!(people.contains(&("Columbia".into(), CreditRole::Label)));
        assert!(people.contains(&("Teo Macero".into(), CreditRole::Producer)));
        assert!(people.contains(&("Mark Wilder".into(), CreditRole::Mastering)));
        assert!(people.contains(&("Fred Plaut".into(), CreditRole::Engineer)));
        assert!(people.contains(&("Bill Evans".into(), CreditRole::Soloist)));
    }
}
