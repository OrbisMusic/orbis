use crate::state::OrbisApp;
use orbis_types::library_query::{LibraryQuery, QuerySort};

/// The genre's tracks in library order, local library only: what Play and Shuffle queue.
fn genre_query(name: &str) -> LibraryQuery {
    LibraryQuery { focus_genre: Some(name.to_owned()), local_only: true, sort: QuerySort::Index, ..LibraryQuery::default() }
}

impl OrbisApp {
    /// Plays (or shuffles) every track of the open genre; with shuffle on, Play still starts on the genre's first track.
    pub fn play_genre(&mut self, shuffle: bool) {
        let Some(name) = self.selected_genre.clone() else { return };
        let first = self.pages.genre_facts(&name).and_then(|f| f.first_id.clone()).filter(|_| self.session.shuffle && !shuffle);
        self.start_query_queue(genre_query(&name), first, shuffle, name);
    }

    /// Plays `track_id` within the genre table's current sort and column filters.
    pub fn play_from_genre_table(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let source = self.selected_genre.clone().unwrap_or_default();
        self.start_query_queue(self.genre_table.to_query(), Some(track_id.to_string()), false, source);
    }
}
