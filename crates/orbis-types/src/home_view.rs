//! What Home and its mixes read of the catalog: bounded, whatever the library's size.

use crate::Track;
use crate::library_query::GroupRow;

/// A track the mixes may pick, with what they rank on besides its tags.
#[derive(Debug, Clone, PartialEq)]
pub struct MixCandidate {
    pub track: Track,
    /// Catalog row: a larger row was added later ("Release Radar").
    pub row: i64,
    pub year: Option<u16>,
    /// The analyser's measured tempo.
    pub bpm: Option<f32>,
}

/// The whole visible library as the Home modules show it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HomeFacts {
    pub tracks: u64,
    pub albums: u64,
    pub artists: u64,
    pub seconds: f64,
    /// Lossless tracks above 48 kHz or 16 bits.
    pub hires: u64,
    /// `(card, plays)`: most plays in the history sent first, then most tracks, then first in library order.
    pub top_artists: Vec<(GroupRow, u64)>,
}
