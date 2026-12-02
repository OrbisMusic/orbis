//! One library listing paged from the catalog readers: only the pages around what is on screen stay in RAM.
//! This is the reply logic (latest open wins, stale pages dropped); `fetch.rs` sends the reads.

use super::LibraryPages;
use super::page_cache::PageCache;
use orbis_types::QueryHandle;
use orbis_types::library_query::{Listing, ListingId, ListingInfo, PAGE_ROWS};
use std::ops::Range;

/// What a page reply asks of the owner.
#[derive(Debug, PartialEq, Eq)]
pub enum Landed {
    /// Stale, unwanted, failed or off screen (a prefetched margin page): nothing on screen changed.
    Drop,
    /// A page with visible rows landed: repaint.
    Show,
    /// The reader no longer has the listing open: open it again.
    Reopen,
}

pub struct PageSource<T> {
    listing: Listing,
    /// The last answered open; kept through a reopen so the old rows and count stay drawn.
    info: Option<ListingInfo>,
    /// `open_seq` that `info` was answered for.
    info_seq: u64,
    /// `info` was read for the current `listing`.
    same_listing: bool,
    /// Page generations are open numbers: a page read for an older open is stale.
    cache: PageCache<T>,
    /// Bumped each time the listing goes stale; only the reply to the open sent at this number counts.
    open_seq: u64,
    /// The listing must be opened again before pages are read.
    stale: bool,
    /// The open for `open_seq` is in flight.
    opening: bool,
    /// Reopened once after a failed page; cleared when a page lands (no reopen loop on a broken reader).
    retried: bool,
    /// The rows the page draws now (the last `plan_pages`), without the prefetch margin.
    visible: Range<u64>,
    pub(super) queries: QueryHandle,
    /// Where this source lives in `OrbisApp::pages`, for replies.
    pub(super) pick: fn(&mut LibraryPages) -> &mut Self,
}

impl<T> PageSource<T> {
    pub fn new(listing: Listing, queries: QueryHandle, pick: fn(&mut LibraryPages) -> &mut Self) -> Self {
        Self {
            listing,
            info: None,
            info_seq: 0,
            same_listing: false,
            cache: PageCache::default(),
            open_seq: 0,
            stale: true,
            opening: false,
            retried: false,
            visible: 0..0,
            queries,
            pick,
        }
    }

    /// Rows in the listing; `None` until the first open answers (draw placeholders, not the empty state).
    pub fn total(&self) -> Option<u64> {
        self.info.map(|i| i.total)
    }

    /// True only when the latest listing answered with no rows, so the empty state never flashes during a reopen.
    pub fn is_empty(&self) -> bool {
        !self.stale && self.total() == Some(0)
    }

    /// Row `n` if its page is resident; `None` means draw a placeholder of the same height.
    pub fn row(&self, n: u64) -> Option<&T> {
        self.cache.get(n)
    }

    /// Pages through `l` from now on (a new filter or sort); the old rows stay drawn until the new pages land.
    pub fn set_listing(&mut self, l: Listing) {
        if l == self.listing {
            return;
        }
        self.listing = l;
        self.same_listing = false;
        self.mark_stale();
    }

    /// The catalog changed: reopen on next use. True when the owner should repaint once so a shown page asks again:
    /// the first time since the last open answered, or when an open in flight is dropped.
    pub fn invalidate(&mut self) -> bool {
        let shown = (self.info.is_some() && !self.stale) || self.opening;
        self.mark_stale();
        shown
    }

    fn mark_stale(&mut self) {
        self.open_seq += 1;
        self.stale = true;
        self.opening = false;
        self.cache.reset(self.open_seq);
    }

    /// The open to send now, if the listing is stale and none is in flight.
    pub(super) fn begin_open(&mut self) -> Option<(u64, Listing)> {
        if !self.stale || self.opening {
            return None;
        }
        self.opening = true;
        Some((self.open_seq, self.listing.clone()))
    }

    /// Marks the pages around `rows` wanted and returns the reads to send (none while a reopen is pending).
    pub(super) fn plan_pages(&mut self, rows: Range<u64>) -> Option<(u64, ListingId, Vec<u64>)> {
        self.visible = rows.clone();
        let info = self.info?;
        let rows = rows.start.saturating_sub(PAGE_ROWS)..rows.end.saturating_add(PAGE_ROWS).min(info.total);
        let pages = self.cache.request(rows);
        (!self.stale && !pages.is_empty()).then_some((self.open_seq, info.id, pages))
    }

    /// Takes an open reply; returns whether to repaint and the wanted pages to read for it.
    pub(super) fn opened(&mut self, seq: u64, info: Option<ListingInfo>) -> (bool, Option<(u64, ListingId, Vec<u64>)>) {
        if seq != self.open_seq || !self.opening {
            return (false, None);
        }
        self.opening = false;
        // A failed open stays stale: the next `want` asks again.
        let Some(new) = info else { return (false, None) };
        self.stale = false;
        // Generations come from the one reader that serves listings, so equal means no write in between.
        let unchanged = self.same_listing && self.info.is_some_and(|old| old.generation == new.generation);
        if unchanged {
            self.cache.adopt(self.info_seq, seq);
        } else {
            // Clears what `plan_pages` marked pending while stale, so `refetch` asks for it.
            self.cache.reset(seq);
        }
        let repaint = self.total() != Some(new.total);
        self.info = Some(new);
        self.info_seq = seq;
        self.same_listing = true;
        let pages = self.cache.refetch();
        (repaint, (!pages.is_empty()).then_some((seq, new.id, pages)))
    }

    /// Takes a page reply for the open `seq` of listing `id`.
    pub(super) fn paged(&mut self, seq: u64, id: ListingId, page: u64, rows: Option<Vec<T>>) -> Landed {
        if let Some(rows) = rows {
            if self.cache.insert(seq, page, rows) {
                self.retried = false;
                let on_screen = page * PAGE_ROWS < self.visible.end && self.visible.start < (page + 1) * PAGE_ROWS;
                return if on_screen { Landed::Show } else { Landed::Drop };
            }
            return Landed::Drop;
        }
        self.cache.fail(seq, page);
        // A reader keeps only a few listings open; ours may have been closed under us.
        if seq == self.open_seq && !self.stale && !self.retried && self.info.is_some_and(|i| i.id == id) {
            self.retried = true;
            self.mark_stale();
            return Landed::Reopen;
        }
        Landed::Drop
    }

    #[cfg(test)]
    pub(super) fn page_count(&self) -> usize {
        self.cache.page_count()
    }
}
