//! Smart playlists are evaluated by the catalog in SQL (`UserRead::SmartIds`); the ids are saved into the playlist, and
//! its mirror in `playlist_items` is what the playlist page and the queue read. Likes, ratings and play counts the
//! rules see are the catalog's mirror of the session, as of its last save.

use super::logic::preset_rules;
use super::{Focus, SmartEditor};
use crate::actions::next_playlist_key;
use crate::history::state::now_unix_secs;
use crate::i18n::t;
use crate::state::OrbisApp;
use orbis_types::user_reads::UserRead;
use orbis_types::{Playlist, QueryRequest, RuleField, SmartRules, StoreWrite};
use std::collections::HashMap;

impl OrbisApp {
    /// The play history as `(track id, last counted play)`: what the "last played" rule and sort read.
    pub(super) fn smart_last_played(&self) -> Vec<(String, u64)> {
        let mut last: HashMap<&str, u64> = HashMap::new();
        for h in self.session.play_history.iter().filter(|h| h.played_pct >= orbis_control::db::COUNTED_PLAY_PCT) {
            let at = last.entry(h.track_id.as_str()).or_default();
            *at = (*at).max(h.played_at_unix);
        }
        last.into_iter().map(|(id, at)| (id.to_string(), at)).collect()
    }

    /// The ids matching `rules` in the playlist's order; `None` when the catalog could not answer.
    fn smart_ids(&self, rules: SmartRules) -> impl std::future::Future<Output = Option<Vec<String>>> + 'static {
        let (queries, last, now) = (self.pages.queries(), self.smart_last_played(), now_unix_secs());
        async move { queries.ask(|reply| QueryRequest::User(UserRead::SmartIds { rules, last, now, reply })).await }
    }

    pub fn save_smart_playlist(&mut self) {
        let Some(ed) = self.smart_editor_mut().map(|ed| ed.clone()) else { return };
        let loc = self.session.locale;
        let name = match ed.name.trim() {
            "" => t(loc, "smart.title").to_string(),
            n => n.to_string(),
        };
        let mut rules = ed.rules;
        rules.limit = ed.limit.trim().parse::<u32>().ok().filter(|n| *n > 0);
        let (key, read) = (ed.key, self.smart_ids(rules.clone()));
        // A failed read leaves the editor open.
        self.audio.when(read, move |app, ids, _| {
            let Some(songs) = ids else { return };
            let key = match key.and_then(|k| app.session.playlists.iter_mut().find(|p| p.key == k)) {
                Some(pl) => {
                    if app.session.source == pl.name {
                        app.session.source = name.clone();
                    }
                    (pl.name, pl.songs, pl.smart) = (name, songs, Some(rules));
                    pl.key.clone()
                }
                None => {
                    let key = next_playlist_key(&app.session.playlists);
                    app.session.playlists.push(Playlist { key: key.clone(), name, songs, smart: Some(rules) });
                    key
                }
            };
            app.mark_persist_dirty();
            app.close_modal();
            app.open_playlist(key);
            app.toast_success(t(loc, "smart.toast_saved"));
        });
    }

    /// Re-derives a smart playlist's tracks from its rules, saves them, then runs `then` (at once for a plain playlist):
    /// the mirror the playlist listing reads holds them by then.
    // shortcut: runs on open / play / enqueue only, so an open page does not follow a rating or play made on it; refresh on history changes if that matters.
    pub fn refresh_smart_playlist(&mut self, key: &str, then: impl FnOnce(&mut OrbisApp) + 'static) {
        let Some(rules) = self.session.playlists.iter().find(|p| p.key == key).and_then(|p| p.smart.clone()) else { return then(self) };
        let (key, read) = (key.to_string(), self.smart_ids(rules));
        self.audio.when(read, move |app, ids, _| {
            let changed =
                ids.and_then(|songs| app.session.playlists.iter_mut().find(|p| p.key == key).filter(|pl| pl.songs != songs).map(|pl| pl.songs = songs));
            if changed.is_none() {
                return then(app);
            }
            app.mark_persist_dirty();
            app.store_write(StoreWrite::Session(Box::new(app.session.clone())), move |app, _| then(app));
        });
    }

    /// A preset that ranks the user's own listening (favorite styles or artists) asks the catalog first, then fills the editor.
    pub(super) fn apply_ranked_preset(&mut self, id: &'static str, label: String) {
        let (field, n) = if id == "fav_styles" { (RuleField::Genre, 3) } else { (RuleField::Artist, 5) };
        let queries = self.pages.queries();
        let read = async move { queries.ask(|r| QueryRequest::User(UserRead::TopValues(field, n, r))).await };
        self.audio.when(read, move |app, top, _| {
            if let Some(ed) = app.smart_editor_mut() {
                fill_from_preset(ed, preset_rules(id, &top.unwrap_or_default()), &label);
            }
        });
    }
}

/// Puts a preset's rules, limit and (when it has none yet) name into the editor.
pub(super) fn fill_from_preset(ed: &mut SmartEditor, rules: SmartRules, label: &str) {
    ed.limit = rules.limit.map(|n| n.to_string()).unwrap_or_default();
    ed.rules = rules;
    if ed.name.trim().is_empty() {
        ed.name = label.to_string();
    }
    ed.focus = Focus::Name;
}
