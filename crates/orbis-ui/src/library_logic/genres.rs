//! Genre ordering of the Genres page. The in-memory grouping that used to build its cards survives only as the
//! oracle the SQL genre cards are checked against (`genre_oracle_tests`).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GenreSort {
    #[default]
    ByAlbums,
    Alphabetical,
}

impl GenreSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByAlbums => Self::Alphabetical,
            Self::Alphabetical => Self::ByAlbums,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByAlbums => "genres.sort_albums",
            Self::Alphabetical => "genres.sort_alpha",
        }
    }
}

#[cfg(test)]
mod oracle {
    use super::GenreSort;
    use crate::genre_catalog::{GENRE_ENCYCLOPEDIA, resolve_track_genre};
    use orbis_types::Track;
    use std::collections::{HashMap, HashSet};

    pub struct GenreGroup<'a> {
        pub name: String,
        pub album_count: usize,
        pub lead: Option<&'a Track>,
        pub tracks: Vec<&'a Track>,
    }

    /// A [`GenreGroup`] with track positions instead of borrows, so it can be cached across frames.
    pub struct GenreIndexGroup {
        pub name: String,
        pub album_count: usize,
        pub lead: Option<usize>,
        pub tracks: Vec<usize>,
    }

    impl GenreIndexGroup {
        pub fn resolve<'a>(&self, tracks: &'a [Track]) -> GenreGroup<'a> {
            GenreGroup {
                name: self.name.clone(),
                album_count: self.album_count,
                lead: self.lead.map(|i| &tracks[i]),
                tracks: self.tracks.iter().map(|&i| &tracks[i]).collect(),
            }
        }
    }

    /// Groups real library tracks by resolved music genre, optionally including all 27 canonical genres.
    pub fn group_genres(tracks: &[Track], sort: GenreSort, include_all: bool) -> Vec<GenreGroup<'_>> {
        genre_index_groups(tracks, sort, include_all).iter().map(|g| g.resolve(tracks)).collect()
    }

    pub fn genre_index_groups(tracks: &[Track], sort: GenreSort, include_all: bool) -> Vec<GenreIndexGroup> {
        let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
        let mut idx_by_key: HashMap<String, usize> = HashMap::new();
        let mut groups: Vec<(String, HashSet<String>, Vec<usize>)> = Vec::new();
        for (ti, track) in tracks.iter().enumerate() {
            if has_local && !track.id.starts_with("local-") {
                continue;
            }
            let display = resolve_track_genre(track);
            let key = display.to_lowercase();
            // Placeholder albums ("Local Library") are not albums, matching `group_albums`.
            let alb = track.has_album().then(|| track.cluster_key());
            if let Some(&idx) = idx_by_key.get(&key) {
                groups[idx].1.extend(alb);
                groups[idx].2.push(ti);
            } else {
                idx_by_key.insert(key, groups.len());
                groups.push((display, alb.into_iter().collect(), vec![ti]));
            }
        }
        let mut out: Vec<GenreIndexGroup> = groups
            .into_iter()
            .map(|(name, albs, list)| {
                let lead = list.iter().copied().find(|&i| tracks[i].cover_path.is_some()).or_else(|| list.first().copied());
                GenreIndexGroup { name, album_count: albs.len(), lead, tracks: list }
            })
            .collect();
        if include_all {
            for meta in GENRE_ENCYCLOPEDIA {
                if !idx_by_key.contains_key(&meta.name.to_lowercase()) {
                    out.push(GenreIndexGroup { name: meta.name.into(), album_count: 0, lead: None, tracks: Vec::new() });
                }
            }
        }
        match sort {
            GenreSort::ByAlbums => out.sort_by(|a, b| {
                b.album_count
                    .cmp(&a.album_count)
                    .then_with(|| b.tracks.len().cmp(&a.tracks.len()))
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
            GenreSort::Alphabetical => {
                out.sort_by_key(|a| a.name.to_lowercase());
            }
        }
        out
    }
}

#[cfg(test)]
pub use oracle::{GenreIndexGroup, genre_index_groups, group_genres};
