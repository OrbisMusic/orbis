use super::{now_unix, run_json_llm};
use crate::Error;
use crate::ai_engine::DetectedCli;
use crate::metadata_online::{download_image, lookup_artist};
use crate::metadata_parse::clean_json_slice;
use orbis_types::{AiEngineConfig, ArtistMetadata};
use serde_json::Value;
use std::path::Path;

/// What the library knows about an artist, used to ground the AI profile.
pub struct ArtistContext<'a> {
    pub artist_key: &'a str,
    pub name: &'a str,
    pub genres: &'a [String],
    pub albums: &'a [String],
    pub track_titles: &'a [String],
}

/// Artist dossier: AI profile and verified facts + portrait fetched in parallel. The AI is told the
/// verified facts are coming separately, so it must not guess dates, places or members.
pub async fn generate_artist_metadata(cfg: &AiEngineConfig, clis: &[DetectedCli], ctx: &ArtistContext<'_>, media_dir: &Path) -> crate::Result<ArtistMetadata> {
    let system = "You are an expert music journalist and audiophile musicologist. Return ONLY one valid JSON object in English with no prose outside JSON. Answer directly from your knowledge without calling any external tools, web search, file reads, or MCP servers. Library tags often hold an uploader or channel name (\"XyzOfficial\", \"Xyz VEVO\", \"XyzTV\") instead of the real artist: use the name, albums and track titles to recognise who it really is, and write the whole profile about that artist. Never invent biography facts: if you cannot recognise the artist, say so plainly in \"biography\", describe only what the library data shows, and leave the factual lists empty.";
    let albums = ctx.albums.iter().take(30).cloned().collect::<Vec<_>>().join("; ");
    let titles = ctx.track_titles.iter().take(40).cloned().collect::<Vec<_>>().join("; ");
    let prompt = format!(
        "Artist: {}\nGenres in library: {}\nAlbums in library: {albums}\nTracks in library: {titles}\n\nIn \"identified_name\" give the artist's official name as you recognise it (e.g. \"Bond\" for \"BONDshineOficial\"), or null if unsure. If it is a group, list each member in \"lineup\" (role such as \"Lead vocals\", instrument or null).\n\nReturn STRICT JSON:\n{{\"identified_name\":\"...\",\"artist_type\":\"Person|Group|Orchestra|Choir|Other\",\"lineup\":[{{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}}],\"tagline\":\"One evocative sentence.\",\"biography\":\"2-3 paragraphs separated by \\n\\n.\",\"musical_signature\":\"2-3 sentences on sound, production and performance style.\",\"genres\":[\"...\"],\"eras\":[{{\"period\":\"1959-1964\",\"title\":\"...\",\"summary\":\"1-2 sentences.\"}}],\"key_influences\":[\"...\"],\"influenced\":[\"...\"],\"essential_albums\":[\"...\"],\"signature_tracks\":[\"...\"],\"similar_artists\":[\"...\"],\"fun_facts\":[\"...\"],\"listening_notes\":\"2-3 sentences: which recordings/masterings to seek out and what to listen for on a revealing system.\"}}",
        ctx.name,
        ctx.genres.join(", "),
    );
    let (llm, online) = tokio::join!(run_json_llm(cfg, clis, system, &prompt), online_artist(ctx.name, media_dir));
    let identified = match &llm {
        Some((_, Ok(raw))) => ai_identified_name(raw),
        _ => None,
    };
    // Raw tag missed the catalog: retry with the name the AI recognised. Only a catalog hit renames the artist.
    let online = match (online, identified) {
        (None, Some(name)) if !name.eq_ignore_ascii_case(ctx.name) => online_artist(&name, media_dir).await,
        (found, _) => found,
    };
    let mut meta = match llm {
        Some((backend, Ok(raw))) => {
            let mut m = crate::metadata_parse::parse_artist_metadata_json(&raw).map_err(|source| Error::ParseMetadata {
                what: "artist",
                backend: backend.clone(),
                source,
            })?;
            // Drop schema placeholders the model may echo back.
            m.lineup.retain(|c| !c.name.trim().is_empty() && c.name != "...");
            if m.artist_type.as_deref().is_some_and(|t| t.contains('|') || t.trim().is_empty()) {
                m.artist_type = None;
            }
            m.generated_by = backend;
            m
        }
        Some((backend, Err(err))) if online.is_none() => return Err(Error::Backend { backend, source: Box::new(err) }),
        _ if online.is_some() => ArtistMetadata { generated_by: "Online catalog".into(), ..Default::default() },
        _ => return Err(Error::NoArtistData),
    };
    (meta.artist_key, meta.name, meta.updated_at_unix) = (ctx.artist_key.to_string(), ctx.name.to_string(), now_unix());
    if meta.genres.is_empty() {
        meta.genres = ctx.genres.to_vec();
    }
    if let Some((a, img)) = online {
        apply_online_artist(&mut meta, a, img);
    }
    Ok(meta)
}

pub(super) fn apply_online_artist(meta: &mut ArtistMetadata, a: crate::metadata_online::OnlineArtist, img: Option<std::path::PathBuf>) {
    meta.canonical_name = Some(a.name);
    meta.artist_type = a.artist_type;
    meta.country = a.country;
    meta.origin = a.origin;
    meta.active_from = a.active_from;
    meta.active_until = a.active_until;
    if !a.members.is_empty() {
        meta.members = a.members;
    }
    meta.online_genres = a.genres;
    meta.official_url = a.official_url;
    meta.musicbrainz_id = Some(a.mb_id);
    meta.wikidata_id = a.wikidata_id;
    meta.wiki_extract = a.wiki_extract;
    meta.wiki_url = a.wiki_url;
    meta.image_credit = img.as_ref().map(|_| "Wikimedia Commons".to_string());
    meta.image_path = img.map(|p| p.to_string_lossy().into_owned());
    meta.online_source = Some("MusicBrainz · Wikidata · Wikipedia".into());
}

/// Verified catalog artist plus a downloaded portrait.
pub(super) async fn online_artist(name: &str, media_dir: &Path) -> Option<(crate::metadata_online::OnlineArtist, Option<std::path::PathBuf>)> {
    let a = lookup_artist(name).await?;
    let img = match a.image_url.as_deref() {
        Some(url) => download_image(url, &orbis_types::OrbisPaths::from_root(media_dir).artists).await,
        None => None,
    };
    Some((a, img))
}

/// The artist's official name as the AI recognised it ("Bond" for "BONDshineOficial").
pub(super) fn ai_identified_name(raw: &str) -> Option<String> {
    let v: Value = serde_json::from_str(clean_json_slice(raw)).ok()?;
    v.get("identified_name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && *s != "...").map(str::to_string)
}
