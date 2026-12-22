use super::state::now_unix_secs;
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::user_reads::{IdSource, UserRead};
use orbis_types::{ListenLaterItem, ListenLaterKind, Playlist, QueryRequest, QueueEdit};

impl OrbisApp {
    pub fn is_in_listen_later(&self, kind: ListenLaterKind, key: &str) -> bool {
        self.session.listen_later.iter().any(|it| it.kind == kind && it.key.eq_ignore_ascii_case(key))
    }

    fn toggle_listen_later_entry(&mut self, kind: ListenLaterKind, key: String, title: String, subtitle: String) {
        let loc = self.session.locale;
        if let Some(pos) = self.session.listen_later.iter().position(|it| it.kind == kind && it.key.eq_ignore_ascii_case(&key)) {
            self.session.listen_later.remove(pos);
            self.mark_persist_dirty();
            self.notify_toast(t(loc, "later.toast_removed"));
            return;
        }
        self.session.listen_later.insert(0, ListenLaterItem { kind, key, title, subtitle, added_at_unix: now_unix_secs() });
        self.mark_persist_dirty();
        self.toast_success(t(loc, "later.toast_added"));
    }

    pub fn toggle_listen_later_track(&mut self, track_id: &str) {
        let Some(tr) = self.track_by_id(track_id).cloned() else { return };
        let sub = if tr.album.is_empty() { tr.artist.clone() } else { format!("{} · {}", tr.artist, tr.album) };
        self.toggle_listen_later_entry(ListenLaterKind::Track, tr.id, tr.title, sub);
    }

    pub fn toggle_listen_later_album(&mut self, cluster_key: &str, album_title: &str, artist: &str) {
        if cluster_key.trim().is_empty() {
            return;
        }
        self.toggle_listen_later_entry(ListenLaterKind::Album, cluster_key.to_string(), album_title.to_string(), artist.to_string());
    }

    pub fn toggle_listen_later_artist(&mut self, artist: &str) {
        let clean = artist.trim();
        if clean.is_empty() {
            return;
        }
        self.toggle_listen_later_entry(ListenLaterKind::Artist, clean.to_lowercase(), clean.to_string(), String::new());
    }

    pub fn remove_listen_later(&mut self, kind: ListenLaterKind, key: &str) {
        let loc = self.session.locale;
        let before = self.session.listen_later.len();
        self.session.listen_later.retain(|it| !(it.kind == kind && it.key.eq_ignore_ascii_case(key)));
        if self.session.listen_later.len() != before {
            self.mark_persist_dirty();
            self.notify_toast(t(loc, "later.toast_removed"));
        }
    }

    pub fn clear_listen_later(&mut self) {
        self.listen_later_view.close_menus();
        if self.session.listen_later.is_empty() {
            return;
        }
        self.session.listen_later.clear();
        self.listen_later_view.clear_filter();
        self.mark_persist_dirty();
        self.notify_toast(t(self.session.locale, "later.toast_cleared"));
    }

    /// The tracks every item stands for (album and artist items expand), each once, in list order. The catalog reads them
    /// when asked, so `then` runs a moment later; a failed read does nothing.
    fn with_listen_later_ids(&self, items: &[ListenLaterItem], then: impl FnOnce(&mut OrbisApp, Vec<String>, &mut gpui::Context<'_, OrbisApp>) + 'static) {
        let sources: Vec<IdSource> = items.iter().map(|it| item_query(it).map_or_else(|| IdSource::Id(it.key.clone()), IdSource::Query)).collect();
        let queries = self.pages.queries();
        let read = async move { queries.ask(|r| QueryRequest::User(UserRead::Ids(sources, r))).await };
        self.audio.when(read, move |app, ids, cx| {
            if let Some(ids) = ids {
                then(app, ids, cx);
            }
        });
    }

    /// How many tracks an item has: a track is one, an album or artist what the catalog counted last.
    pub fn listen_later_count(&self, item: &ListenLaterItem) -> u64 {
        match item_query(item) {
            None => u64::from(self.track_by_id(&item.key).is_some()),
            Some(q) => self.pages.summary(&q).map_or(0, |s| s.count),
        }
    }

    /// Whether the playing track is part of the item.
    pub fn listen_later_item_playing(&self, item: &ListenLaterItem) -> bool {
        let Some(cur) = self.current_track() else { return false };
        match item.kind {
            ListenLaterKind::Track => item.key == cur.id,
            ListenLaterKind::Album => cur.cluster_key().eq_ignore_ascii_case(&item.key),
            ListenLaterKind::Artist => orbis_types::catalog_keys::artist_key(&cur.artist) == item.key.trim().to_lowercase(),
        }
    }

    pub fn play_listen_later_item(&mut self, kind: ListenLaterKind, key: &str) {
        self.listen_later_view.close_menus();
        let Some(item) = self.session.listen_later.iter().find(|it| it.kind == kind && it.key.eq_ignore_ascii_case(key)).cloned() else {
            return;
        };
        if self.listen_later_count(&item) == 0 {
            return;
        }
        if self.listen_later_item_playing(&item) && self.session.source == item.title {
            self.toggle_play();
            return;
        }
        match item_query(&item) {
            Some(query) => self.start_query_queue(query, None, false, item.title),
            None => self.start_queue(vec![item.key], 0, item.title, None),
        }
    }

    pub fn play_all_listen_later(&mut self, shuffle: bool) {
        self.listen_later_view.close_menus();
        let source = t(self.session.locale, "later.title").to_string();
        // shortcut: the union of tracks, albums and artists is one id list (the user's own picks), not a query;
        // let the core read it if picks ever add up to 100k tracks.
        self.with_listen_later_ids(&self.session.listen_later.clone(), move |app, ids, _| {
            if shuffle {
                app.start_shuffled_queue(ids, source, None);
            } else {
                app.start_queue(ids, 0, source, None);
            }
        });
    }

    /// Adds every item's tracks to the queue.
    pub fn enqueue_all_listen_later(&mut self) {
        self.with_listen_later_ids(&self.session.listen_later.clone(), |app, ids, cx| {
            app.enqueue_listen_later_ids(ids);
            app.invalidate(crate::region_views::Dirty::Toast, cx);
        });
    }

    /// Adds one item's tracks to the queue (an album or artist by its query, without listing the tracks here).
    pub fn enqueue_listen_later_item(&mut self, item: &ListenLaterItem) {
        match item_query(item) {
            Some(query) => {
                let n = self.listen_later_count(item);
                if n > 0 {
                    self.queue_edit(QueueEdit::AppendQuery { query });
                    self.toast_success(tf(self.session.locale, "later.toast_queued", &[("n", &n.to_string())]));
                }
            }
            None if self.track_by_id(&item.key).is_some() => self.enqueue_listen_later_ids(vec![item.key.clone()]),
            None => {}
        }
    }

    pub fn enqueue_listen_later_ids(&mut self, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let count = ids.len();
        self.queue_edit(QueueEdit::Append { ids });
        let n = count.to_string();
        self.toast_success(tf(self.session.locale, "later.toast_queued", &[("n", &n)]));
    }

    pub fn save_listen_later_as_playlist(&mut self) {
        self.listen_later_view.close_menus();
        self.with_listen_later_ids(&self.session.listen_later.clone(), |app, ids, cx| {
            if ids.is_empty() {
                return;
            }
            let key = next_playlist_key(&app.session.playlists);
            let name = t(app.session.locale, "later.title").to_string();
            app.session.playlists.push(Playlist { key, name: name.clone(), songs: ids, smart: None });
            app.persist();
            app.toast_success(tf(app.session.locale, "later.toast_saved_playlist", &[("name", &name)]));
            app.invalidate_each([crate::region_views::Dirty::Nav, crate::region_views::Dirty::Toast], cx);
        });
    }
}

/// What an album or artist item stands for in the catalog; a track item is its id.
pub fn item_query(item: &ListenLaterItem) -> Option<LibraryQuery> {
    let all = LibraryQuery { sort: QuerySort::Index, ..LibraryQuery::default() };
    match item.kind {
        ListenLaterKind::Track => None,
        ListenLaterKind::Album => Some(LibraryQuery { album_key: Some(item.key.to_ascii_lowercase()), ..all }),
        ListenLaterKind::Artist => Some(LibraryQuery { artist_key: Some(item.key.trim().to_lowercase()), ..all }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ListenLaterKind, key: &str) -> ListenLaterItem {
        ListenLaterItem { kind, key: key.into(), title: key.into(), subtitle: String::new(), added_at_unix: 0 }
    }

    #[test]
    fn items_stand_for_queries_except_tracks() {
        assert_eq!(item_query(&item(ListenLaterKind::Track, "t1")), None);
        assert_eq!(item_query(&item(ListenLaterKind::Album, "A::B")).and_then(|q| q.album_key), Some("a::b".into()));
        assert_eq!(item_query(&item(ListenLaterKind::Artist, " Đạt ")).and_then(|q| q.artist_key), Some("đạt".into()));
    }
}
