use crate::compositions::logic::RecordingSort;
pub use orbis_types::classical_view::ClassicalSort;
use orbis_types::classical_view::{ClassicalQuery, clean_composer_name};
use orbis_types::{ClassicalGraphIndex, Track};

pub fn sort_label_key(sort: ClassicalSort) -> &'static str {
    match sort {
        ClassicalSort::ByName => "composers.sort_name",
        ClassicalSort::ByCount => "composers.sort_tracks",
    }
}

/// Filter/sort state shared by the Composers and Compositions pages (the groups live in `LibraryPages`).
#[derive(Debug)]
pub struct ClassicalViewState {
    pub classical_only: bool,
    pub focus_open: bool,
    pub focus_lossless: bool,
    pub focus_hires: bool,
    pub fav_only: bool,
    pub sort: ClassicalSort,
    pub filter: String,
    pub filter_active: bool,
    /// Composers: the open composer. Compositions: the expanded work key.
    pub selected: Option<String>,
    /// Compositions only: order of the recordings inside an expanded work.
    pub recording_sort: RecordingSort,
    /// Windows of the page's rows: Compositions' work rows before and after the expanded one; Composers' grid uses the first.
    pub row_windows: [crate::tracks::page_rows::RowWindow; 2],
}

pub type ComposersViewState = ClassicalViewState;

impl Default for ClassicalViewState {
    fn default() -> Self {
        Self {
            classical_only: true,
            focus_open: false,
            focus_lossless: false,
            focus_hires: false,
            fav_only: false,
            sort: ClassicalSort::ByName,
            filter: String::new(),
            filter_active: false,
            selected: None,
            recording_sort: Default::default(),
            row_windows: Default::default(),
        }
    }
}

impl ClassicalViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
    }

    /// What the page asks the catalog (Compositions adds the favourited works).
    pub fn query(&self) -> ClassicalQuery {
        ClassicalQuery {
            classical_only: self.classical_only,
            focus_lossless: self.focus_lossless,
            focus_hires: self.focus_hires,
            fav_only: self.fav_only,
            sort: self.sort,
            filter: self.filter.clone(),
            liked_works: Vec::new(),
        }
    }
}

/// The composers a track is filed under, as the page groups them (the playing card compares against these).
pub(crate) fn resolve_track_composers(tr: &Track, graph: &ClassicalGraphIndex) -> Vec<String> {
    if let Some(real) = graph.composers_by_track.get(&tr.id)
        && !real.is_empty()
    {
        return real.clone();
    }
    if let Some((_, _, work_comp)) = graph.work_by_track.get(&tr.id)
        && let Some(c) = clean_composer_name(work_comp)
    {
        return vec![c];
    }
    clean_composer_name(&tr.artist).into_iter().collect()
}
