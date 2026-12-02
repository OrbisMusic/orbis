//! The Composers and Compositions pages: their tracks are read from the catalog (`ClassicalTracks`) and grouped on a
//! background thread, so the UI thread only draws a finished grouping. The last grouping stays drawn until a newer lands.

use super::LibraryPages;
use crate::composers::logic::{ClassicalFilter, ClassicalGroup};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{QueryHandle, QueryRequest, Track};
use std::rc::Rc;

/// A grouping and the tracks its indices point into, in library order.
pub struct ClassicalSnapshot<G> {
    /// Moves with every landed grouping, so per-snapshot caches know when to rebuild.
    pub seq: u64,
    pub tracks: Vec<Track>,
    pub groups: Vec<G>,
}

/// What a grouping was made from: the page's filter, and the likes it reads only through the favourites filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassicalKey {
    pub filter: ClassicalFilter,
    pub liked_rev: u64,
}

pub struct Classical<G> {
    value: Option<Rc<ClassicalSnapshot<G>>>,
    /// Moves with every catalog change (`invalidate`).
    epoch: u64,
    /// The `(epoch, key)` of the last read sent; only its answer is taken.
    sent: Option<(u64, ClassicalKey)>,
    seq: u64,
    queries: QueryHandle,
    /// Where this source lives in `OrbisApp::pages`, for replies.
    pick: fn(&mut LibraryPages) -> &mut Self,
}

impl<G> Classical<G> {
    pub fn new(queries: QueryHandle, pick: fn(&mut LibraryPages) -> &mut Self) -> Self {
        Self { value: None, epoch: 0, sent: None, seq: 0, queries, pick }
    }

    /// The last grouping that landed; `None` before the first.
    pub fn get(&self) -> Option<&Rc<ClassicalSnapshot<G>>> {
        self.value.as_ref()
    }

    /// The catalog changed: the next `want` reads again. True when something is shown.
    pub(super) fn invalidate(&mut self) -> bool {
        self.epoch += 1;
        self.value.is_some()
    }

    /// Takes the answer to the read sent for `at`; true when what is shown changed.
    fn landed(&mut self, at: &(u64, ClassicalKey), tracks: Vec<Track>, groups: Vec<G>) -> bool {
        if self.sent.as_ref() != Some(at) {
            return false;
        }
        self.seq += 1;
        self.value = Some(Rc::new(ClassicalSnapshot { seq: self.seq, tracks, groups }));
        true
    }
}

impl<G: ClassicalGroup + Send + 'static> Classical<G> {
    /// Call (via `after_render`) while the page is shown: reads and groups again unless this catalog state and key were asked.
    pub fn want(&mut self, key: ClassicalKey, cx: &mut Context<'_, OrbisApp>) {
        let at = (self.epoch, key);
        if self.sent.as_ref() == Some(&at) {
            return;
        }
        self.sent = Some(at.clone());
        let (queries, pick) = (self.queries.clone(), self.pick);
        cx.spawn(async move |this, cx| {
            let classical_only = at.1.filter.classical_only;
            let Some(tracks) = queries.ask(|r| QueryRequest::ClassicalTracks(classical_only, r)).await else { return };
            let inputs = this.update(cx, |app, _| (app.session.liked.clone(), app.session.liked_works.clone(), app.classical_graph.clone()));
            let Ok((liked, liked_works, graph)) = inputs else { return };
            let filter = at.1.filter.clone();
            let (tracks, groups) = cx
                .background_executor()
                .spawn(async move {
                    let groups = G::build(&tracks, &liked, &liked_works, &graph, &filter);
                    (tracks, groups)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if pick(&mut app.pages).landed(&at, tracks, groups) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composers::logic::{CachedComposerGroup, ClassicalSort};

    fn at(epoch: u64) -> (u64, ClassicalKey) {
        let filter = ClassicalFilter {
            classical_only: true,
            focus_lossless: false,
            focus_hires: false,
            fav_only: false,
            sort: ClassicalSort::ByName,
            filter: String::new(),
        };
        (epoch, ClassicalKey { filter, liked_rev: 0 })
    }

    #[test]
    fn only_the_answer_to_the_last_read_is_taken() {
        let (tx, _rx) = async_channel::bounded(1);
        let mut c = Classical::<CachedComposerGroup>::new(QueryHandle(tx), |p| &mut p.composers);
        c.sent = Some(at(0));
        assert!(c.landed(&at(0), Vec::new(), Vec::new()));
        assert_eq!(c.get().map(|s| s.seq), Some(1));
        assert!(c.invalidate(), "a grouping is shown");
        c.sent = Some(at(1));
        assert!(!c.landed(&at(0), Vec::new(), Vec::new()), "read before the change: dropped");
        assert!(c.landed(&at(1), Vec::new(), Vec::new()));
        assert_eq!(c.get().map(|s| s.seq), Some(2));
    }
}
