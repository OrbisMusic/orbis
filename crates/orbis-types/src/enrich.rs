//! The background metadata queue (`enrich_jobs` in `orbis-db`), as its worker sees it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EnrichKind {
    /// Keyed by the tags' `Track::cluster_key`: an album, or a track without one.
    Album,
    /// Keyed by `catalog_keys::artist_key` of the tags' artist.
    Artist,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnrichJob {
    pub kind: EnrichKind,
    pub id: String,
    /// An artist's name and genre as tagged; empty for albums.
    pub name: String,
    pub genre: String,
    /// When the job was claimable from: settling it does nothing once it was queued anew.
    pub due: i64,
    pub tries: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EnrichOutcome {
    Done,
    /// Every source answered and none knows it.
    NoMatch,
    /// A source could not answer.
    Failed,
    /// The library no longer has it.
    Gone,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnrichCounts {
    pub finished: u64,
    /// Waiting for their first answer, or to be tried again after a failure.
    pub left: u64,
}
