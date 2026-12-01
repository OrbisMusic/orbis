use super::state::now_unix_secs;
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{ListenLaterItem, ListenLaterKind, Playlist, Track};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

impl OrbisApp {
    pub fn is_in_listen_later(&self, kind: ListenLaterKind, key: &str) -> bool {
        self.session
            .listen_later
            .iter()
            .any(|it| it.kind == kind && it.key.eq_ignore_ascii_case(key))
    }

    fn toggle_listen_later_entry(
        &mut self,
        kind: ListenLaterKind,
        key: String,
        title: String,
        subtitle: String,
    ) {
        let loc = self.session.locale;
        if let Some(pos) = self
            .session
            .listen_later
            .iter()
            .position(|it| it.kind == kind && it.key.eq_ignore_ascii_case(&key))
        {
            self.session.listen_later.remove(pos);
            self.mark_persist_dirty();
            self.notify_toast(t(loc, "later.toast_removed"));
            return;
        }
        self.session.listen_later.insert(
            0,
            ListenLaterItem {
                kind,
                key,
                title,
                subtitle,
                added_at_unix: now_unix_secs(),
            },
        );
        self.mark_persist_dirty();
        self.toast_success(t(loc, "later.toast_added"));
    }

    pub fn toggle_listen_later_track(&mut self, track_id: &str) {
        let Some(tr) = self.track_by_id(track_id).cloned() else { return };
        let sub = if tr.album.is_empty() {
            tr.artist.clone()
        } else {
            format!("{} · {}", tr.artist, tr.album)
        };
        self.toggle_listen_later_entry(ListenLaterKind::Track, tr.id, tr.title, sub);
    }

    pub fn toggle_listen_later_album(&mut self, cluster_key: &str, album_title: &str, artist: &str) {
        if cluster_key.trim().is_empty() { return; }
        self.toggle_listen_later_entry(
            ListenLaterKind::Album,
            cluster_key.to_string(),
            album_title.to_string(),
            artist.to_string(),
        );
    }

    pub fn toggle_listen_later_artist(&mut self, artist: &str) {
        let clean = artist.trim();
        if clean.is_empty() { return; }
        self.toggle_listen_later_entry(
            ListenLaterKind::Artist,
            clean.to_lowercase(),
            clean.to_string(),
            String::new(),
        );
    }

    pub fn remove_listen_later(&mut self, kind: ListenLaterKind, key: &str) {
        let loc = self.session.locale;
        let before = self.session.listen_later.len();
        self.session
            .listen_later
            .retain(|it| !(it.kind == kind && it.key.eq_ignore_ascii_case(key)));
        if self.session.listen_later.len() != before {
            self.mark_persist_dirty();
            self.notify_toast(t(loc, "later.toast_removed"));
        }
    }

    pub fn clear_listen_later(&mut self) {
        self.listen_later_view.close_menus();
        if self.session.listen_later.is_empty() { return; }
        self.session.listen_later.clear();
        self.listen_later_view.clear_filter();
        self.mark_persist_dirty();
        self.notify_toast(t(self.session.locale, "later.toast_cleared"));
    }

    /// Track ids of every Listen Later item (list order) and of the whole list (deduplicated): one catalog
    /// pass per change of the list or the catalog, not one per item per frame.
    pub fn listen_later_resolved(&self) -> Rc<ListenLaterResolved> {
        let fp = crate::tracks::TracksViewState::tracks_fingerprint(&self.tracks, self.tracks_rev);
        let items = &self.session.listen_later;
        let key: Vec<(ListenLaterKind, &str)> = items.iter().map(|it| (it.kind, it.key.as_str())).collect();
        self.listen_later_cache.get((fp, key), || resolve_listen_later(&self.tracks, &self.track_index, items))
    }

    pub fn resolve_listen_later_tracks(&self, item: &ListenLaterItem) -> Vec<String> {
        let resolved = self.listen_later_resolved();
        self.session
            .listen_later
            .iter()
            .position(|it| it.kind == item.kind && it.key == item.key)
            .map(|i| resolved.per_item[i].clone())
            .unwrap_or_default()
    }

    pub fn all_listen_later_track_ids(&self) -> Vec<String> {
        self.listen_later_resolved().all.clone()
    }

    pub fn play_listen_later_item(&mut self, kind: ListenLaterKind, key: &str) {
        self.listen_later_view.close_menus();
        let Some(item) = self
            .session
            .listen_later
            .iter()
            .find(|it| it.kind == kind && it.key.eq_ignore_ascii_case(key))
            .cloned()
        else {
            return;
        };
        let ids = self.resolve_listen_later_tracks(&item);
        if ids.is_empty() { return; }
        if self.current_track().is_some_and(|c| ids.first().is_some_and(|id| id == &c.id))
            && self.session.source == item.title
        {
            self.toggle_play();
            return;
        }
        self.start_queue(ids, 0, item.title, None);
    }

    pub fn play_all_listen_later(&mut self, shuffle: bool) {
        self.listen_later_view.close_menus();
        let ids = self.all_listen_later_track_ids();
        if ids.is_empty() { return; }
        let source = t(self.session.locale, "later.title").to_string();
        if shuffle {
            self.start_shuffled_queue(ids, source, None);
        } else {
            self.start_queue(ids, 0, source, None);
        }
    }

    pub fn enqueue_listen_later_ids(&mut self, ids: Vec<String>) {
        if ids.is_empty() { return; }
        let count = ids.len();
        self.queue_edit(orbis_types::QueueEdit::Append { ids });
        let n = count.to_string();
        self.toast_success(tf(self.session.locale, "later.toast_queued", &[("n", &n)]));
    }

    pub fn save_listen_later_as_playlist(&mut self) {
        self.listen_later_view.close_menus();
        let ids = self.all_listen_later_track_ids();
        if ids.is_empty() { return; }
        let key = next_playlist_key(&self.session.playlists);
        let name = t(self.session.locale, "later.title").to_string();
        self.session.playlists.push(Playlist { key: key.clone(), name: name.clone(), songs: ids, smart: None });
        self.mark_persist_dirty();
        self.toast_success(tf(self.session.locale, "later.toast_saved_playlist", &[("name", &name)]));
    }
}

pub struct ListenLaterResolved {
    pub per_item: Vec<Vec<String>>,
    pub all: Vec<String>,
}

/// Albums match on cluster key, artists on the trimmed artist tag, both ASCII case-insensitive.
pub fn resolve_listen_later(tracks: &[Track], index: &HashMap<String, usize>, items: &[ListenLaterItem]) -> ListenLaterResolved {
    let mut per_item = vec![Vec::new(); items.len()];
    let (mut by_album, mut by_artist): (HashMap<String, Vec<usize>>, HashMap<String, Vec<usize>>) = Default::default();
    for (i, it) in items.iter().enumerate() {
        match it.kind {
            ListenLaterKind::Track => per_item[i].extend(index.get(&it.key).map(|&t| tracks[t].id.clone())),
            ListenLaterKind::Album => by_album.entry(it.key.to_ascii_lowercase()).or_default().push(i),
            ListenLaterKind::Artist => by_artist.entry(it.key.to_ascii_lowercase()).or_default().push(i),
        }
    }
    if !by_album.is_empty() || !by_artist.is_empty() {
        for t in tracks {
            let album = (!by_album.is_empty()).then(|| t.cluster_key().to_ascii_lowercase()).and_then(|k| by_album.get(&k));
            let artist = (!by_artist.is_empty()).then(|| t.artist.trim().to_ascii_lowercase()).and_then(|k| by_artist.get(&k));
            for &i in album.into_iter().chain(artist).flatten() { per_item[i].push(t.id.clone()); }
        }
    }
    let mut seen = HashSet::new();
    let all = per_item.iter().flatten().filter(|id| seen.insert(id.as_str())).cloned().collect();
    ListenLaterResolved { per_item, all }
}

#[cfg(test)]
mod resolve_tests {
    use super::*;

    fn tr(id: &str, album: &str, artist: &str) -> Track {
        Track {
            id: id.into(), title: id.into(), album: album.into(), artist: artist.into(), genre: String::new(), duration: 1.0,
            sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false, wave: vec![],
            cover_path: None, audio_path: Default::default(),
        }
    }

    fn item(kind: ListenLaterKind, key: &str) -> ListenLaterItem {
        ListenLaterItem { kind, key: key.into(), title: key.into(), subtitle: String::new(), added_at_unix: 0 }
    }

    #[test]
    fn resolves_every_item_in_one_pass_and_dedupes_the_whole_list() {
        let tracks = vec![tr("1", "Dawn", "Zeta"), tr("2", "Dawn", "Zeta"), tr("3", "Dusk", " zeta ")];
        let index = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let album_key = tracks[0].cluster_key().to_uppercase();
        let items = [item(ListenLaterKind::Track, "3"), item(ListenLaterKind::Album, &album_key), item(ListenLaterKind::Artist, "ZETA"), item(ListenLaterKind::Track, "gone")];
        let r = resolve_listen_later(&tracks, &index, &items);
        assert_eq!(r.per_item, [vec!["3"], vec!["1", "2"], vec!["1", "2", "3"], Vec::<&str>::new()]);
        assert_eq!(r.all, ["3", "1", "2"]);
    }
}
