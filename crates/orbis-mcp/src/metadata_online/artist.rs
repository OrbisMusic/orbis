use super::OnlineArtist;
use super::http::{MAX_JSON_BYTES, get_bytes, get_json};
use super::text::{mb_term, similarity, str_at};
use serde_json::Value;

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
