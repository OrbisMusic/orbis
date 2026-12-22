//! Reads served by the catalog reader threads of `orbis-db` (`orbis_db::start_readers`), and the local work `orbis-control`
//! serves in front of them (`local_work`).

use crate::enrich::{EnrichCounts, EnrichJob, EnrichKind};
use crate::library_query::{GroupRow, Listing, ListingId, ListingInfo};
use crate::{TagFacts, Track, UserTag};
use std::collections::HashMap;

/// Where an answer goes; `None` when the read failed. A request whose reply is closed is skipped.
pub type Reply<T> = async_channel::Sender<Option<T>>;

pub enum QueryRequest {
    Open(Listing, Reply<ListingInfo>),
    TrackPage(ListingId, u64, Reply<Vec<String>>),
    GroupPage(ListingId, u64, Reply<Vec<GroupRow>>),
    /// A Compositions listing's page.
    WorkPage(ListingId, u64, Reply<Vec<crate::classical_view::WorkRow>>),
    /// A playlist listing's page as `(slot, track id)`: the slot is the row's place in the playlist.
    SlotPage(ListingId, u64, Reply<Vec<(u64, String)>>),
    /// A user-list page's read (`user_reads`).
    User(crate::user_reads::UserRead),
    /// Catalog rows of these ids, in their order.
    Rows(Vec<String>, Reply<Vec<Track>>),
    /// One track's waveform and whether it is the analysed one.
    Waveform(String, Reply<Option<(Vec<u8>, bool)>>),
    ClassicalGraph(Reply<ClassicalGraphIndex>),
    UserTags(Reply<Vec<UserTag>>),
    TagFacts(Vec<String>, Reply<HashMap<String, TagFacts>>),
    LibraryFacets(Reply<LibraryFacets>),
    /// The mixes' candidates: these recently played ids, then one page of each user-state listing.
    MixCandidates(Vec<String>, Reply<Vec<crate::home_view::MixCandidate>>),
    /// The Home modules' facts: history track ids (one per play) and how many top artists to read.
    HomeFacts(Vec<String>, usize, Reply<crate::home_view::HomeFacts>),
    /// One artist's page by artist key; `None` when the library has no such artist.
    ArtistDetail(String, Reply<Option<crate::artist_view::ArtistDetail>>),
    /// Of these artist keys, the ones the library has.
    ArtistsPresent(Vec<String>, Reply<Vec<String>>),
    /// How many artists the library has, whatever the grid filters.
    ArtistTotal(Reply<u64>),
    /// The genre page's hero and leading albums: the genre's name and how many album cards to read.
    GenreFacts(String, usize, Reply<GenreFacts>),
    /// The tracks of one composer or work (its key) that the page's query keeps, in library order: the open group's page.
    ClassicalGroup(crate::classical_view::ClassicalKind, crate::classical_view::ClassicalQuery, String, Reply<crate::classical_view::ClassicalGroupRows>),
    /// The Search page's local section besides its listing: the lowercased query and the index's track hits.
    SearchSection(String, Vec<String>, Reply<SearchSection>),
    /// The profiles of these tracks (`TrackMetadata`, measurements laid over); tracks without one are absent.
    TrackMeta(Vec<String>, Reply<HashMap<String, crate::TrackMetadata>>),
    /// The album and artist profiles saved under these keys; keys without one are absent.
    AlbumMeta(Vec<String>, Reply<HashMap<String, crate::AlbumMetadata>>),
    ArtistMeta(Vec<String>, Reply<HashMap<String, crate::ArtistMetadata>>),
    /// The BPM and key the analyzer measured for one track; `None` when it measured neither.
    Measured(String, Reply<Option<(Option<f32>, Option<String>)>>),
    /// The release year most of these tracks share (the later one on a tie); `None` when none has one.
    MostCommonYear(Vec<String>, Reply<u16>),
    /// Up to this many due background lookups, the given ones first.
    EnrichJobs(Vec<(EnrichKind, String)>, usize, Reply<Vec<EnrichJob>>),
    /// The tracks of one album lookup by its key, as tagged.
    EnrichTracks(String, Reply<Vec<Track>>),
    EnrichCounts(Reply<EnrichCounts>),
    /// Lyrics beside or inside one audio file, as `(text, source label)`; served by `orbis-control`.
    LocalLyrics(std::path::PathBuf, Reply<(String, String)>),
    /// Served by `orbis-control`.
    Spectrogram(crate::local_work::SpectrogramJob),
    /// Served by `orbis-control`.
    LiveRadio(crate::local_work::LiveRadioJob),
    /// Multi-track tag inspection served by `orbis-control` (SQLite + bounded file reads at utility QoS).
    InspectTags(crate::InspectTagsRequest, Reply<crate::TagInspectionSummary>),
    /// Embedded artwork `(bytes, mime)` of one audio file, served by `orbis-control`.
    ReadTrackCover(std::path::PathBuf, Reply<(Vec<u8>, String)>),
    /// Most recent persistent tag undo transaction, if any.
    RecentTagUndo(Reply<Option<crate::TagUndoSummary>>),
    /// Saved + built-in Mp3tag Action Groups.
    TagActionGroups(Reply<Vec<crate::ActionGroup>>),
    /// First item row offset per `#`, `A–Z` bucket for an alphabetical Albums or Artists listing.
    AlphaIndex(crate::alpha::AlphaTarget, Reply<crate::alpha::AlphaIndex>),
}

/// The Search page's local matches are the index's track hits, then the tracks the text matches (`any_q`) in
/// library order; this is what the section shows of them besides that listing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchSection {
    /// The hits the library shows, in hit order, each once.
    pub hits: Vec<Track>,
    /// How many of `hits` the text matches too (the listing has them already).
    pub hits_in_listing: u64,
    /// The first 6 albums by first appearance among the matches.
    pub albums: Vec<SearchAlbum>,
    /// The first 8 artists the text matches, by first appearance, each once ignoring case.
    pub artists: Vec<String>,
}

/// One album among the Search page's matches.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchAlbum {
    pub key: String,
    /// The album's first match.
    pub lead: Track,
    /// The album's matches, in match order.
    pub track_ids: std::sync::Arc<[String]>,
}

/// The whole visible library's size and the Tracks page's Focus chips.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryFacets {
    pub total: u64,
    /// `(FORMAT, tracks)` by format name.
    pub formats: Vec<(String, u64)>,
    /// The 10 largest resolved genres: most tracks first, then by name.
    pub genres: Vec<(String, u64)>,
    /// Album editions (the Albums grid's size, whatever it filters).
    pub albums: u64,
}

/// What a genre page shows besides its tracks table: the genre's size, its cover and its first albums.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GenreFacts {
    pub tracks: u64,
    pub albums: u64,
    /// The first track in library order, where Play starts when shuffle is on.
    pub first_id: Option<String>,
    /// The first cover among the genre's tracks, in library order.
    pub cover: Option<std::path::PathBuf>,
    /// The first albums by first appearance.
    pub cards: Vec<GenreAlbum>,
}

/// One album among a genre's tracks.
#[derive(Debug, Clone, PartialEq)]
pub struct GenreAlbum {
    pub key: String,
    /// The album's first track with a cover, else its first.
    pub lead: Track,
    /// The album's tracks within the genre, in library order.
    pub track_ids: std::sync::Arc<[String]>,
}

impl QueryRequest {
    /// Listing requests share their connection's anchors, so one reader serves them all.
    pub fn is_listing(&self) -> bool {
        matches!(self, Self::Open(..) | Self::TrackPage(..) | Self::GroupPage(..) | Self::WorkPage(..) | Self::SlotPage(..))
    }
}

/// Sends reads to the reader threads; cheap to clone.
#[derive(Clone)]
pub struct QueryHandle(pub async_channel::Sender<QueryRequest>);

impl QueryHandle {
    /// Sends `build(reply)` and waits for the answer; `None` when the readers are gone or the read failed.
    pub async fn ask<T>(&self, build: impl FnOnce(Reply<T>) -> QueryRequest) -> Option<T> {
        let (tx, rx) = async_channel::bounded(1);
        self.0.send(build(tx)).await.ok()?;
        rx.recv().await.ok().flatten()
    }
}

/// Cached SQLite classical metadata (`credits` composer roles and `works`/`movements` relations).
#[derive(Debug, Clone, Default)]
pub struct ClassicalGraphIndex {
    /// `track_id` -> deduplicated composer names from `credits` (`role = 'composer'`).
    pub composers_by_track: HashMap<String, Vec<String>>,
    /// `track_id` -> `(work_id, work_title, work_composer)` from `works` + `movements`.
    pub work_by_track: HashMap<String, (String, String, String)>,
    /// `track_id` -> who performs it: conductor, then orchestra, soloist, performer credits.
    pub performers_by_track: HashMap<String, Vec<String>>,
    /// `track_id` -> release/recording year, for tracks that belong to a work.
    pub year_by_track: HashMap<String, u16>,
    /// `track_id` -> its movement number within the work, for playing movements in order.
    pub movement_idx_by_track: HashMap<String, u32>,
    /// `work_id` -> catalogue number from the tags ("BWV 1007", "K. 550", "Op. 125"), when tagged.
    pub catalog_by_work: HashMap<String, String>,
}
