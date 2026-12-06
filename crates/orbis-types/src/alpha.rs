use crate::artist_view::{ArtistQuery, ArtistSort};
use crate::library_query::{AlbumQuery, AlbumSort, LibraryQuery, QuerySort};
use serde::{Deserialize, Serialize};

pub const ALPHA_BUCKETS: [char; 27] =
    ['#', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z'];

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlphaTarget {
    Albums(AlbumQuery),
    Artists(ArtistQuery),
    Tracks(LibraryQuery),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlphaIndex {
    pub offsets: [Option<u64>; 27],
}

/// Maps `name` to `#` (`0`, sorting before `'a'`) or `A..Z` (`1..=26`); returns `None` for chars sorting after `'z'`.
pub fn alpha_bucket(name: &str) -> Option<usize> {
    match name.trim_start().chars().next() {
        None => Some(0),
        Some(c @ 'A'..='Z') => Some((c as usize - 'A' as usize) + 1),
        Some(c @ 'a'..='z') => Some((c as usize - 'a' as usize) + 1),
        Some(c) if c.is_ascii() && c.to_ascii_lowercase() < 'a' => Some(0),
        Some(_) => None,
    }
}

pub fn bucket_at_slot(slot: usize, asc: bool) -> usize {
    let slot = slot.min(26);
    if asc { slot } else { 26 - slot }
}

impl AlphaTarget {
    pub fn is_alpha(&self) -> bool {
        match self {
            Self::Albums(q) => matches!(q.sort, AlbumSort::ByTitle | AlbumSort::ByArtist),
            Self::Artists(q) => q.sort == ArtistSort::ByName,
            Self::Tracks(q) => matches!(q.sort, QuerySort::Title | QuerySort::Artist | QuerySort::Album | QuerySort::Genre | QuerySort::Format),
        }
    }

    pub fn is_asc(&self) -> bool {
        match self {
            Self::Tracks(q) => q.asc,
            Self::Albums(_) | Self::Artists(_) => true,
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
        assert_eq!(alpha_bucket("Astral"), Some(1));
        assert_eq!(alpha_bucket("  b.l. underwood"), Some(2));
        assert_eq!(alpha_bucket("Zebra"), Some(26));
        assert_eq!(alpha_bucket("2001"), Some(0));
        assert_eq!(alpha_bucket("#1 Hits"), Some(0));
        assert_eq!(alpha_bucket(""), Some(0));
        assert_eq!(alpha_bucket("   "), Some(0));
        assert_eq!(alpha_bucket("Đen Vâu"), None);
        assert_eq!(alpha_bucket("Ánh Trăng"), None);
    }

    #[test]
    fn alpha_target_checks_eligible_sorts() {
        assert!(AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByTitle, ..Default::default() }).is_alpha());
        assert!(AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByArtist, ..Default::default() }).is_alpha());
        assert!(!AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByAdded, ..Default::default() }).is_alpha());
        assert!(AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByName, ..Default::default() }).is_alpha());
        assert!(!AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByAlbums, ..Default::default() }).is_alpha());

        for sort in [QuerySort::Title, QuerySort::Artist, QuerySort::Album, QuerySort::Genre, QuerySort::Format] {
            let t = AlphaTarget::Tracks(LibraryQuery { sort, asc: false, ..Default::default() });
            assert!(t.is_alpha(), "{sort:?}");
            assert!(!t.is_asc());
        }
        for sort in [QuerySort::Index, QuerySort::Duration, QuerySort::Rating, QuerySort::Plays] {
            assert!(!AlphaTarget::Tracks(LibraryQuery { sort, ..Default::default() }).is_alpha(), "{sort:?}");
        }
        assert!(AlphaTarget::Albums(AlbumQuery::default()).is_asc());
        assert_eq!(bucket_at_slot(0, true), 0);
        assert_eq!(bucket_at_slot(26, true), 26);
        assert_eq!(bucket_at_slot(0, false), 26);
        assert_eq!(bucket_at_slot(26, false), 0);
    }
}
