//! What answers a mod's `library()`: one page of the catalog at a time, read by the catalog's reader threads.

use crate::shell_actions::track_json;
use orbis_shell::LibraryReader;
use orbis_types::artist_view::{ArtistQuery, ArtistSort};
use orbis_types::catalog_keys::artist_key;
use orbis_types::library_query::{AlbumQuery, AlbumSort, LibraryQuery, Listing, ListingInfo, PAGE_ROWS, QuerySort};
use orbis_types::{QueryHandle, QueryRequest, Track};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

const DEFAULT_LIMIT: u64 = 100;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Of {
    #[default]
    Tracks,
    Albums,
    Artists,
}

/// The query as the mod wrote it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Ask {
    of: Of,
    query: Option<String>,
    genre: Option<String>,
    /// An album's or artist's `key`; for an artist its name will do.
    album: Option<String>,
    artist: Option<String>,
    playlist: Option<String>,
    liked: Option<bool>,
    sort: Option<String>,
    desc: Option<bool>,
    offset: Option<u64>,
    limit: Option<u64>,
}

/// The listing opened last: a mod pages through one at a time.
type Held = Arc<Mutex<Option<(Listing, ListingInfo)>>>;

pub(crate) fn reader(queries: QueryHandle) -> LibraryReader {
    let held = Held::default();
    LibraryReader::new(move |query| read(queries.clone(), Arc::clone(&held), query))
}

async fn read(queries: QueryHandle, held: Held, query: Value) -> Result<Value, String> {
    let ask: Ask = serde_json::from_value(query).map_err(|e| format!("library: {e}"))?;
    let listing = listing(&ask)?;
    let (offset, limit) = (ask.offset.unwrap_or(0), ask.limit.unwrap_or(DEFAULT_LIMIT).min(PAGE_ROWS));
    let open = held.lock().unwrap_or_else(PoisonError::into_inner).clone().filter(|(l, _)| *l == listing).map(|(_, info)| info);
    // A listing closes when the library changes or the pages open others, even between opening and reading it.
    for info in [open, None, None] {
        let info = match info {
            Some(info) => info,
            None => {
                let Some(info) = queries.ask(|r| QueryRequest::Open(listing.clone(), r)).await else { continue };
                *held.lock().unwrap_or_else(PoisonError::into_inner) = Some((listing.clone(), info));
                info
            }
        };
        if let Some(rows) = rows(&queries, &ask, info, offset, limit).await {
            return Ok(json!({ "total": info.total, "rows": rows }));
        }
    }
    Err("library: it could not be read".into())
}

fn listing(ask: &Ask) -> Result<Listing, String> {
    let text = |v: &Option<String>| v.as_deref().unwrap_or_default().trim().to_lowercase();
    let sort = text(&ask.sort);
    let unknown = || format!("library: cannot sort by {sort:?}");
    let genre = ask.genre.clone().filter(|g| !g.trim().is_empty());
    let liked = ask.liked.unwrap_or(false);
    Ok(match ask.of {
        Of::Tracks => Listing::Tracks(LibraryQuery {
            liked_only: liked,
            artist_key: ask.artist.as_deref().map(artist_key),
            album_key: ask.album.clone(),
            focus_genre: genre,
            any_q: text(&ask.query),
            playlist: ask.playlist.clone(),
            sort: match sort.as_str() {
                // An album, an artist and a playlist have an order of their own.
                "" if ask.album.is_some() || ask.artist.is_some() || ask.playlist.is_some() => QuerySort::Index,
                "" | "artist" => QuerySort::Artist,
                "index" => QuerySort::Index,
                "title" => QuerySort::Title,
                "duration" => QuerySort::Duration,
                "album" => QuerySort::Album,
                "format" => QuerySort::Format,
                "genre" => QuerySort::Genre,
                "rating" => QuerySort::Rating,
                "plays" => QuerySort::Plays,
                _ => return Err(unknown()),
            },
            asc: !ask.desc.unwrap_or(false),
            ..LibraryQuery::default()
        }),
        Of::Albums => Listing::Albums(AlbumQuery {
            fav_only: liked,
            query: text(if ask.query.is_some() { &ask.query } else { &ask.artist }),
            sort: match sort.as_str() {
                "" | "added" => AlbumSort::ByAdded,
                "release" => AlbumSort::ByRelease,
                "artist" => AlbumSort::ByArtist,
                "title" => AlbumSort::ByTitle,
                "tracks" => AlbumSort::ByTracks,
                "format" => AlbumSort::ByFormat,
                "rating" => AlbumSort::ByRating,
                _ => return Err(unknown()),
            },
            focus_genre: genre,
            ..AlbumQuery::default()
        }),
        Of::Artists => Listing::Artists(ArtistQuery {
            fav_only: liked,
            filter: text(&ask.query),
            sort: match sort.as_str() {
                "" | "name" => ArtistSort::ByName,
                "albums" => ArtistSort::ByAlbums,
                "tracks" => ArtistSort::ByTracks,
                "format" => ArtistSort::ByFormat,
                "rating" => ArtistSort::ByRating,
                _ => return Err(unknown()),
            },
            focus_genre: genre,
            ..ArtistQuery::default()
        }),
    })
}

/// Rows `offset..offset + limit` of the open listing `info`; `None` when it has closed.
async fn rows(queries: &QueryHandle, ask: &Ask, info: ListingInfo, offset: u64, limit: u64) -> Option<Vec<Value>> {
    let end = offset.saturating_add(limit).min(info.total);
    if offset >= end {
        return Some(Vec::new());
    }
    let pages = offset / PAGE_ROWS..=(end - 1) / PAGE_ROWS;
    let (skip, take) = ((offset % PAGE_ROWS) as usize, (end - offset) as usize);
    if ask.of == Of::Tracks {
        let mut ids: Vec<String> = Vec::new();
        for page in pages {
            if ask.playlist.is_some() {
                ids.extend(queries.ask(|r| QueryRequest::SlotPage(info.id, page, r)).await?.into_iter().map(|(_, id)| id));
            } else {
                ids.extend(queries.ask(|r| QueryRequest::TrackPage(info.id, page, r)).await?);
            }
        }
        let ids: Vec<String> = ids.into_iter().skip(skip).take(take).collect();
        let tracks = tracks(queries, ids.clone()).await?;
        return Some(ids.iter().filter_map(|id| tracks.get(id)).map(track_json).collect());
    }
    let mut groups = Vec::new();
    for page in pages {
        groups.extend(queries.ask(|r| QueryRequest::GroupPage(info.id, page, r)).await?);
    }
    let groups: Vec<_> = groups.into_iter().skip(skip).take(take).collect();
    if ask.of == Of::Artists {
        let row = |g: &orbis_types::library_query::GroupRow| json!({ "key": g.key, "name": g.name, "tracks": g.track_count, "albums": g.album_count, "leadId": g.lead_id });
        return Some(groups.iter().map(row).collect());
    }
    let leads = tracks(queries, groups.iter().map(|g| g.lead_id.clone()).collect()).await?;
    let row = |g: &orbis_types::library_query::GroupRow| {
        let lead = leads.get(&g.lead_id)?;
        Some(json!({ "key": lead.cluster_key(), "title": g.name, "artist": lead.artist, "tracks": g.track_count, "leadId": g.lead_id }))
    };
    Some(groups.iter().filter_map(row).collect())
}

async fn tracks(queries: &QueryHandle, ids: Vec<String>) -> Option<HashMap<String, Track>> {
    if ids.is_empty() {
        return Some(HashMap::new());
    }
    Some(queries.ask(|r| QueryRequest::Rows(ids, r)).await?.into_iter().map(|t| (t.id.clone(), t)).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn of(query: Value) -> Result<Listing, String> {
        listing(&serde_json::from_value(query).unwrap())
    }

    #[test]
    fn a_query_names_a_listing() {
        let Ok(Listing::Tracks(q)) = of(json!({ "query": " Blue ", "liked": true, "sort": "title", "desc": true, "genre": null })) else { panic!() };
        assert_eq!((q.any_q.as_str(), q.liked_only, q.sort, q.asc, q.focus_genre), ("blue", true, QuerySort::Title, false, None));
        let Ok(Listing::Tracks(q)) = of(json!({ "artist": "Miles Davis" })) else { panic!() };
        assert_eq!((q.artist_key.as_deref(), q.sort), (Some("miles davis"), QuerySort::Index));
        assert!(matches!(of(json!({ "of": "albums", "sort": "release" })), Ok(Listing::Albums(q)) if q.sort == AlbumSort::ByRelease));
        assert!(matches!(of(json!({ "of": "artists" })), Ok(Listing::Artists(_))));
        assert!(of(json!({ "sort": "mood" })).is_err());
    }
}
