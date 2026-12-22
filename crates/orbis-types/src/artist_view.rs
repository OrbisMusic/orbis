//! What the Artists page asks the catalog: the grid's filter and sort, and one artist's page.

use crate::Track;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The Artists grid sorts, in the order the sort button cycles them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ArtistSort {
    #[default]
    ByName,
    ByAlbums,
    ByTracks,
    ByFormat,
    ByRating,
}

/// The artists the grid lists: `fav_only` keeps artists with a liked track; `filter` matches (case-insensitively)
/// an artist's key, resolved genres or album names.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ArtistQuery {
    pub fav_only: bool,
    pub filter: String,
    pub sort: ArtistSort,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    pub min_rating: u8,
}

/// One album edition of an artist: its key, the track whose cover stands for it, and its track ids.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtistAlbum {
    pub key: String,
    pub lead: Track,
    pub ids: Arc<[String]>,
}

/// An artist's page: what the hero, the actions and the discography show. The tracks table is a listing of its own.
/// shortcut: holds the ids of every track of the one artist shown (twice, with the albums'), bounded by that artist; give
/// Play, Shuffle and Remove a query instead when an artist reaches 100k tracks.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtistDetail {
    pub name: String,
    pub track_count: u64,
    pub album_count: u64,
    pub total_secs: f64,
    pub any_liked: bool,
    /// Resolved genres in order of first appearance, one per spelling.
    pub genres: Vec<String>,
    /// The first track with a cover, else the first.
    pub lead: Track,
    pub albums: Vec<ArtistAlbum>,
    /// Every track id of the artist in library order: Play, Shuffle and Remove act on them.
    pub ids: Arc<[String]>,
}
