//! Browser-style page history (back / forward), "up to parent" and the route strings bookmarks persist.

use crate::i18n::t;
use crate::state::{ActiveNav, OrbisApp};

const MAX_HISTORY: usize = 100;

/// One browsable page: a nav section plus the detail selected inside it (album key, artist key, track id, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavLocation {
    pub nav: ActiveNav,
    pub detail: Option<String>,
}

fn nav_slug(nav: &ActiveNav) -> &'static str {
    match nav {
        ActiveNav::Home => "home",
        ActiveNav::Search => "search",
        ActiveNav::Genres => "genres",
        ActiveNav::ListenLater => "listen-later",
        ActiveNav::Tags => "tags",
        ActiveNav::Queue => "queue",
        ActiveNav::History => "history",
        ActiveNav::Albums => "albums",
        ActiveNav::Artists => "artists",
        ActiveNav::Tracks => "tracks",
        ActiveNav::Favorites => "favorites",
        ActiveNav::Composers => "composers",
        ActiveNav::Compositions => "compositions",
        ActiveNav::LiveRadio => "live-radio",
        ActiveNav::Playlist(_) => "playlist",
        ActiveNav::MadeForYou => "made-for-you",
        ActiveNav::Mix(_) => "mix",
        ActiveNav::Settings => "settings",
        ActiveNav::Bookmarks => "bookmarks",
    }
}

impl NavLocation {
    /// Stable string form persisted in bookmarks: `slug` or `slug/detail`.
    pub fn route(&self) -> String {
        let detail = match &self.nav {
            ActiveNav::Playlist(key) | ActiveNav::Mix(key) => Some(key.as_str()),
            _ => self.detail.as_deref(),
        };
        match detail {
            Some(d) => format!("{}/{d}", nav_slug(&self.nav)),
            None => nav_slug(&self.nav).to_string(),
        }
    }

    pub fn parse(route: &str) -> Option<Self> {
        let (slug, detail) = match route.split_once('/') {
            Some((s, d)) if !d.is_empty() => (s, Some(d.to_string())),
            _ => (route, None),
        };
        let nav = match slug {
            "home" => ActiveNav::Home,
            "search" => ActiveNav::Search,
            "genres" => ActiveNav::Genres,
            "listen-later" => ActiveNav::ListenLater,
            "tags" => ActiveNav::Tags,
            "queue" => ActiveNav::Queue,
            "history" => ActiveNav::History,
            "albums" => ActiveNav::Albums,
            "artists" => ActiveNav::Artists,
            "tracks" => ActiveNav::Tracks,
            "favorites" => ActiveNav::Favorites,
            "composers" => ActiveNav::Composers,
            "compositions" => ActiveNav::Compositions,
            "live-radio" => ActiveNav::LiveRadio,
            "playlist" => return detail.map(|k| Self { nav: ActiveNav::Playlist(k), detail: None }),
            "made-for-you" => ActiveNav::MadeForYou,
            "mix" => return detail.map(|k| Self { nav: ActiveNav::Mix(k), detail: None }),
            "settings" => ActiveNav::Settings,
            "bookmarks" => ActiveNav::Bookmarks,
            _ => return None,
        };
        Some(Self { nav, detail })
    }
}

/// Linear back/forward stack; visiting a new page drops the forward branch (browser semantics).
#[derive(Debug, Default)]
pub struct NavHistory {
    stack: Vec<NavLocation>,
    idx: usize,
}

impl NavHistory {
    /// Points entries for a renamed album / artist at its new key, so Back never opens a page that is gone.
    pub fn rename_detail(&mut self, nav: &ActiveNav, old: &str, new: &str) {
        for l in self.stack.iter_mut().filter(|l| l.nav == *nav && l.detail.as_deref() == Some(old)) {
            l.detail = Some(new.to_string());
        }
    }

    pub fn record(&mut self, loc: NavLocation) {
        if self.stack.get(self.idx) == Some(&loc) {
            return;
        }
        if !self.stack.is_empty() {
            self.stack.truncate(self.idx + 1);
        }
        self.stack.push(loc);
        if self.stack.len() > MAX_HISTORY {
            self.stack.remove(0);
        }
        self.idx = self.stack.len() - 1;
    }

    pub fn can_back(&self) -> bool {
        self.idx > 0
    }
    pub fn can_forward(&self) -> bool {
        self.idx + 1 < self.stack.len()
    }

    /// Nearest entry behind (`back`) or ahead of the cursor that still passes `ok`; the cursor does not move.
    pub fn find(&self, back: bool, ok: impl Fn(&NavLocation) -> bool) -> Option<usize> {
        if back { (0..self.idx).rev().find(|&i| ok(&self.stack[i])) } else { (self.idx + 1..self.stack.len()).find(|&i| ok(&self.stack[i])) }
    }

    pub fn jump(&mut self, i: usize) -> Option<NavLocation> {
        let loc = self.stack.get(i).cloned()?;
        self.idx = i;
        Some(loc)
    }
}

impl OrbisApp {
    pub fn current_location(&self) -> NavLocation {
        let detail = match &self.nav {
            ActiveNav::Albums => self.selected_album.clone(),
            ActiveNav::Artists => self.artists_view.selected_artist.clone(),
            ActiveNav::Tracks => self.tracks_view.selected_track.clone(),
            ActiveNav::Genres => self.selected_genre.clone(),
            ActiveNav::Composers => self.composers_view.selected.clone(),
            ActiveNav::Tags => self.user_tags_view.selected_tag_id.clone(),
            _ => None,
        };
        NavLocation { nav: self.nav.clone(), detail }
    }

    /// Shows `loc` without touching history (callers that move through history set the cursor first).
    pub fn apply_location(&mut self, loc: &NavLocation, cx: &mut gpui::Context<Self>) {
        // Keyboard back/forward never mouse-downs outside a menu, so an open ⋯ menu would follow onto the next page.
        self.close_popover_menus();
        if loc.nav == ActiveNav::Tracks
            && let Some(id) = loc.detail.as_deref()
        {
            self.open_track_detail(id, cx);
            return;
        }
        self.reset_overlays();
        let d = loc.detail.clone();
        match &loc.nav {
            ActiveNav::Albums => self.selected_album = d,
            ActiveNav::Artists => self.artists_view.selected_artist = d,
            ActiveNav::Genres => {
                self.selected_genre = d;
                self.genre_bio_expanded = false;
            }
            ActiveNav::Composers => self.composers_view.selected = d,
            ActiveNav::Tags => {
                self.user_tags_view.adding_tracks = false;
                if d.is_none() {
                    self.refresh_user_tags();
                }
                self.user_tags_view.selected_tag_id = d;
            }
            ActiveNav::Tracks => {
                self.tracks_view.selected_track = None;
                self.tracks_view.detail_return_nav = None;
            }
            _ => {}
        }
        // Back/forward to another playlist or mix: don't carry the previous one's sort and column filters over.
        if self.nav != loc.nav {
            match loc.nav {
                ActiveNav::Playlist(_) => self.playlist_table.reset_to_own_order(),
                ActiveNav::Mix(_) => self.mix_table.reset_to_own_order(),
                _ => {}
            }
        }
        self.search_view.input_focused = loc.nav == ActiveNav::Search;
        self.nav = loc.nav.clone();
    }

    pub fn go_back(&mut self, cx: &mut gpui::Context<Self>) {
        self.step_history(true, cx);
    }
    pub fn go_forward(&mut self, cx: &mut gpui::Context<Self>) {
        self.step_history(false, cx);
    }

    /// Skips pages whose target was deleted (playlist, album, track) instead of showing a blank view.
    fn step_history(&mut self, back: bool, cx: &mut gpui::Context<Self>) {
        let Some(i) = self.nav_history.find(back, |l| self.describe_location(l).is_some()) else { return };
        if let Some(loc) = self.nav_history.jump(i) {
            self.apply_location(&loc, cx);
        }
    }

    /// Label of the page one level up from the current detail view; `None` on top-level pages.
    pub fn parent_label(&self) -> Option<String> {
        let loc = self.session.locale;
        Some(match &self.nav {
            ActiveNav::Albums if self.selected_album.is_some() => t(loc, "albums.title").into(),
            ActiveNav::Artists if self.artists_view.selected_artist.is_some() => t(loc, "artists.title").into(),
            ActiveNav::Genres if self.selected_genre.is_some() => t(loc, "genres.title").into(),
            ActiveNav::Composers if self.composers_view.selected.is_some() => t(loc, "nav.composers").into(),
            ActiveNav::Tags if self.user_tags_view.selected_tag_id.is_some() => t(loc, "nav.tags").into(),
            ActiveNav::Tracks if self.tracks_view.selected_track.is_some() => match self.tracks_view.detail_return_nav.as_ref() {
                Some(ActiveNav::Albums) => t(loc, "albums.title").into(),
                Some(ActiveNav::Artists) => t(loc, "nav.artists").into(),
                Some(ActiveNav::Favorites) => t(loc, "nav.favorites").into(),
                Some(ActiveNav::Composers) => t(loc, "nav.composers").into(),
                Some(ActiveNav::Compositions) => t(loc, "nav.compositions").into(),
                Some(ActiveNav::Tags) => t(loc, "nav.tags").into(),
                Some(ActiveNav::Genres) => t(loc, "genres.title").into(),
                Some(ActiveNav::Home) => t(loc, "nav.home").into(),
                Some(ActiveNav::Bookmarks) => t(loc, "nav.bookmarks").into(),
                Some(ActiveNav::MadeForYou) => t(loc, "nav.made_for_you").into(),
                Some(ActiveNav::Mix(key)) => {
                    self.mixes.iter().find(|m| m.key == *key).map(crate::made_for_you::cards::mix_title).unwrap_or_else(|| t(loc, "nav.made_for_you").into())
                }
                Some(ActiveNav::Playlist(key)) => self
                    .session
                    .playlists
                    .iter()
                    .find(|pl| pl.key == *key)
                    .map(|pl| pl.name.clone())
                    .unwrap_or_else(|| t(loc, "bookmarks.kind_playlist").into()),
                _ => t(loc, "tracks.title").into(),
            },
            _ => return None,
        })
    }

    pub fn go_parent(&mut self) {
        self.hovered_track_row = None;
        match &self.nav {
            ActiveNav::Albums => self.selected_album = None,
            ActiveNav::Artists => self.artists_view.selected_artist = None,
            ActiveNav::Genres => {
                self.selected_genre = None;
                self.genre_bio_expanded = false;
            }
            ActiveNav::Composers => self.composers_view.selected = None,
            ActiveNav::Tags => {
                self.user_tags_view.selected_tag_id = None;
                self.user_tags_view.adding_tracks = false;
            }
            ActiveNav::Tracks => self.close_track_detail(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(nav: ActiveNav, d: Option<&str>) -> NavLocation {
        NavLocation { nav, detail: d.map(String::from) }
    }

    fn back(h: &mut NavHistory) -> Option<NavLocation> {
        h.find(true, |_| true).and_then(|i| h.jump(i))
    }

    #[test]
    fn history_back_forward_and_branch_truncation() {
        let mut h = NavHistory::default();
        h.record(loc(ActiveNav::Home, None));
        h.record(loc(ActiveNav::Albums, None));
        h.record(loc(ActiveNav::Albums, None));
        h.record(loc(ActiveNav::Albums, Some("x")));
        assert_eq!(back(&mut h), Some(loc(ActiveNav::Albums, None)));
        h.record(loc(ActiveNav::Albums, None)); // landing on the cursor is a no-op
        assert!(h.can_forward());
        assert_eq!(back(&mut h), Some(loc(ActiveNav::Home, None)));
        assert!(!h.can_back());
        h.record(loc(ActiveNav::Queue, None)); // new visit drops the forward branch
        assert!(!h.can_forward());
        assert_eq!(back(&mut h), Some(loc(ActiveNav::Home, None)));
    }

    #[test]
    fn history_skips_deleted_pages_without_moving_on_failure() {
        let mut h = NavHistory::default();
        for n in [ActiveNav::Home, ActiveNav::Playlist("gone".into()), ActiveNav::Queue] {
            h.record(loc(n, None));
        }
        let alive = |l: &NavLocation| !matches!(l.nav, ActiveNav::Playlist(_));
        assert_eq!(h.find(true, alive).and_then(|i| h.jump(i)), Some(loc(ActiveNav::Home, None)));
        assert_eq!(h.find(false, alive).and_then(|i| h.jump(i)), Some(loc(ActiveNav::Queue, None)));
        assert_eq!(h.find(false, alive), None);
        assert!(h.can_back()); // a failed search leaves the cursor in place
    }

    #[test]
    fn routes_round_trip() {
        // Every variant: this match stops compiling when a page is added, so `parse` cannot be forgotten.
        let all = |n: &ActiveNav| match n {
            ActiveNav::Home
            | ActiveNav::Search
            | ActiveNav::Genres
            | ActiveNav::ListenLater
            | ActiveNav::Tags
            | ActiveNav::Queue
            | ActiveNav::History
            | ActiveNav::Albums
            | ActiveNav::Artists
            | ActiveNav::Tracks
            | ActiveNav::Favorites
            | ActiveNav::Composers
            | ActiveNav::Compositions
            | ActiveNav::LiveRadio
            | ActiveNav::Playlist(_)
            | ActiveNav::Settings
            | ActiveNav::Bookmarks
            | ActiveNav::MadeForYou
            | ActiveNav::Mix(_) => (),
        };
        let navs = [
            ActiveNav::Home,
            ActiveNav::Search,
            ActiveNav::Genres,
            ActiveNav::ListenLater,
            ActiveNav::Tags,
            ActiveNav::Queue,
            ActiveNav::History,
            ActiveNav::Albums,
            ActiveNav::Artists,
            ActiveNav::Tracks,
            ActiveNav::Favorites,
            ActiveNav::Composers,
            ActiveNav::Compositions,
            ActiveNav::LiveRadio,
            ActiveNav::Playlist("afterdark".into()),
            ActiveNav::Settings,
            ActiveNav::Bookmarks,
            ActiveNav::MadeForYou,
            ActiveNav::Mix("discover".into()),
        ];
        assert_eq!(navs.len(), 19, "add the new variant to `navs` too");
        for n in navs {
            all(&n);
            let is_pl = matches!(n, ActiveNav::Playlist(_) | ActiveNav::Mix(_));
            for d in [None, Some("nara ellis/in bloom")] {
                let l = NavLocation { nav: n.clone(), detail: if is_pl { None } else { d.map(String::from) } };
                assert_eq!(NavLocation::parse(&l.route()), Some(l));
            }
        }
        assert_eq!(NavLocation::parse("nope"), None);
        assert_eq!(NavLocation::parse("playlist"), None);
        assert_eq!(NavLocation::parse("mix"), None);
    }
}
