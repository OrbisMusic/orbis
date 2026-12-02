//! The tracks of a few albums in album-page order, read once per catalog state: the Versions lab lines up the editions of
//! one album track by track, and library order is a catalog column, not something a track carries.

use super::LibraryPages;
use super::read_all::{album_tracks_query, read_query_tracks};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{QueryHandle, Track};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Albums kept; a lab shows a handful of editions.
const MAX_ALBUMS: usize = 16;
/// Tracks read per album (a box set is far smaller).
const MAX_ALBUM_TRACKS: u64 = 2_048;

pub struct AlbumOrders {
    albums: HashMap<String, Rc<Vec<Track>>>,
    /// The albums whose read was sent since the last catalog change.
    asked: HashSet<String>,
    queries: QueryHandle,
}

impl AlbumOrders {
    pub fn new(queries: QueryHandle) -> Self {
        Self { albums: HashMap::new(), asked: HashSet::new(), queries }
    }

    /// The album's tracks in album-page order, once read.
    pub fn get(&self, cluster_key: &str) -> Option<&Rc<Vec<Track>>> {
        self.albums.get(cluster_key)
    }

    /// The catalog changed: every album is read again on next use, and the last answers stay until then.
    pub(super) fn invalidate(&mut self) -> bool {
        self.asked.clear();
        !self.albums.is_empty()
    }

    /// Reads the album unless it was read since the last change; call (via `after_render`) while it is shown.
    pub fn want(&mut self, cluster_key: &str, cx: &mut Context<'_, OrbisApp>) {
        if !self.asked.insert(cluster_key.to_string()) {
            return;
        }
        let (queries, key) = (self.queries.clone(), cluster_key.to_string());
        cx.spawn(async move |this, cx| {
            let Some(tracks) = read_query_tracks(&queries, album_tracks_query(&key), MAX_ALBUM_TRACKS).await else { return };
            let _ = this.update(cx, |app, cx| {
                if pick(&mut app.pages).landed(key, tracks) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }

    fn landed(&mut self, cluster_key: String, tracks: Vec<Track>) -> bool {
        if self.albums.len() >= MAX_ALBUMS && !self.albums.contains_key(&cluster_key) {
            self.albums.clear();
        }
        let tracks = Rc::new(tracks);
        let same = self.albums.get(&cluster_key).is_some_and(|old| old.iter().map(|t| &t.id).eq(tracks.iter().map(|t| &t.id)));
        self.albums.insert(cluster_key, tracks);
        !same
    }
}

fn pick(pages: &mut LibraryPages) -> &mut AlbumOrders {
    &mut pages.album_orders
}
