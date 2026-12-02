use crate::i18n::t;
use crate::state::OrbisApp;
use orbis_types::QueueFill;

impl OrbisApp {
    /// Plays the composers the grid lists, composer by composer in its order; Shuffle starts anywhere, Play on its first track.
    pub(super) fn play_composers(&mut self, shuffle: bool) {
        if self.pages.composers.total().unwrap_or(0) == 0 {
            return;
        }
        let (query, source) = (self.composers_view.query(), t(self.session.locale, "nav.composers").to_string());
        self.start_fill_queue(shuffle, source, move |shuffle_seed| QueueFill::Composers { query, key: None, from_start: !shuffle, shuffle_seed });
    }

    /// Plays one composer's tracks (a card's play button).
    pub(super) fn play_composer(&mut self, key: String, name: String) {
        let query = self.composers_view.query();
        self.start_fill_queue(false, name, move |shuffle_seed| QueueFill::Composers { query, key: Some(key), from_start: true, shuffle_seed });
    }
}
