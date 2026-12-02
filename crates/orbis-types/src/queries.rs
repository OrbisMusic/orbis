//! Reads served by the catalog reader threads of `orbis-db` (`orbis_db::start_readers`).

use crate::library_query::{GroupRow, Listing, ListingId, ListingInfo};
use crate::{TagFacts, Track, UserTag};
use std::collections::HashMap;

/// Where an answer goes; `None` when the read failed. A request whose reply is closed is skipped.
pub type Reply<T> = async_channel::Sender<Option<T>>;

pub enum QueryRequest {
    Open(Listing, Reply<ListingInfo>),
    TrackPage(ListingId, u64, Reply<Vec<String>>),
    GroupPage(ListingId, u64, Reply<Vec<GroupRow>>),
    /// Catalog rows of these ids, in their order.
    Rows(Vec<String>, Reply<Vec<Track>>),
    /// One track's waveform and whether it is the analysed one.
    Waveform(String, Reply<Option<(Vec<u8>, bool)>>),
    ClassicalGraph(Reply<ClassicalGraphIndex>),
    UserTags(Reply<Vec<UserTag>>),
    TagFacts(Vec<String>, Reply<HashMap<String, TagFacts>>),
    LibraryFacets(Reply<LibraryFacets>),
}

/// The whole visible library's size and the Tracks page's Focus chips.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryFacets {
    pub total: u64,
    /// `(FORMAT, tracks)` by format name.
    pub formats: Vec<(String, u64)>,
    /// The 10 largest resolved genres: most tracks first, then by name.
    pub genres: Vec<(String, u64)>,
}

impl QueryRequest {
    /// Listing requests share their connection's anchors, so one reader serves them all.
    pub fn is_listing(&self) -> bool {
        matches!(self, Self::Open(..) | Self::TrackPage(..) | Self::GroupPage(..))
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
