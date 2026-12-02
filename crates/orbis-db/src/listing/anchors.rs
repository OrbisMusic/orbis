//! The open listings of one connection and their page anchors, bounded and dropped whenever the catalog changes.

use super::Order;
use crate::{Error, Result};
use orbis_types::library_query::{Listing, ListingId, ListingInfo, PAGE_ROWS};
use rusqlite::types::Value;
use rusqlite::{Connection, Row};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Open listings kept (LRU); an older one answers `Error::ListingClosed`.
const MAX_LISTINGS: usize = 4;
/// Anchors one `extend` finds: one bounded index-only scan of ~16k keys (2 in tests, so chained extends run).
const ANCHOR_PAGES: u64 = if cfg!(test) { 2 } else { 64 };

/// The sort key (every `Order` key, the unique last one included) of a page's first row.
type SortKey = Vec<Value>;

/// Anchors of one listing: `keys[i]` starts page `i + 1`; page 0 starts at the top.
struct Anchors {
    listing: Listing,
    /// The catalog generation the listing was opened at; pages of any other one are refused.
    generation: u64,
    order: Order,
    keys: Vec<SortKey>,
    /// The last scan reached the end: no anchor past `keys`.
    done: bool,
}

impl Anchors {
    /// `Some(None)` for page 0, `Some(Some(key))` for a later page, `None` past the end.
    fn start_of(&mut self, conn: &Connection, page: u64) -> Result<Option<Option<SortKey>>> {
        if page == 0 {
            return Ok(Some(None));
        }
        let index = usize::try_from(page - 1).unwrap_or(usize::MAX);
        while self.keys.len() <= index && !self.done {
            self.extend(conn)?;
        }
        Ok(self.keys.get(index).cloned().map(Some))
    }

    /// Reads keys only, from the last anchor through up to `ANCHOR_PAGES` pages after it.
    fn extend(&mut self, conn: &Connection) -> Result<()> {
        let seed = self.keys.last().cloned();
        let limit = (ANCHOR_PAGES + 1) * PAGE_ROWS;
        let (order, keys) = (&self.order, &mut self.keys);
        let width = order.keys.len();
        let mut i = 0_u64;
        let seen = order.scan(conn, &order.key_columns(), seed.as_deref(), limit, |row| {
            if i > 0 && i.is_multiple_of(PAGE_ROWS) {
                keys.push((0..width).map(|c| row.get(c)).collect::<rusqlite::Result<_>>()?);
            }
            i += 1;
            Ok(())
        })?;
        self.done = seen < limit;
        Ok(())
    }
}

/// The newest `MAX_LISTINGS` listings of one connection. The catalog generation is the writer's counter
/// (`OrbisDb::generation`), moved only by writes that change what listings show: a listing opened before a move is
/// closed, so its pages never mix rows of two catalogs (the UI reopens on `ListingClosed`).
pub(crate) struct Listings {
    next_id: u64,
    generation: Arc<AtomicU64>,
    open: VecDeque<(ListingId, Anchors)>,
}

impl Listings {
    pub(crate) fn new(generation: Arc<AtomicU64>) -> Self {
        Self { next_id: 0, generation, open: VecDeque::new() }
    }

    pub(crate) fn open(&mut self, conn: &Connection, listing: &Listing) -> Result<ListingInfo> {
        // Read before counting: a count newer than its generation only closes the listing sooner.
        let generation = self.generation.load(Ordering::Acquire);
        self.open.retain(|(_, a)| a.generation == generation);
        let total = match listing {
            Listing::Tracks(q) => crate::library_query::count(conn, q)?,
            Listing::Groups(kind) => crate::library_query::group_count(conn, *kind)?,
            Listing::Genres(cards) => super::genres::count(conn, *cards)?,
            Listing::Albums(q) => super::albums::count(conn, q)?,
            Listing::LikedAlbums(filter) => super::user::count_liked_albums(conn, filter)?,
            Listing::Artists(q) => super::artists::count(conn, q)?,
            Listing::Composers(q) => super::composers::count(conn, q)?,
            Listing::Compositions(q) => super::compositions::count(conn, q)?,
        };
        self.next_id += 1;
        let id = ListingId(self.next_id);
        if self.open.len() == MAX_LISTINGS {
            self.open.pop_front();
        }
        let anchors = Anchors { order: Order::of(listing), listing: listing.clone(), generation, keys: Vec::new(), done: false };
        self.open.push_back((id, anchors));
        Ok(ListingInfo { id, total, generation })
    }

    /// Rows of `page` of listing `id`, read with the columns `select` gives for its kind (`None`: wrong kind).
    pub(crate) fn page<T>(
        &mut self,
        conn: &Connection,
        id: ListingId,
        page: u64,
        select: impl FnOnce(&Listing) -> Option<String>,
        mut f: impl FnMut(&Row<'_>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let generation = self.generation.load(Ordering::Acquire);
        self.open.retain(|(_, a)| a.generation == generation);
        let at = self.open.iter().position(|(i, _)| *i == id).ok_or(Error::ListingClosed(id.0))?;
        // Most recently used last, so `open` evicts the coldest.
        self.open.make_contiguous()[at..].rotate_left(1);
        let Some((_, anchors)) = self.open.back_mut() else { return Err(Error::ListingClosed(id.0)) };
        let columns = select(&anchors.listing).ok_or(Error::ListingClosed(id.0))?;
        let Some(start) = anchors.start_of(conn, page)? else { return Ok(Vec::new()) };
        let mut rows = Vec::new();
        anchors.order.scan(conn, &columns, start.as_deref(), PAGE_ROWS, |r| {
            rows.push(f(r)?);
            Ok(())
        })?;
        Ok(rows)
    }
}
