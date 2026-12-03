//! Fast online-only metadata enrichment (iTunes, MusicBrainz, Cover Art Archive, Wikidata, AcoustID, LRCLIB)
//! without invoking any LLM, designed for concurrent background execution during library scans.

use super::album::assemble_tracks;
use super::artist::{apply_online_artist, online_artist};
use super::identity::identify_release;
use super::merge::{apply_release, apply_tag_facts, catalog_credits};
use super::{AlbumIdentity, AlbumMetadataBundle, now_unix};
use crate::Error;
use crate::lyrics_fetch::fetch_lrclib_lyrics;
use crate::metadata_online::download_image;
use crate::metadata_parse::fallback_album_metadata;
use futures_util::future::join_all;
use orbis_types::{AlbumMetadata, ArtistMetadata, Track, TrackMetadata};
use std::collections::HashMap;
use std::path::Path;

async fn fetch_lyrics_batch(tracks: &[Track], local_lyrics: &HashMap<String, (String, String)>) -> HashMap<String, (String, String)> {
    join_all(tracks.iter().map(|tr| async move {
        match local_lyrics.get(&tr.id) {
            Some(found) => (tr.id.clone(), Some(found.clone())),
            None => (tr.id.clone(), fetch_lrclib_lyrics(&tr.artist, &tr.title, &tr.album, tr.duration).await),
        }
    }))
    .await
    .into_iter()
    .filter_map(|(id, v)| v.map(|x| (id, x)))
    .collect()
}

/// Enriches an album and its tracks from free online catalogs + LRCLIB without calling an LLM.
/// Returns `Ok(None)` when neither catalog match nor any online lyrics are found.
pub async fn enrich_album_online(
    cluster_key: &str,
    tracks: &[Track],
    tracks_needing_lyrics: &[Track],
    local_lyrics: &HashMap<String, (String, String)>,
    media_dir: &Path,
    ident: &AlbumIdentity,
) -> crate::Result<Option<AlbumMetadataBundle>> {
    let Some(lead) = tracks.first() else {
        return Err(Error::NoAlbumTracks);
    };
    let lyrics_fut = fetch_lyrics_batch(tracks_needing_lyrics, local_lyrics);
    let online_fut = async {
        let Some((rel, conf)) = identify_release(tracks, ident).await? else { return Ok(None) };
        let cover = match rel.cover_url.as_deref() {
            Some(url) => download_image(url, &orbis_types::OrbisPaths::from_root(media_dir).covers).await,
            None => None,
        };
        Ok::<_, Error>(Some((rel, cover, conf)))
    };
    let (lyrics_map, online) = tokio::join!(lyrics_fut, online_fut);
    let online = online?;
    if online.is_none() && lyrics_map.is_empty() {
        return Ok(None);
    }

    let ts = now_unix();
    let backend = if online.is_some() { "Online catalog" } else { "Local + LRCLIB" };
    let mut album = fallback_album_metadata(tracks);
    album.generated_by = backend.to_string();
    (album.cluster_key, album.album_title, album.artist, album.updated_at_unix) = (cluster_key.to_string(), lead.album.clone(), lead.artist.clone(), ts);
    album.pinned_release.clone_from(&ident.pinned);
    if let Some((rel, cover, conf)) = &online {
        album.match_confidence = Some(*conf);
        apply_release(&mut album, rel, cover.as_deref(), tracks);
    }
    apply_tag_facts(&mut album, &ident.facts);
    if album.genres.is_empty() && !lead.genre.trim().is_empty() {
        album.genres.push(lead.genre.clone());
        album.field_sources.insert("genres".into(), "tags".into());
    }
    let out_tracks = assemble_tracks(&album, Vec::new(), tracks_needing_lyrics, lyrics_map, backend, ts);
    let credits = online.as_ref().map(|(rel, ..)| catalog_credits(rel, tracks)).unwrap_or_default();
    Ok(Some(AlbumMetadataBundle { album, tracks: out_tracks, credits }))
}

/// Fetches only LRCLIB/local lyrics for newly scanned tracks of an album that already has online metadata.
pub async fn enrich_missing_tracks_lyrics(
    album: &AlbumMetadata,
    tracks_needing_lyrics: &[Track],
    local_lyrics: &HashMap<String, (String, String)>,
) -> Vec<TrackMetadata> {
    if tracks_needing_lyrics.is_empty() {
        return Vec::new();
    }
    let lyrics_map = fetch_lyrics_batch(tracks_needing_lyrics, local_lyrics).await;
    if lyrics_map.is_empty() {
        return Vec::new();
    }
    assemble_tracks(album, Vec::new(), tracks_needing_lyrics, lyrics_map, "Local + LRCLIB", now_unix())
}

/// Enriches an artist from MusicBrainz/Wikidata/Wikimedia Commons without calling an LLM.
pub async fn enrich_artist_online(artist_key: &str, name: &str, genres: &[String], media_dir: &Path) -> Option<ArtistMetadata> {
    if name.trim().is_empty() {
        return None;
    }
    let (a, img) = online_artist(name, media_dir).await?;
    let mut meta = ArtistMetadata {
        artist_key: artist_key.to_string(),
        name: name.to_string(),
        generated_by: "Online catalog".into(),
        genres: genres.to_vec(),
        updated_at_unix: now_unix(),
        ..Default::default()
    };
    apply_online_artist(&mut meta, a, img);
    Some(meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn enrich_album_online_errors_on_empty_tracks() {
        let res = enrich_album_online("k", &[], &[], &HashMap::new(), Path::new("/tmp"), &AlbumIdentity::default()).await;
        assert!(matches!(res, Err(Error::NoAlbumTracks)));
    }

    #[tokio::test]
    async fn enrich_artist_online_skips_blank_name() {
        assert!(enrich_artist_online("k", "   ", &[], Path::new("/tmp")).await.is_none());
    }
}
