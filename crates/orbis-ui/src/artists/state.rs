use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::cmp_ci;
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArtistSort {
    #[default]
    ByName,
    ByAlbums,
    ByTracks,
    ByFormat,
}

impl ArtistSort {
    pub fn next(self) -> Self {
        match self {
            Self::ByName => Self::ByAlbums,
            Self::ByAlbums => Self::ByTracks,
            Self::ByTracks => Self::ByFormat,
            Self::ByFormat => Self::ByName,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByName => "artists.sort_name",
            Self::ByAlbums => "artists.sort_albums",
            Self::ByTracks => "artists.sort_tracks",
            Self::ByFormat => "artists.sort_format",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ArtistsViewState {
    pub sort: ArtistSort,
    pub fav_only: bool,
    pub filter: String,
    pub filter_active: bool,
    pub selected_artist: Option<String>,
}

impl ArtistsViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
    }
}

pub struct ArtistGroup<'a> {
    pub key: String,
    pub name: String,
    pub monogram: String,
    pub album_count: usize,
    pub lead: &'a Track,
    pub tracks: Vec<&'a Track>,
    pub genres: Vec<String>,
}

pub fn artist_key(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() { "unknown artist".into() } else { trimmed.to_lowercase() }
}

/// Computes a Roon-style 2-character editorial monogram (e.g. "Elephant Parade" -> "EP",
/// "Bond Quartet Official" -> "BO", "Elektronomia" -> "EA", "hoangbao1707" -> "H7").
pub fn artist_monogram(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let up = |c: char| c.to_uppercase().to_string();
    match words.as_slice() {
        [] => "?".into(),
        [single] => {
            let mut chars = single.chars();
            match (chars.next(), chars.next_back()) {
                (Some(a), Some(b)) => format!("{}{}", up(a), up(b)),
                (Some(a), None) => up(a),
                _ => "?".into(),
            }
        }
        [first, .., last] => {
            let a = first.chars().next().map(up).unwrap_or_default();
            let b = last.chars().next().map(up).unwrap_or_default();
            format!("{a}{b}")
        }
    }
}

struct ArtistAcc<'a> {
    key: String,
    name: String,
    albums: HashSet<String>,
    genres: Vec<String>,
    genres_seen: HashSet<String>,
    tracks: Vec<&'a Track>,
}

pub fn group_artists(tracks: &[Track]) -> Vec<ArtistGroup<'_>> {
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut raw: Vec<ArtistAcc<'_>> = Vec::new();
    for tr in tracks {
        let display = tr.artist.trim();
        let name = if display.is_empty() { "Unknown Artist".to_string() } else { display.to_string() };
        let key = artist_key(&name);
        let alb = tr.cluster_key();
        let genre = resolve_track_genre(tr);
        let g_key = genre.to_lowercase();
        if let Some(&idx) = idx_by_key.get(&key) {
            let entry = &mut raw[idx];
            entry.albums.insert(alb);
            if entry.genres_seen.insert(g_key) && entry.genres.len() < 4 {
                entry.genres.push(genre);
            }
            entry.tracks.push(tr);
        } else {
            idx_by_key.insert(key.clone(), raw.len());
            let mut albums = HashSet::new();
            albums.insert(alb);
            let mut genres_seen = HashSet::new();
            genres_seen.insert(g_key);
            raw.push(ArtistAcc { key, name, albums, genres: vec![genre], genres_seen, tracks: vec![tr] });
        }
    }

    raw.into_iter()
        .map(|acc| {
            let lead = acc.tracks.iter().copied().find(|t| t.cover_path.is_some()).unwrap_or(acc.tracks[0]);
            let monogram = artist_monogram(&acc.name);
            ArtistGroup {
                key: acc.key,
                name: acc.name,
                monogram,
                album_count: acc.albums.len(),
                lead,
                tracks: acc.tracks,
                genres: acc.genres,
            }
        })
        .collect()
}

pub fn filter_and_sort_artists<'a>(
    grouped: Vec<ArtistGroup<'a>>,
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: ArtistSort,
) -> Vec<ArtistGroup<'a>> {
    let q = query.trim().to_lowercase();
    let liked_set: HashSet<&str> = if fav_only { liked.iter().map(String::as_str).collect() } else { HashSet::new() };
    let mut artists: Vec<ArtistGroup<'a>> = grouped
        .into_iter()
        .filter(|g| !fav_only || g.tracks.iter().any(|t| liked_set.contains(t.id.as_str())))
        .filter(|g| {
            q.is_empty()
                || g.key.contains(&q)
                || g.genres.iter().any(|genre| genre.to_lowercase().contains(&q))
                || g.tracks.iter().any(|t| t.album.to_lowercase().contains(&q))
        })
        .collect();

    match sort {
        ArtistSort::ByName => artists.sort_by(|a, b| cmp_ci(&a.name, &b.name)),
        ArtistSort::ByAlbums => artists.sort_by(|a, b| {
            b.album_count.cmp(&a.album_count).then_with(|| b.tracks.len().cmp(&a.tracks.len())).then_with(|| cmp_ci(&a.name, &b.name))
        }),
        ArtistSort::ByTracks => artists.sort_by(|a, b| {
            b.tracks.len().cmp(&a.tracks.len()).then_with(|| b.album_count.cmp(&a.album_count)).then_with(|| cmp_ci(&a.name, &b.name))
        }),
        ArtistSort::ByFormat => artists.sort_by(|a, b| {
            let best = |g: &ArtistGroup<'_>| g.tracks.iter().map(|t| (!t.is_lossy, t.sample_rate, t.bit_depth)).max().unwrap_or((false, 0, 0));
            best(b).cmp(&best(a)).then_with(|| cmp_ci(&a.name, &b.name))
        }),
    }
    artists
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk(id: &str, artist: &str, album: &str, rate: u32, lossy: bool) -> Track {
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
    fn computes_editorial_monograms_for_single_multi_and_unicode_names() {
        assert_eq!(artist_monogram("Bond Quartet Official"), "BO");
        assert_eq!(artist_monogram("BONDshineOficial"), "BL");
        assert_eq!(artist_monogram("Elektronomia"), "EA");
        assert_eq!(artist_monogram("Elephant Parade"), "EP");
        assert_eq!(artist_monogram("hoangbao1707"), "H7");
        assert_eq!(artist_monogram("Đen Vâu"), "ĐV");
        assert_eq!(artist_monogram("A"), "A");
        assert_eq!(artist_monogram("   "), "?");
    }

    #[test]
    fn groups_filters_and_sorts_artists_deterministically() {
        let tracks = vec![
            mk("1", "Zeta Trio", "Dawn", 44_100, true),
            mk("2", "Alpha Ensemble", "Pulse", 96_000, false),
            mk("3", "alpha ensemble", "Echo", 96_000, false),
            mk("4", "Alpha Ensemble", "Echo", 96_000, false),
        ];
        let grouped = group_artists(&tracks);
        assert_eq!(grouped.len(), 2);
        let by_name = filter_and_sort_artists(grouped, &[], false, "", ArtistSort::ByName);
        assert_eq!(by_name[0].name, "Alpha Ensemble");
        assert_eq!(by_name[0].album_count, 2);
        assert_eq!(by_name[0].tracks.len(), 3);

        let fav = filter_and_sort_artists(group_artists(&tracks), &["1".into()], true, "", ArtistSort::ByName);
        assert_eq!(fav.len(), 1);
        assert_eq!(fav[0].name, "Zeta Trio");

        let by_fmt = filter_and_sort_artists(group_artists(&tracks), &[], false, "", ArtistSort::ByFormat);
        assert_eq!(by_fmt[0].name, "Alpha Ensemble");

        let query = filter_and_sort_artists(group_artists(&tracks), &[], false, "dawn", ArtistSort::ByTracks);
        assert_eq!(query.len(), 1);
        assert_eq!(query[0].name, "Zeta Trio");
    }
}
