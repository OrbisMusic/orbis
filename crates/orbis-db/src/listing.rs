//! Keyset pages over the catalog (R12): a page starts at the sort key of its first row, found by index-only
//! scans from the nearest known anchor (`anchors`), and is read with index seeks from there, never `OFFSET`.

pub(crate) mod albums;
mod alpha;
mod anchors;
pub(crate) mod artists;
mod classical;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod classical_tests;
pub(crate) mod composers;
pub(crate) mod compositions;
mod genre_facts;
mod genres;
mod home;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod plan_tests;
pub(crate) mod search;
#[cfg(test)]
mod tests;
mod user;

pub(crate) use anchors::Listings;

use crate::library_query::{GROUP_KEYS, from_where, group_row, group_select, groups_from, order_clause, sort_keys};
use crate::{OrbisStore, Result};
use orbis_types::classical_view::WorkRow;
use orbis_types::library_query::{GroupKind, GroupRow, Listing, ListingId, ListingInfo};
use orbis_types::{LibraryFacets, Track};
use rusqlite::types::Value;
use rusqlite::{Connection, Row, params_from_iter};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// One listing's rows: `FROM … WHERE …`, its parameters, and its sort keys `(expression, descending)`, the last
/// one unique.
pub(crate) struct Order {
    from_where: String,
    args: Vec<Value>,
    keys: Vec<(&'static str, bool)>,
}

impl Order {
    pub(crate) fn of(listing: &Listing) -> Self {
        match listing {
            Listing::Tracks(q) => {
                let (from_where, args) = from_where(q);
                Self { from_where, args, keys: sort_keys(q) }
            }
            Listing::Groups(kind) => Self { from_where: groups_from(*kind), args: Vec::new(), keys: GROUP_KEYS.to_vec() },
            Listing::Genres(cards) => genres::order(*cards),
            Listing::Albums(q) => albums::order(q),
            Listing::LikedAlbums(filter) => user::liked_albums(filter),
            Listing::Artists(q) => artists::order(q),
            Listing::Composers(q) => composers::order(q),
            Listing::Compositions(q) => compositions::order(q),
        }
    }

    pub(crate) fn key_columns(&self) -> String {
        self.keys.iter().map(|(e, _)| *e).collect::<Vec<_>>().join(", ")
    }

    /// The seek conditions after the filter, one per level: the first level keeps every key equal to the anchor and
    /// the last at or after it, each next level one equal key fewer and the next strictly after. Mixed directions
    /// rule out one row-value seek; each level is one range on the listing's sort index.
    /// Each level orders by the keys it does not pin, so the planner sees the index order.
    fn levels(&self) -> Vec<(String, String)> {
        let n = self.keys.len();
        (0..n)
            .rev()
            .map(|j| {
                let mut seek: String = self.keys[..j].iter().map(|(e, _)| format!(" AND {e} = ?")).collect();
                let (e, desc) = self.keys[j];
                let op = match (desc, j + 1 == n) {
                    (false, true) => ">=",
                    (false, false) => ">",
                    (true, true) => "<=",
                    (true, false) => "<",
                };
                seek.push_str(&format!(" AND {e} {op} ?"));
                (seek, order_clause(&self.keys[j..]))
            })
            .collect()
    }

    #[allow(clippy::wrong_self_convention)]
    fn from_top(&self) -> Vec<(String, String)> {
        vec![(String::new(), order_clause(&self.keys))]
    }

    fn sql(&self, select: &str, seek: &str, order: &str) -> String {
        format!("SELECT {select}{}{seek}{order} LIMIT ?", self.from_where)
    }

    /// Every statement `scan` can run for `select`: from the top, then each seek level.
    #[cfg(test)]
    pub(crate) fn statements(&self, select: &str) -> Vec<String> {
        self.from_top().into_iter().chain(self.levels()).map(|(seek, order)| self.sql(select, &seek, &order)).collect()
    }

    /// Feeds up to `limit` rows of `select` in order, from the row whose key is `start` (inclusive) or from the
    /// top, to `f`; returns how many it fed.
    pub(crate) fn scan(&self, conn: &Connection, select: &str, start: Option<&[Value]>, limit: u64, mut f: impl FnMut(&Row<'_>) -> Result<()>) -> Result<u64> {
        let levels = if start.is_some() { self.levels() } else { self.from_top() };
        let mut seen = 0;
        for (n, (seek, order)) in levels.iter().enumerate() {
            if seen >= limit {
                break;
            }
            let key = start.map_or(&[][..], |k| &k[..k.len() - n]);
            let left = Value::Integer(i64::try_from(limit - seen).unwrap_or(i64::MAX));
            let mut stmt = conn.prepare_cached(&self.sql(select, seek, order))?;
            let mut rows = stmt.query(params_from_iter(self.args.iter().chain(key).chain([&left])))?;
            while let Some(row) = rows.next()? {
                seen += 1;
                f(row)?;
            }
        }
        Ok(seen)
    }
}

/// Visible tracks per resolved genre: a scan of the covering `idx_cards_genre` (no track row), grouped by a sort.
pub(crate) const GENRE_FACETS: &str = "SELECT COALESCE(genre_resolved, ''), COUNT(*) FROM tracks WHERE visible = 1 GROUP BY 1";

/// Catalog columns of a `Track` as the UI shows it: the display columns once `catalog::display` computed the row.
const ROW_SQL: &str = "SELECT id, IIF(disp_sig IS NULL, title, disp_title), IIF(disp_sig IS NULL, album, disp_album), \
     IIF(disp_sig IS NULL, artist, disp_artist), genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, \
     IIF(disp_sig IS NULL, cover_path, disp_cover), audio_path, disp_sig IS NULL \
     FROM tracks WHERE id IN (SELECT value FROM json_each(?1))";

/// The catalog rows of `ids` that also match `filter` (`""` or `" AND …"`), in the order of `ids` (duplicates kept);
/// ids without such a row are left out.
pub(crate) fn track_rows(conn: &Connection, ids: &[String], filter: &str) -> Result<Vec<Track>> {
    let mut stmt = conn.prepare_cached(&format!("{ROW_SQL}{filter}"))?;
    let found = stmt.query_map([serde_json::to_string(ids)?], |r| {
        let mut t = Track {
            id: r.get(0)?,
            title: r.get(1)?,
            album: r.get(2)?,
            artist: r.get(3)?,
            genre: r.get(4)?,
            duration: r.get(5)?,
            sample_rate: r.get(6)?,
            bit_depth: r.get(7)?,
            format: r.get(8)?,
            is_lossy: r.get(9)?,
            is_dsd: r.get(10)?,
            wave: Vec::new(),
            cover_path: r.get::<_, Option<String>>(11)?.map(PathBuf::from),
            audio_path: PathBuf::from(r.get::<_, String>(12)?),
        };
        // Like `catalog::display`: raw titles get their capitalization; computed ones already have it.
        if r.get(13)? {
            crate::scanner::capitalize_words(&mut t.title);
        }
        Ok((t.id.clone(), t))
    })?;
    let by_id: HashMap<String, Track> = found.collect::<rusqlite::Result<_>>()?;
    Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
}

impl OrbisStore {
    /// Opens a listing (LRU of the newest few); its pages are read with `track_page` / `group_page`.
    pub fn open_listing(&self, listing: &Listing) -> Result<ListingInfo> {
        self.listings.borrow_mut().open(&self.conn, listing)
    }

    /// Track ids of page `page` (up to `PAGE_ROWS`); empty past the end. An album grid's rows are its lead tracks.
    pub fn track_page(&self, id: ListingId, page: u64) -> Result<Vec<String>> {
        let select = |l: &Listing| match l {
            Listing::Tracks(_) => Some("tracks.id".to_owned()),
            Listing::Albums(_) => Some("g.lid".to_owned()),
            _ => None,
        };
        self.listings.borrow_mut().page(&self.conn, id, page, select, |r| Ok(r.get(0)?))
    }

    /// Cards of page `page` of a grid listing (up to `PAGE_ROWS`); empty past the end.
    pub fn group_page(&self, id: ListingId, page: u64) -> Result<Vec<GroupRow>> {
        let select = |l: &Listing| match l {
            Listing::Groups(kind) => Some(group_select(*kind)),
            Listing::Genres(_) => Some(group_select(GroupKind::Genre)),
            Listing::LikedAlbums(_) => Some(user::SELECT.to_owned()),
            Listing::Artists(_) => Some(group_select(GroupKind::Artist)),
            Listing::Albums(_) => Some("g.key, g.album, g.n, 1, g.lid".to_owned()),
            Listing::Composers(q) => Some(composers::select(q)),
            Listing::Tracks(_) | Listing::Compositions(_) => None,
        };
        self.listings.borrow_mut().page(&self.conn, id, page, select, |r| Ok(group_row(r)?))
    }

    /// Rows of page `page` of a Compositions listing (up to `PAGE_ROWS`); empty past the end.
    pub fn work_page(&self, id: ListingId, page: u64) -> Result<Vec<WorkRow>> {
        let select = |l: &Listing| match l {
            Listing::Compositions(q) => Some(compositions::select(q)),
            _ => None,
        };
        self.listings.borrow_mut().page(&self.conn, id, page, select, |r| Ok(compositions::work_row(r)?))
    }

    /// The catalog rows of `ids`, in the order of `ids`; ids without a row are left out.
    pub fn rows(&self, ids: &[String]) -> Result<Vec<Track>> {
        track_rows(&self.conn, ids, "")
    }

    /// First item offset per `#`, `A–Z` bucket for an alphabetical Albums or Artists listing.
    pub fn alpha_index(&self, target: &orbis_types::alpha::AlphaTarget) -> Result<orbis_types::alpha::AlphaIndex> {
        alpha::alpha_index(&self.conn, target)
    }

    /// The visible library's size, its tracks per format (upper-cased, by name) and its 10 largest resolved genres,
    /// as the Tracks page's Focus panel counted them, and its album editions. `lower(format)` groups on the format sort index.
    pub fn library_facets(&self) -> Result<LibraryFacets> {
        let mut formats = BTreeMap::<String, u64>::new();
        let mut stmt = self.conn.prepare_cached("SELECT lower(format), COUNT(*) FROM tracks WHERE visible = 1 GROUP BY lower(format)")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (format, n) = row?;
            *formats.entry(format.to_uppercase()).or_default() += n as u64;
        }
        let mut stmt = self.conn.prepare_cached(GENRE_FACETS)?;
        let mut genres = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        genres.truncate(10);
        let albums = crate::library_query::group_count(&self.conn, orbis_types::library_query::GroupKind::Album)?;
        Ok(LibraryFacets { total: formats.values().sum(), formats: formats.into_iter().collect(), genres, albums })
    }
}
