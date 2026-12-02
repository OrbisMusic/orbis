use crate::i18n::t;
use crate::library_logic::fresh_shuffle_seed;
use crate::state::OrbisApp;
use orbis_types::QueueFill;
use orbis_types::classical_view::ClassicalQuery;

impl OrbisApp {
    /// The page's query: with the ♥ filter on, the favourited works pass without a liked track.
    pub(super) fn compositions_query(&self) -> ClassicalQuery {
        let st = &self.compositions_view;
        ClassicalQuery { liked_works: if st.fav_only { self.session.liked_works.clone() } else { Vec::new() }, ..st.query() }
    }

    /// Plays one recording of each work the list shows (the pinned reference, else the first), movements together and in
    /// order, works in the list's order; Shuffle randomises the works only.
    pub(super) fn play_works(&mut self, shuffle: bool) {
        if self.pages.compositions.total().unwrap_or(0) == 0 {
            return;
        }
        let (query, pinned, source) =
            (self.compositions_query(), self.session.reference_recordings.clone(), t(self.session.locale, "nav.compositions").to_string());
        // Track shuffle would scatter movements; the works are already in random order.
        self.session.shuffle = false;
        let work_shuffle = shuffle.then(fresh_shuffle_seed);
        self.start_fill_queue(false, source, move |shuffle_seed| QueueFill::Compositions { query, pinned, work_shuffle, only: None, shuffle_seed });
    }

    /// Plays one work's reference recording (a row's play button).
    pub(super) fn play_work(&mut self, key: String, title: String) {
        let (query, pinned) = (self.compositions_query(), self.session.reference_recordings.clone());
        self.start_fill_queue(false, title, move |shuffle_seed| QueueFill::Compositions { query, pinned, work_shuffle: None, only: Some(key), shuffle_seed });
    }
}
