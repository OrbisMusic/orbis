use crate::library_logic::{AlbumGroup, cmp_ci, group_albums};
use orbis_types::Track;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlbumSort {
    #[default]
    ByArtist,
    ByTitle,
    ByTracks,
    ByFormat,
}

impl AlbumSort {
    pub fn next(self) -> Self {
        match self {
            Self::ByArtist => Self::ByTitle,
            Self::ByTitle => Self::ByTracks,
            Self::ByTracks => Self::ByFormat,
            Self::ByFormat => Self::ByArtist,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByArtist => "albums.sort_artist",
            Self::ByTitle => "albums.sort_title",
            Self::ByTracks => "albums.sort_tracks",
            Self::ByFormat => "albums.sort_format",
        }
    }
}

pub fn filter_and_sort_albums<'a>(
    tracks: &'a [Track],
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: AlbumSort,
) -> Vec<AlbumGroup<'a>> {
    filter_and_sort_grouped(group_albums(tracks), liked, fav_only, query, sort)
}

pub fn filter_and_sort_grouped<'a>(
    grouped: Vec<AlbumGroup<'a>>,
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: AlbumSort,
) -> Vec<AlbumGroup<'a>> {
    let q = query.trim().to_lowercase();
    let liked_set: HashSet<&str> = if fav_only {
        liked.iter().map(String::as_str).collect()
    } else {
        HashSet::new()
    };
    let mut albums: Vec<AlbumGroup<'a>> = grouped
        .into_iter()
        .map(|mut grp| {
            if grp.lead.cover_path.is_none()
                && let Some(&with_art) = grp.tracks.iter().find(|t| t.cover_path.is_some())
            {
                grp.lead = with_art;
            }
            grp
        })
        .filter(|grp| !fav_only || grp.tracks.iter().any(|t| liked_set.contains(t.id.as_str())))
        .filter(|grp| {
            q.is_empty()
                || grp.lead.album.to_lowercase().contains(&q)
                || grp.lead.artist.to_lowercase().contains(&q)
                || grp.lead.genre.to_lowercase().contains(&q)
                || grp.lead.format.to_lowercase().contains(&q)
        })
        .collect();

    match sort {
        AlbumSort::ByArtist => albums.sort_by(|a, b| {
            cmp_ci(&a.lead.artist, &b.lead.artist)
                .then_with(|| cmp_ci(&a.lead.album, &b.lead.album))
        }),
        AlbumSort::ByTitle => albums.sort_by(|a, b| {
            cmp_ci(&a.lead.album, &b.lead.album)
                .then_with(|| cmp_ci(&a.lead.artist, &b.lead.artist))
        }),
        AlbumSort::ByTracks => albums.sort_by(|a, b| {
            b.tracks
                .len()
                .cmp(&a.tracks.len())
                .then_with(|| cmp_ci(&a.lead.album, &b.lead.album))
        }),
        AlbumSort::ByFormat => albums.sort_by(|a, b| {
            a.lead
                .is_lossy
                .cmp(&b.lead.is_lossy)
                .then_with(|| b.lead.sample_rate.cmp(&a.lead.sample_rate))
                .then_with(|| b.lead.bit_depth.cmp(&a.lead.bit_depth))
                .then_with(|| cmp_ci(&a.lead.album, &b.lead.album))
        }),
    }
    albums
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk(id: &str, album: &str, artist: &str, rate: u32, lossy: bool) -> Track {
        Track {
            id: id.into(),
            title: format!("T-{id}"),
            album: album.into(),
            artist: artist.into(),
            genre: "Jazz".into(),
            duration: 180.0,
            sample_rate: rate,
            bit_depth: 24,
            format: if lossy { "MP3".into() } else { "FLAC".into() },
            is_lossy: lossy,
            is_dsd: false,
            wave: vec![100; 8],
            cover_path: None,
            audio_path: PathBuf::from("a.flac"),
        }
    }

    #[test]
    fn filters_by_favorite_and_query_and_sorts_deterministically() {
        let tracks = vec![
            mk("1", "Solaris", "Zeta", 44_100, true),
            mk("2", "Blue Hour", "Alpha", 96_000, false),
            mk("3", "Blue Hour", "Alpha", 96_000, false),
        ];
        let by_artist = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByArtist);
        assert_eq!(by_artist.len(), 2);
        assert_eq!(by_artist[0].lead.artist, "Alpha");
        let by_fmt = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByFormat);
        assert_eq!(by_fmt[0].lead.album, "Blue Hour");
        let fav = filter_and_sort_albums(&tracks, &["1".into()], true, "", AlbumSort::ByTitle);
        assert_eq!(fav.len(), 1);
        assert_eq!(fav[0].lead.album, "Solaris");
        let q = filter_and_sort_albums(&tracks, &[], false, "alpha", AlbumSort::ByTracks);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].tracks.len(), 2);
    }
}
