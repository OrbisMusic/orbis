//! Browser-style page history (back / forward), "up to parent" and the route strings bookmarks persist.

use crate::state::ActiveNav;
use std::cell::Cell;
use std::rc::Rc;

mod app_nav;
mod focus;
#[cfg(test)]
mod tests;

pub use focus::NavFocus;

const MAX_HISTORY: usize = 100;

/// One browsable page: a nav section plus the detail selected inside it (album key, artist key, track id, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavLocation {
    pub nav: ActiveNav,
    pub detail: Option<String>,
    pub focus: NavFocus,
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
    /// Stable string form persisted in bookmarks: `slug`, `slug/detail`, or `slug?focus`.
    pub fn route(&self) -> String {
        let detail = match &self.nav {
            ActiveNav::Playlist(key) | ActiveNav::Mix(key) => Some(key.as_str()),
            _ => self.detail.as_deref(),
        };
        let base = match detail {
            Some(d) => format!("{}/{d}", nav_slug(&self.nav)),
            None => nav_slug(&self.nav).to_string(),
        };
        match self.focus.to_query() {
            Some(qs) => format!("{base}?{qs}"),
            None => base,
        }
    }

    pub fn parse(route: &str) -> Option<Self> {
        let (base, focus) = match route.split_once('?') {
            Some((b, qs)) if matches!(b, "tracks" | "albums" | "artists" | "composers" | "compositions") => (b, NavFocus::from_query(qs)),
            _ => (route, NavFocus::default()),
        };
        let (slug, detail) = match base.split_once('/') {
            Some((s, d)) if !d.is_empty() => (s, Some(d.to_string())),
            _ => (base, None),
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
            "playlist" => return detail.map(|k| Self { nav: ActiveNav::Playlist(k), detail: None, focus }),
            "made-for-you" => ActiveNav::MadeForYou,
            "mix" => return detail.map(|k| Self { nav: ActiveNav::Mix(k), detail: None, focus }),
            "settings" => ActiveNav::Settings,
            "bookmarks" => ActiveNav::Bookmarks,
            _ => return None,
        };
        Some(Self { nav, detail, focus })
    }
}

/// One history slot: the page location and its own scroll handle so Back/Forward restore the scroll position.
#[derive(Debug, Clone)]
struct NavEntry {
    loc: NavLocation,
    scroll: gpui::ScrollHandle,
    /// First laid out row of the page's track table, which `scroll` counts from (see `tracks::page_rows`).
    base: Rc<Cell<usize>>,
}

/// Linear back/forward stack; visiting a new page drops the forward branch (browser semantics).
#[derive(Debug, Default)]
pub struct NavHistory {
    stack: Vec<NavEntry>,
    idx: usize,
}

impl NavHistory {
    /// Points entries for a renamed album / artist at its new key, so Back never opens a page that is gone.
    pub fn rename_detail(&mut self, nav: &ActiveNav, old: &str, new: &str) {
        for e in self.stack.iter_mut().filter(|e| e.loc.nav == *nav && e.loc.detail.as_deref() == Some(old)) {
            e.loc.detail = Some(new.to_string());
        }
    }

    pub fn record(&mut self, loc: NavLocation) {
        if self.is_current(&loc) {
            return;
        }
        if !self.stack.is_empty() {
            self.stack.truncate(self.idx + 1);
        }
        self.stack.push(NavEntry { loc, scroll: gpui::ScrollHandle::new(), base: Rc::default() });
        if self.stack.len() > MAX_HISTORY {
            self.stack.remove(0);
        }
        self.idx = self.stack.len() - 1;
    }

    /// Scroll handle for the active history entry so leaving and returning via Back/Forward keeps the scroll offset.
    pub fn current_scroll(&self) -> gpui::ScrollHandle {
        self.stack.get(self.idx).map(|e| e.scroll.clone()).unwrap_or_default()
    }

    /// The row the active entry's scroll offset counts from.
    pub fn current_base(&self) -> Rc<Cell<usize>> {
        self.stack.get(self.idx).map(|e| Rc::clone(&e.base)).unwrap_or_default()
    }

    /// Whether `loc` is the page the history cursor (and so the titlebar's arrows and star) last saw.
    pub fn is_current(&self, loc: &NavLocation) -> bool {
        self.stack.get(self.idx).is_some_and(|e| e.loc == *loc)
    }

    pub fn can_back(&self) -> bool {
        self.idx > 0
    }
    pub fn can_forward(&self) -> bool {
        self.idx + 1 < self.stack.len()
    }

    /// Nearest entry behind (`back`) or ahead of the cursor that still passes `ok`; the cursor does not move.
    pub fn find(&self, back: bool, ok: impl Fn(&NavLocation) -> bool) -> Option<usize> {
        if back { (0..self.idx).rev().find(|&i| ok(&self.stack[i].loc)) } else { (self.idx + 1..self.stack.len()).find(|&i| ok(&self.stack[i].loc)) }
    }

    pub fn jump(&mut self, i: usize) -> Option<NavLocation> {
        let loc = self.stack.get(i)?.loc.clone();
        self.idx = i;
        Some(loc)
    }
}
