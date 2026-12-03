//! A track-list question a page asks the catalog: which tracks, in which order.

use serde::{Deserialize, Serialize};

/// The tracks table sort columns, in the order the UI offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum QuerySort {
    Index,
    Title,
    Duration,
    #[default]
    Artist,
    Album,
    Format,
    Genre,
    Rating,
    Plays,
}

/// Filters are ANDed; column queries are already trimmed and lowercased.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LibraryQuery {
    pub liked_only: bool,
    /// "#" is newest-liked first (the Favorites table).
    pub liked_order: bool,
    pub artist_key: Option<String>,
    pub album_key: Option<String>,
    pub local_only: bool,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    pub min_rating: u8,
    pub title_q: String,
    pub artist_q: String,
    pub album_q: String,
    /// Matches the title, artist, album or genre (the Search page's local tracks).
    pub any_q: String,
    /// Only this playlist's tracks (its mirror in `playlist_items`); "#" is its slot order and a track in it twice is two rows.
    pub playlist: Option<String>,
    pub sort: QuerySort,
    pub asc: bool,
}

impl Default for LibraryQuery {
    fn default() -> Self {
        Self {
            liked_only: false,
            liked_order: false,
            artist_key: None,
            album_key: None,
            local_only: false,
            focus_format: None,
            focus_genre: None,
            min_rating: 0,
            title_q: String::new(),
            artist_q: String::new(),
            album_q: String::new(),
            any_q: String::new(),
            playlist: None,
            sort: QuerySort::Artist,
            asc: true,
        }
    }
}

/// The grids that group tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GroupKind {
    Album,
    Artist,
    Genre,
}

/// One card of a grid: its key, the name shown, its size and the track whose cover leads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupRow {
    pub key: String,
    pub name: String,
    pub track_count: u64,
    pub album_count: u64,
    pub lead_id: String,
}

/// Rows one page of a listing holds.
pub const PAGE_ROWS: u64 = 256;

/// One open listing on a catalog reader; ids are never reused.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct ListingId(pub u64);

/// An opened listing: its id, its row count and the catalog generation both were read at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ListingInfo {
    pub id: ListingId,
    pub total: u64,
    pub generation: u64,
}

/// What a listing pages through: the tracks answering a query, or a grid's cards.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Listing {
    Tracks(LibraryQuery),
    Groups(GroupKind),
    /// The artist grid with its filter and sort.
    Artists(crate::artist_view::ArtistQuery),
    /// The Composers grid: one card per composer (`track_composers`).
    Composers(crate::classical_view::ClassicalQuery),
    /// The Compositions list: one row per work or normalised title (`track_works`).
    Compositions(crate::classical_view::ClassicalQuery),
    /// The genre grid, sorted and scoped as the Genres page offers.
    Genres(GenreCards),
    /// The albums of the liked tracks whose title, artist, album or genre contains the text, newest-liked first.
    LikedAlbums(String),
    /// The Albums grid: one lead track per album edition (`album_key`), filtered and sorted as the page offers.
    Albums(AlbumQuery),
}

/// The Albums grid's orders; labels are the page's i18n keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AlbumSort {
    #[default]
    ByAdded,
    ByRelease,
    ByArtist,
    ByTitle,
    ByTracks,
    ByFormat,
    ByRating,
}

impl AlbumSort {
    pub fn next(self) -> Self {
        match self {
            Self::ByArtist => Self::ByTitle,
            Self::ByTitle => Self::ByTracks,
            Self::ByTracks => Self::ByFormat,
            Self::ByFormat => Self::ByRating,
            Self::ByRating => Self::ByAdded,
            Self::ByAdded => Self::ByRelease,
            Self::ByRelease => Self::ByArtist,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByArtist => "albums.sort_artist",
            Self::ByTitle => "albums.sort_title",
            Self::ByTracks => "albums.sort_tracks",
            Self::ByFormat => "albums.sort_format",
            Self::ByRating => "albums.sort_rating",
            Self::ByAdded => "albums.sort_added",
            Self::ByRelease => "albums.sort_release",
        }
    }
}

/// Which album cards, in which order: albums with a liked track only, and a text the lead track's album, artist,
/// genre or format contains (matched trimmed and lowercased).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct AlbumQuery {
    pub fav_only: bool,
    pub query: String,
    pub sort: AlbumSort,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    pub min_rating: u8,
}

/// The 27 canonical genres the Genres page can list although the library holds none of their tracks.
pub const CANONICAL_GENRES: [&str; 27] = [
    "Electronic",
    "Classical",
    "Blues",
    "Jazz",
    "Pop / Rock",
    "Hip-Hop / Rap",
    "Latin",
    "International",
    "Soundtrack",
    "Ambient",
    "Avant-Garde",
    "Folk",
    "Country",
    "R&B / Soul",
    "Reggae",
    "New Age",
    "Minimal",
    "Metal",
    "Indie / Alternative",
    "Dance / House",
    "Funk / Disco",
    "Vocal",
    "Lo-Fi / Chill",
    "Punk",
    "Holiday",
    "Comedy / Spoken",
    "Children's",
];

/// Which genre cards, in which order. Most albums first (then most tracks, then name), or by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GenreCards {
    pub by_albums: bool,
    /// Also the canonical genres the library holds no tracks of, with no tracks and no albums.
    pub include_all: bool,
}
