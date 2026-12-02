use crate::album_card::AlbumCardData;
use crate::library_logic::norm_key;
use crate::library_view::LibraryPages;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_catalog::{AudioFormat, build_download_path, default_downloads_dir};
use orbis_types::queries::SearchSection;
use orbis_types::{QueryHandle, QueryRequest, Track};
use std::collections::HashMap;
use std::path::PathBuf;

/// `(catalog epoch, query, hits_rev)` a section was read for.
type SectionKey = (u64, String, u64);

/// The Search page's local section besides `pages.search` (`SearchSection`) for the newest query and hits, read once
/// per catalog change; the last answer stays shown until the next one lands, like the listing's rows.
pub struct OfflineCache {
    shown: Option<OfflineMatches>,
    /// Bumped on every catalog change.
    epoch: u64,
    /// The last read sent; only its answer is taken.
    asked: Option<SectionKey>,
    queries: QueryHandle,
}

/// The index's track hits the library shows, how many of them the text matches too, and the first albums and artists.
#[derive(Debug, Default)]
pub(crate) struct OfflineMatches {
    pub hits: Vec<Track>,
    pub hits_in_listing: u64,
    pub albums: Vec<AlbumCardData>,
    pub artists: Vec<String>,
}

impl OfflineMatches {
    pub(crate) fn of(s: SearchSection) -> Self {
        let albums = s
            .albums
            .into_iter()
            .map(|a| AlbumCardData {
                key: a.key,
                lead_id: a.lead.id,
                album: a.lead.album,
                artist: a.lead.artist,
                cover_path: a.lead.cover_path,
                track_ids: a.track_ids,
            })
            .collect();
        Self { hits: s.hits, hits_in_listing: s.hits_in_listing, albums, artists: s.artists }
    }

    /// Matches in all: the hits, then the listing's `listed` rows the hits do not already hold.
    pub(crate) fn track_total(&self, listed: u64) -> u64 {
        self.hits.len() as u64 + listed.saturating_sub(self.hits_in_listing)
    }
}

impl OfflineCache {
    pub fn new(queries: QueryHandle) -> Self {
        Self { shown: None, epoch: 0, asked: None, queries }
    }

    pub fn invalidate(&mut self) {
        self.epoch += 1;
    }

    /// The last answer, possibly for an older query until the newest lands.
    pub(crate) fn shown(&self) -> Option<&OfflineMatches> {
        self.shown.as_ref()
    }

    /// True when `(q, hits_rev)` was not asked since the last catalog change.
    pub(crate) fn needs(&self, q: &str, hits_rev: u64) -> bool {
        self.asked.as_ref().is_none_or(|(epoch, asked_q, rev)| (*epoch, asked_q.as_str(), *rev) != (self.epoch, q, hits_rev))
    }

    /// Takes the answer to `key`; true when it is the newest read's (repaint).
    fn landed(&mut self, key: &SectionKey, got: Option<SearchSection>) -> bool {
        let Some(s) = got.filter(|_| self.asked.as_ref() == Some(key)) else { return false };
        self.shown = Some(OfflineMatches::of(s));
        true
    }
}

impl LibraryPages {
    /// Reads the section for `q` (trimmed, lowercased) and the index's track `hits` unless asked since the last change;
    /// call (via `after_render`) while the section is shown. A failed read is not retried before the next change.
    pub(crate) fn want_offline(&mut self, q: String, hits: Vec<String>, hits_rev: u64, cx: &mut Context<'_, OrbisApp>) {
        let c = &mut self.offline;
        if !c.needs(&q, hits_rev) {
            return;
        }
        let key = (c.epoch, q.clone(), hits_rev);
        c.asked = Some(key.clone());
        let queries = c.queries.clone();
        cx.spawn(async move |this, cx| {
            let got = queries.ask(|r| QueryRequest::SearchSection(q, hits, r)).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.offline.landed(&key, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }
}

#[derive(Debug, Clone, Default)]
pub struct LocalLibraryIndex {
    tracks_rev: u64,
    built: bool,
    base_dir: PathBuf,
    by_path: HashMap<PathBuf, String>,
    by_title: HashMap<String, Vec<(String, String)>>,
}

impl LocalLibraryIndex {
    #[cfg(test)]
    pub fn from_tracks(tracks: &[Track], base_dir: PathBuf, tracks_rev: u64) -> Self {
        let mut idx = Self { base_dir, ..Default::default() };
        idx.rebuild(tracks, tracks_rev);
        idx
    }

    pub fn sync(&mut self, tracks: &[Track], tracks_rev: u64) {
        if self.built && self.tracks_rev == tracks_rev {
            return;
        }
        if self.base_dir.as_os_str().is_empty() {
            self.base_dir = default_downloads_dir();
        }
        self.rebuild(tracks, tracks_rev);
    }

    /// Frees the maps (and their capacity) once the Search page is left.
    pub fn release(&mut self) {
        if self.built {
            *self = Self::default();
        }
    }

    fn rebuild(&mut self, tracks: &[Track], tracks_rev: u64) {
        self.by_path.clear();
        self.by_title.clear();
        self.by_path.reserve(tracks.len());
        for tr in tracks {
            self.by_path.insert(tr.audio_path.clone(), tr.id.clone());
            let nt = norm_key(&tr.title);
            if nt.len() >= 3 {
                self.by_title.entry(nt).or_default().push((norm_key(&tr.artist), tr.id.clone()));
            }
        }
        self.tracks_rev = tracks_rev;
        self.built = true;
    }

    pub fn find_existing(&self, artist: &str, album: &str, title: &str, track_num: Option<u16>, format: &AudioFormat) -> Option<&str> {
        if !self.base_dir.as_os_str().is_empty()
            && let Ok(expected) = build_download_path(&self.base_dir, artist, album, title, track_num, format.extension())
            && let Some(id) = self.by_path.get(&expected)
        {
            return Some(id.as_str());
        }
        let n_title = norm_key(title);
        if n_title.len() < 3 {
            return None;
        }
        let n_artist = norm_key(artist);
        self.by_title.get(&n_title)?.iter().find_map(|(a, id)| (n_artist.is_empty() || a == &n_artist).then_some(id.as_str()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::OfflineCache;
    use orbis_types::QueryHandle;
    use orbis_types::queries::SearchSection;

    #[test]
    fn section_reads_once_per_query_and_change_and_drops_stale_answers() {
        let mut c = OfflineCache::new(QueryHandle(async_channel::bounded(1).0));
        assert!(c.needs("anh", 1));
        let first = (c.epoch, "anh".to_string(), 1);
        c.asked = Some(first.clone());
        assert!(!c.needs("anh", 1), "asked already");
        assert!(c.needs("anh", 2), "new hits");
        let newer = (c.epoch, "anh".to_string(), 2);
        c.asked = Some(newer.clone());
        assert!(!c.landed(&first, Some(SearchSection::default())), "an older read is dropped");
        assert!(c.shown().is_none());
        assert!(c.landed(&newer, Some(SearchSection { hits_in_listing: 3, ..Default::default() })));
        c.invalidate();
        assert!(c.needs("anh", 2), "a catalog change reads again");
        assert_eq!(c.shown().unwrap().hits_in_listing, 3, "kept until the new answer");
    }
}
