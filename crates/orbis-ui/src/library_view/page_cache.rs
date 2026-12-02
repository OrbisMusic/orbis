//! Bounded pages of one listing, keyed by a generation so late or stale replies never land.

use super::lru::Lru;
use orbis_types::library_query::PAGE_ROWS;
use std::collections::HashSet;
use std::ops::Range;

/// Pages kept per listing (16,384 rows).
pub const MAX_PAGES: usize = 64;

pub struct PageCache<T> {
    /// Page number -> (generation it was read at, rows).
    pages: Lru<u64, (u64, Vec<T>)>,
    pending: HashSet<u64>,
    /// Pages around the last request; late pages outside it are dropped and it is never evicted.
    wanted: Range<u64>,
    generation: u64,
}

impl<T> Default for PageCache<T> {
    fn default() -> Self {
        Self { pages: Lru::new(MAX_PAGES), pending: HashSet::new(), wanted: 0..0, generation: 0 }
    }
}

impl<T> PageCache<T> {
    /// Switches to `generation`; resident pages stay drawn until replaced, in-flight ones are dropped.
    pub fn reset(&mut self, generation: u64) {
        self.generation = generation;
        self.pending.clear();
    }

    /// Switches to `generation` keeping the pages read at `from` current: the rows under them did not change.
    pub fn adopt(&mut self, from: u64, generation: u64) {
        for (read_at, _) in self.pages.values_mut() {
            if *read_at == from {
                *read_at = generation;
            }
        }
        self.reset(generation);
    }

    /// The row at `row` if its page is resident (possibly from an older generation, until it is replaced).
    pub fn get(&self, row: u64) -> Option<&T> {
        let (_, rows) = self.pages.get(&(row / PAGE_ROWS))?;
        rows.get(usize::try_from(row % PAGE_ROWS).ok()?)
    }

    /// Makes the pages covering `rows` the wanted ones and returns those to read: not resident for this generation, not pending.
    pub fn request(&mut self, rows: Range<u64>) -> Vec<u64> {
        if rows.is_empty() {
            return Vec::new();
        }
        self.request_pages(rows.start / PAGE_ROWS..(rows.end - 1) / PAGE_ROWS + 1)
    }

    /// The wanted pages to read again, after `reset` or `adopt`.
    pub fn refetch(&mut self) -> Vec<u64> {
        self.request_pages(self.wanted.clone())
    }

    fn request_pages(&mut self, pages: Range<u64>) -> Vec<u64> {
        self.wanted = pages.clone();
        let generation = self.generation;
        let mut missing = Vec::new();
        for page in pages {
            let current = self.pages.touch(&page).is_some_and(|(read_at, _)| *read_at == generation);
            if !current && self.pending.insert(page) {
                missing.push(page);
            }
        }
        missing
    }

    /// Stores a page read at the current generation that is pending and still wanted; true when stored.
    pub fn insert(&mut self, generation: u64, page: u64, rows: Vec<T>) -> bool {
        // `pending` is cleared first, so a late page that is no longer wanted is asked for again when it is.
        if generation != self.generation || !self.pending.remove(&page) || !self.wanted.contains(&page) {
            return false;
        }
        self.pages.insert(page, (generation, rows));
        let wanted = &self.wanted;
        self.pages.evict(|p| wanted.contains(p));
        true
    }

    /// A failed read of the current generation may be asked for again.
    pub fn fail(&mut self, generation: u64, page: u64) {
        if generation == self.generation {
            self.pending.remove(&page);
        }
    }

    #[cfg(test)]
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}
