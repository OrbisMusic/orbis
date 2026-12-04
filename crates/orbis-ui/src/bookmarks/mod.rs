//! Roon-style bookmarks: save any page (list or detail) and jump back to it from the sidebar.

#[cfg(test)]
mod oracle_tests;
mod page;

pub use page::render_bookmarks_page;

use crate::i18n::{t, tf};
use crate::listen_later::state::now_unix_secs;
use crate::nav_history::NavLocation;
use crate::playlist::state::playlist_all;
use crate::state::{ActiveNav, OrbisApp};
use gpui::Context;
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::user_reads::UserRead;
use orbis_types::{Bookmark, QueryRequest, Track};
use std::path::PathBuf;

/// What a location currently points at; `None` when the target left the library.
#[derive(Clone)]
pub struct PageInfo {
    pub title: String,
    pub subtitle: String,
    pub icon: &'static str,
    pub cover: Option<(Option<PathBuf>, String)>,
    pub tint: Option<u32>,
}

pub(crate) fn list_page(nav: &ActiveNav) -> (&'static str, &'static str) {
    match nav {
        ActiveNav::Home => ("house", "nav.home"),
        ActiveNav::Search => ("search", "nav.search"),
        ActiveNav::Genres => ("guitar", "nav.genres"),
        ActiveNav::ListenLater => ("clock-check", "nav.listen_later"),
        ActiveNav::Tags => ("tag", "nav.tags"),
        ActiveNav::Queue => ("list-music", "nav.queue"),
        ActiveNav::History => ("history", "nav.history"),
        ActiveNav::Albums => ("disc-3", "nav.albums"),
        ActiveNav::Artists => ("users", "nav.artists"),
        ActiveNav::Tracks => ("music-2", "nav.tracks"),
        ActiveNav::Favorites => ("heart", "nav.favorites"),
        ActiveNav::Composers => ("composer", "nav.composers"),
        ActiveNav::Compositions => ("composition", "nav.compositions"),
        ActiveNav::LiveRadio => ("radio", "nav.live_radio"),
        ActiveNav::Settings => ("settings", "nav.settings"),
        ActiveNav::Bookmarks => ("bookmark", "nav.bookmarks"),
        ActiveNav::Playlist(_) => ("list-music", "nav.playlists"),
        ActiveNav::MadeForYou | ActiveNav::Mix(_) => ("audio-lines", "nav.made_for_you"),
    }
}

fn page_info(title: String, kind: &str, extra: Option<&str>, icon: &'static str, cover: Option<(Option<PathBuf>, String)>, tint: Option<u32>) -> PageInfo {
    let subtitle = extra.map_or_else(|| kind.to_string(), |e| format!("{kind} · {e}"));
    PageInfo { title, subtitle, icon, cover, tint }
}

fn cover_of(tracks: &[&Track]) -> Option<(Option<PathBuf>, String)> {
    cover_lead(tracks.iter().find(|t| t.cover_path.is_some()).or(tracks.first()).copied())
}

fn cover_lead(lead: Option<&Track>) -> Option<(Option<PathBuf>, String)> {
    let lead = lead?;
    Some((lead.cover_path.clone(), crate::cover::track_cover_seed(lead).into_owned()))
}

/// The tracks a library page's bookmark points at, as a catalog query (its summary reads the count and the cover).
pub(super) fn library_page_query(loc: &NavLocation) -> Option<LibraryQuery> {
    let d = loc.detail.as_deref()?;
    let all = LibraryQuery { sort: QuerySort::Index, ..LibraryQuery::default() };
    match &loc.nav {
        ActiveNav::Albums => Some(LibraryQuery { album_key: Some(d.to_string()), ..all }),
        ActiveNav::Artists => Some(LibraryQuery { artist_key: Some(d.to_string()), ..all }),
        // Same match rule as the genre page, so a bookmark opens what it shows.
        ActiveNav::Genres => Some(LibraryQuery { focus_genre: Some(d.to_string()), ..all }),
        _ => None,
    }
}

impl OrbisApp {
    pub fn describe_location(&self, loc: &NavLocation) -> Option<PageInfo> {
        let l = self.session.locale;
        let info = page_info;
        if let ActiveNav::Playlist(key) = &loc.nav {
            let pl = self.session.playlists.iter().find(|pl| pl.key == *key)?;
            let summary = self.pages.summary(&playlist_all(key));
            let n = summary.map_or(pl.songs.len() as u64, |s| s.count).to_string();
            return Some(info(
                pl.name.clone(),
                t(l, "bookmarks.kind_playlist"),
                Some(&tf(l, "modal.tracks_count", &[("n", &n)])),
                "list-music",
                cover_lead(summary.and_then(|s| s.lead.as_ref())),
                None,
            ));
        }
        if let ActiveNav::Mix(key) = &loc.nav {
            let m = self.mixes.iter().find(|m| m.key == *key)?;
            let n = m.ids.len().to_string();
            return Some(info(
                crate::made_for_you::cards::mix_title(m),
                t(l, "nav.made_for_you"),
                Some(&tf(l, "modal.tracks_count", &[("n", &n)])),
                "audio-lines",
                None,
                None,
            ));
        }
        let Some(d) = loc.detail.as_deref() else {
            let (icon, key) = list_page(&loc.nav);
            let extra = (!loc.focus.is_empty()).then(|| loc.focus.summary());
            let kind = if extra.is_some() { t(l, "albums.focus") } else { t(l, "bookmarks.kind_page") };
            return Some(info(t(l, key).into(), kind, extra.as_deref(), icon, None, None));
        };
        match &loc.nav {
            // The catalog counts these (`want_summary`); until it answers they read as not there yet (`location_exists`).
            ActiveNav::Albums | ActiveNav::Artists | ActiveNav::Genres => {
                let s = self.pages.summary(&library_page_query(loc)?)?;
                let lead = s.lead.as_ref();
                match &loc.nav {
                    ActiveNav::Albums => {
                        let lead = lead?;
                        Some(info(lead.album.clone(), t(l, "later.kind_album"), Some(&lead.artist), "disc-3", cover_lead(Some(lead)), None))
                    }
                    ActiveNav::Artists => {
                        let lead = lead?;
                        let n = s.count.to_string();
                        Some(info(
                            lead.artist.clone(),
                            t(l, "later.kind_artist"),
                            Some(&tf(l, "modal.tracks_count", &[("n", &n)])),
                            "users",
                            cover_lead(Some(lead)),
                            None,
                        ))
                    }
                    _ => Some(info(d.to_string(), t(l, "bookmarks.kind_genre"), None, "guitar", cover_lead(lead), None)),
                }
            }
            ActiveNav::Tracks => {
                let tr = self.track_by_id(d)?;
                Some(info(tr.title.clone(), t(l, "later.kind_track"), Some(&tr.artist), "music-2", cover_of(&[tr]), None))
            }
            ActiveNav::Composers => Some(info(d.to_string(), t(l, "bookmarks.kind_composer"), None, "composer", None, None)),
            ActiveNav::Tags => {
                let tag = self.user_tags_view.tags.iter().find(|tg| tg.id == d)?;
                let n = tag.track_ids.len().to_string();
                Some(info(tag.name.clone(), t(l, "bookmarks.kind_tag"), Some(&tf(l, "modal.tracks_count", &[("n", &n)])), "tag", None, Some(tag.color_hex)))
            }
            _ => None,
        }
    }

    /// Whether the page a location points at is (or may still be: a library page's summary or uncached track not answered yet) there.
    pub fn location_exists(&self, loc: &NavLocation) -> bool {
        self.describe_location(loc).is_some()
            || library_page_query(loc).is_some_and(|q| self.pages.summary(&q).is_none())
            || (loc.nav == ActiveNav::Tracks && loc.detail.as_deref().is_some_and(|id| !self.pages.cache.is_absent(id)))
    }

    pub fn is_bookmarked(&self, route: &str) -> bool {
        self.session.bookmarks.iter().any(|b| b.route == route)
    }

    /// Title-bar / ⌘D action: bookmark the current page, or remove it when already saved.
    pub fn toggle_bookmark_current(&mut self) {
        let here = self.current_location();
        if here.nav == ActiveNav::Bookmarks {
            return;
        }
        let route = here.route();
        let loc = self.session.locale;
        if let Some(i) = self.session.bookmarks.iter().position(|b| b.route == route) {
            let b = self.session.bookmarks.remove(i);
            self.persist();
            self.notify_toast(tf(loc, "toast.bookmark_removed", &[("name", &b.title)]));
            return;
        }
        let Some(info) = self.describe_location(&here) else {
            // A library page's summary is read first; the bookmark is added once it answers.
            if let Some(q) = library_page_query(&here).filter(|q| self.pages.summary(q).is_none()) {
                let queries = self.pages.queries();
                let read = async move { queries.ask(|r| QueryRequest::User(UserRead::Summary(q.clone(), r))).await.map(|s| (q, s)) };
                self.audio.when(read, |app, got, _| {
                    if let Some((q, summary)) = got {
                        app.pages.keep_summary(q, summary);
                        app.toggle_bookmark_current();
                    }
                });
            }
            return;
        };
        self.session.bookmarks.insert(0, Bookmark { route, title: info.title.clone(), subtitle: info.subtitle, added_at_unix: now_unix_secs() });
        self.persist();
        self.toast_success(tf(loc, "toast.bookmark_added", &[("name", &info.title)]));
    }

    pub fn open_bookmark(&mut self, route: &str, cx: &mut Context<'_, Self>) {
        match NavLocation::parse(route).filter(|l| self.location_exists(l)) {
            Some(l) => self.apply_location(&l, cx),
            None => self.toast_error(t(self.session.locale, "toast.bookmark_missing")),
        }
    }

    pub fn remove_bookmark(&mut self, route: &str) {
        let before = self.session.bookmarks.len();
        self.session.bookmarks.retain(|b| b.route != route);
        if self.session.bookmarks.len() != before {
            self.persist();
        }
    }

    pub fn open_bookmarks(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::Bookmarks;
    }
}
