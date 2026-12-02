//! The user-list pages' listings: the liked tracks' albums (newest-liked first) and a playlist's `(slot, id)` pages.

use super::Order;
use super::search::ANY_Q;
use crate::{OrbisStore, Result};
use orbis_types::library_query::{Listing, ListingId};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

/// Albums newest-liked first, then by key (the first is already unique: each like has its own position).
const KEYS: [(&str, bool); 2] = [("g.newest", true), ("g.key", false)];

/// The columns of a `GroupRow` of `LikedAlbums`: the lead is the newest-liked track of the album.
pub(super) const SELECT: &str = "g.key, g.name, g.n, 1, g.fid";

/// `FROM … WHERE 1` over the cards (`g.key`, `g.name`, `g.n`, `g.newest`, `g.fid`). SQLite takes the bare columns of
/// a `MAX()` group from the row holding the maximum, so the name and the lead id are the newest-liked track's.
fn cards_from(filtered: bool) -> String {
    let filter = if filtered { format!(" AND {ANY_Q}") } else { String::new() };
    format!(
        " FROM (SELECT tracks.album_key AS key, IIF(tracks.disp_sig IS NULL, tracks.album, tracks.disp_album) AS name, COUNT(*) AS n, \
                 MAX(likes.liked_at) AS newest, tracks.id AS fid \
               FROM likes CROSS JOIN tracks ON tracks.id = likes.track_id WHERE tracks.visible = 1{filter} GROUP BY tracks.album_key) g WHERE 1"
    )
}

pub(super) fn liked_albums(filter: &str) -> Order {
    let args = if filter.is_empty() { Vec::new() } else { vec![Value::from(filter.to_owned()); 4] };
    Order { from_where: cards_from(!filter.is_empty()), args, keys: KEYS.to_vec() }
}

pub(super) fn count_liked_albums(conn: &Connection, filter: &str) -> Result<u64> {
    let o = liked_albums(filter);
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*){}", o.from_where))?.query_row(params_from_iter(&o.args), |r| r.get(0))?;
    Ok(n as u64)
}

impl OrbisStore {
    /// `(slot, track id)` of page `page` of a playlist listing (`LibraryQuery::playlist`); empty past the end.
    pub fn slot_page(&self, id: ListingId, page: u64) -> Result<Vec<(u64, String)>> {
        let select = |l: &Listing| matches!(l, Listing::Tracks(q) if q.playlist.is_some()).then(|| "p.slot, tracks.id".to_owned());
        self.listings.borrow_mut().page(&self.conn, id, page, select, |r| Ok((r.get::<_, i64>(0)?.max(0) as u64, r.get(1)?)))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "user_tests.rs"]
mod tests;
