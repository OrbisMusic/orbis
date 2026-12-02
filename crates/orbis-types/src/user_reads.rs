//! Reads the user-list pages (favorites, playlists, smart playlists, listen later, bookmarks) ask the catalog readers
//! besides their paged rows: what a set of tracks adds up to, ids of a few sets at once, and smart rules in SQL.

use crate::library_query::LibraryQuery;
use crate::queries::Reply;
use crate::{RuleField, SmartRules, Track};

/// What a header shows of a set of tracks (a query's answer): sizes, the first artists and the leading covers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetSummary {
    pub count: u64,
    pub secs: f64,
    pub lossless: u64,
    /// Tracks that are DSD, 24-bit or above 48 kHz.
    pub hires: u64,
    /// Distinct albums.
    pub albums: u64,
    /// The first four distinct non-empty artists in the set's order.
    pub artists: Vec<String>,
    /// The first four tracks of distinct albums in the set's order (a mosaic).
    pub covers: Vec<Track>,
    /// The first track with a cover, else the first track.
    pub lead: Option<Track>,
}

/// One source of a list of ids: a track by id, or every track a query answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IdSource {
    Id(String),
    Query(LibraryQuery),
}

pub enum UserRead {
    Summary(LibraryQuery, Reply<SetSummary>),
    /// The ids of each source in order, a track once (its first place), those not in the library left out.
    Ids(Vec<IdSource>, Reply<Vec<String>>),
    /// The tracks matching `rules`, sorted and limited as the rules say. `last` is `(track id, last played unix)`.
    SmartIds {
        rules: SmartRules,
        last: Vec<(String, u64)>,
        now: u64,
        reply: Reply<Vec<String>>,
    },
    /// How many tracks match the rule tree, whatever the sort and limit.
    SmartCount {
        rules: SmartRules,
        last: Vec<(String, u64)>,
        now: u64,
        reply: Reply<u64>,
    },
    /// Up to `n` values of the field the user listens to most (plays, likes x3, stars), best first.
    TopValues(RuleField, usize, Reply<Vec<String>>),
}
