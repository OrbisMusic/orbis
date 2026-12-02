//! Browser-style page history (back / forward), "up to parent" and the route strings bookmarks persist.

use crate::state::ActiveNav;

mod app_nav;
#[cfg(test)]
mod tests;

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
        if self.is_current(&loc) {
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

    /// Whether `loc` is the page the history cursor (and so the titlebar's arrows and star) last saw.
    pub fn is_current(&self, loc: &NavLocation) -> bool {
        self.stack.get(self.idx) == Some(loc)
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
