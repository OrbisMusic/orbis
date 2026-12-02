//! The Album wall widgets' tiles: recent or favourite albums, found by reading the rows of a bounded run of track ids
//! and the first row of each album, so a widget never needs the library in RAM.

use super::read_all::{album_tracks_query, read_query_tracks};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{QueryHandle, QueryRequest, Track};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// Rows read per request while looking for distinct albums.
const CHUNK: usize = 200;
/// Library rows the "top up" scans for albums when history is short.
const TOP_UP_ROWS: u64 = 200;

/// One cover of the wall: the album's key, the album name and the cover of its first track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallTile {
    pub key: String,
    pub cover: Option<PathBuf>,
    pub album: String,
}

/// What the tiles were made from; a change rebuilds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallKey {
    pub favorites: bool,
    pub n: usize,
    pub history: usize,
    pub liked: usize,
}

struct Entry {
    key: WallKey,
    epoch: u64,
    tiles: Rc<Vec<WallTile>>,
}

pub struct AlbumWall {
    /// By `(favorites, n)`: widgets of both kinds can be on screen together.
    entries: HashMap<(bool, usize), Entry>,
    /// Moves with every catalog change.
    epoch: u64,
    queries: QueryHandle,
}

impl AlbumWall {
    pub fn new(queries: QueryHandle) -> Self {
        Self { entries: HashMap::new(), epoch: 0, queries }
    }

    /// The tiles read for this kind of wall (empty before the first read).
    pub fn tiles(&self, favorites: bool, n: usize) -> Rc<Vec<WallTile>> {
        self.entries.get(&(favorites, n)).map_or_else(Rc::default, |e| Rc::clone(&e.tiles))
    }

    /// True when these tiles were not read yet for this catalog state.
    pub fn needs(&self, key: &WallKey) -> bool {
        self.entries.get(&(key.favorites, key.n)).is_none_or(|e| e.key != *key || e.epoch != self.epoch)
    }

    pub(super) fn invalidate(&mut self) -> bool {
        self.epoch += 1;
        !self.entries.is_empty()
    }

    /// Reads the tiles: the albums of `ids` (most relevant first) in order, then, when `top_up`, the first library albums.
    pub fn want(&mut self, key: WallKey, ids: Vec<String>, top_up: bool, cx: &mut Context<'_, OrbisApp>) {
        let slot = (key.favorites, key.n);
        // Marked now with the old tiles, so the read is sent once; its answer replaces them.
        let kept = self.entries.get(&slot).map_or_else(Rc::default, |e| Rc::clone(&e.tiles));
        self.entries.insert(slot, Entry { key: key.clone(), epoch: self.epoch, tiles: kept });
        let (queries, epoch) = (self.queries.clone(), self.epoch);
        cx.spawn(async move |this, cx| {
            let Some(tiles) = read_tiles(&queries, &ids, key.n, top_up).await else { return };
            let _ = this.update(cx, |app, cx| {
                if app.pages.wall.landed(&key, epoch, tiles) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }

    fn landed(&mut self, key: &WallKey, epoch: u64, tiles: Vec<WallTile>) -> bool {
        let Some(e) = self.entries.get_mut(&(key.favorites, key.n)).filter(|e| epoch == self.epoch && e.key == *key && e.epoch == epoch) else {
            return false;
        };
        let changed = *e.tiles != tiles;
        e.tiles = Rc::new(tiles);
        changed
    }
}

/// Adds the cluster keys of `rows` to `keys` (distinct, in order) until there are `n`.
fn add_keys(keys: &mut Vec<String>, rows: &[Track], n: usize) {
    for t in rows {
        let key = t.cluster_key();
        if keys.len() < n && !keys.contains(&key) {
            keys.push(key);
        }
    }
}

async fn read_tiles(queries: &QueryHandle, ids: &[String], n: usize, top_up: bool) -> Option<Vec<WallTile>> {
    let mut keys: Vec<String> = Vec::new();
    for chunk in ids.chunks(CHUNK) {
        if keys.len() >= n {
            break;
        }
        add_keys(&mut keys, &queries.ask(|r| QueryRequest::Rows(chunk.to_vec(), r)).await?, n);
    }
    if top_up && keys.len() < n {
        let first = LibraryQuery { sort: QuerySort::Index, ..LibraryQuery::default() };
        add_keys(&mut keys, &read_query_tracks(queries, first, TOP_UP_ROWS).await?, n);
    }
    let mut tiles = Vec::with_capacity(keys.len());
    for key in keys {
        if let Some(lead) = read_query_tracks(queries, album_tracks_query(&key), 1).await?.into_iter().next() {
            tiles.push(WallTile { cover: lead.cover_path, album: lead.album, key });
        }
    }
    Some(tiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(history: usize) -> WallKey {
        WallKey { favorites: false, n: 4, history, liked: 0 }
    }

    #[test]
    fn tiles_are_read_once_per_state_and_a_stale_answer_is_dropped() {
        let mut w = AlbumWall::new(QueryHandle(async_channel::bounded(1).0));
        assert!(w.needs(&key(0)));
        w.entries.insert((false, 4), Entry { key: key(0), epoch: 0, tiles: Rc::default() });
        assert!(!w.needs(&key(0)), "asked");
        assert!(w.needs(&key(1)), "history moved");
        w.invalidate();
        assert!(w.needs(&key(0)), "catalog changed");
        let tile = WallTile { key: "k".into(), cover: None, album: "A".into() };
        assert!(!w.landed(&key(0), 0, vec![tile.clone()]), "read before the change: dropped");
        w.entries.insert((false, 4), Entry { key: key(0), epoch: 1, tiles: Rc::default() });
        assert!(w.landed(&key(0), 1, vec![tile.clone()]));
        assert!(!w.landed(&key(0), 1, vec![tile]), "the same answer repaints nothing");
    }
}
