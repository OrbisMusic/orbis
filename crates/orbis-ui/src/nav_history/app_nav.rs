use super::NavLocation;
use crate::i18n::t;
use crate::state::{ActiveNav, OrbisApp};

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
    pub fn apply_location(&mut self, loc: &NavLocation, cx: &mut gpui::Context<'_, Self>) {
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

    pub fn go_back(&mut self, cx: &mut gpui::Context<'_, Self>) {
        self.step_history(true, cx);
    }
    pub fn go_forward(&mut self, cx: &mut gpui::Context<'_, Self>) {
        self.step_history(false, cx);
    }

    /// Skips pages whose target was deleted (playlist, album, track) instead of showing a blank view.
    fn step_history(&mut self, back: bool, cx: &mut gpui::Context<'_, Self>) {
        let Some(i) = self.nav_history.find(back, |l| self.location_exists(l)) else { return };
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
            ActiveNav::Mix(_) => t(loc, "nav.made_for_you").into(),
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
            ActiveNav::Mix(_) => self.open_made_for_you(),
            _ => {}
        }
    }
}
