use crate::artist_view::{ArtistQuery, ArtistSort};
use crate::library_query::{AlbumQuery, AlbumSort};
use serde::{Deserialize, Serialize};

pub const ALPHA_BUCKETS: [char; 27] =
    ['#', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z'];

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlphaTarget {
    Albums(AlbumQuery),
    Artists(ArtistQuery),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlphaIndex {
    pub offsets: [Option<u64>; 27],
}

pub fn alpha_bucket(name: &str) -> usize {
    match name.trim_start().as_bytes().first().copied() {
        Some(b @ b'A'..=b'Z') => usize::from(b - b'A') + 1,
        Some(b @ b'a'..=b'z') => usize::from(b - b'a') + 1,
        _ => 0,
    }
}

impl AlphaTarget {
    pub fn is_alpha(&self) -> bool {
        match self {
            Self::Albums(q) => matches!(q.sort, AlbumSort::ByTitle | AlbumSort::ByArtist),
            Self::Artists(q) => q.sort == ArtistSort::ByName,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_bucket_maps_ascii_and_hashes_non_ascii_or_symbols() {
        assert_eq!(ALPHA_BUCKETS[0], '#');
        assert_eq!(ALPHA_BUCKETS[1], 'A');
        assert_eq!(ALPHA_BUCKETS[26], 'Z');
        assert_eq!(alpha_bucket("Astral"), 1);
        assert_eq!(alpha_bucket("  b.l. underwood"), 2);
        assert_eq!(alpha_bucket("Zebra"), 26);
        assert_eq!(alpha_bucket("2001"), 0);
        assert_eq!(alpha_bucket("#1 Hits"), 0);
        assert_eq!(alpha_bucket(""), 0);
        assert_eq!(alpha_bucket("   "), 0);
        assert_eq!(alpha_bucket("Đen Vâu"), 0);
    }

    #[test]
    fn alpha_target_checks_eligible_sorts() {
        assert!(AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByTitle, ..Default::default() }).is_alpha());
        assert!(AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByArtist, ..Default::default() }).is_alpha());
        assert!(!AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByAdded, ..Default::default() }).is_alpha());
        assert!(AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByName, ..Default::default() }).is_alpha());
        assert!(!AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByAlbums, ..Default::default() }).is_alpha());
    }
}
