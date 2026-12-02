//! The open composer or work of the Composers and Compositions pages: the tracks of that one group, read from the catalog
//! (`ClassicalGroup`) when it opens. The pages' lists are `PageSource`s; only the group in view has its tracks in RAM.

use super::LibraryPages;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::classical_view::{ClassicalGroupRows, ClassicalKind, ClassicalQuery};
use orbis_types::{QueryHandle, QueryRequest, Track};
use std::rc::Rc;

/// One group's tracks in library order.
pub struct GroupTracks {
    pub key: String,
    /// Moves with every landed read, so per-group caches know when to rebuild.
    pub seq: u64,
    pub tracks: Vec<Track>,
    /// A work's place in the Compositions list it was read with.
    pub rank: Option<u64>,
}

pub struct OpenGroup {
    kind: ClassicalKind,
    value: Option<Rc<GroupTracks>>,
    /// Moves with every catalog change (`invalidate`).
    epoch: u64,
    /// The `(epoch, query, key)` of the last read sent; only its answer is taken.
    sent: Option<(u64, ClassicalQuery, String)>,
    seq: u64,
    queries: QueryHandle,
    /// Where this source lives in `OrbisApp::pages`, for replies.
    pick: fn(&mut LibraryPages) -> &mut Self,
}

impl OpenGroup {
    pub fn new(kind: ClassicalKind, queries: QueryHandle, pick: fn(&mut LibraryPages) -> &mut Self) -> Self {
        Self { kind, value: None, epoch: 0, sent: None, seq: 0, queries, pick }
    }

    /// The last read of group `key`; `None` before it lands (and while another group is read).
    pub fn get(&self, key: &str) -> Option<&Rc<GroupTracks>> {
        self.value.as_ref().filter(|g| g.key == key)
    }

    /// The catalog changed: the next `want` reads again. True when something is shown.
    pub(super) fn invalidate(&mut self) -> bool {
        self.epoch += 1;
        self.value.is_some()
    }

    /// Takes the answer to the read sent for `at`; true when what is shown changed.
    fn landed(&mut self, at: &(u64, ClassicalQuery, String), rows: ClassicalGroupRows) -> bool {
        if self.sent.as_ref() != Some(at) {
            return false;
        }
        self.seq += 1;
        self.value = Some(Rc::new(GroupTracks { key: at.2.clone(), seq: self.seq, tracks: rows.tracks, rank: rows.rank }));
        true
    }

    /// Call (via `after_render`) while group `key` is open: reads it unless this catalog state, query and key were asked.
    /// A composer's tracks do not depend on the list's filters, a work's place in the list does.
    pub fn want(&mut self, query: ClassicalQuery, key: String, cx: &mut Context<'_, OrbisApp>) {
        let query = if self.kind == ClassicalKind::Composer { query.scope_only() } else { query };
        let at = (self.epoch, query, key);
        if self.sent.as_ref() == Some(&at) {
            return;
        }
        self.sent = Some(at.clone());
        let (queries, pick, kind) = (self.queries.clone(), self.pick, self.kind);
        cx.spawn(async move |this, cx| {
            let Some(rows) = queries.ask(|r| QueryRequest::ClassicalGroup(kind, at.1.clone(), at.2.clone(), r)).await else { return };
            let _ = this.update(cx, |app, cx| {
                if pick(&mut app.pages).landed(&at, rows) {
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

    fn at(epoch: u64, key: &str) -> (u64, ClassicalQuery, String) {
        (epoch, ClassicalQuery::default(), key.into())
    }

    #[test]
    fn only_the_answer_to_the_last_read_is_taken() {
        let (tx, _rx) = async_channel::bounded(1);
        let mut c = OpenGroup::new(ClassicalKind::Composer, QueryHandle(tx), |p| &mut p.composer_group);
        c.sent = Some(at(0, "bach"));
        assert!(c.landed(&at(0, "bach"), ClassicalGroupRows::default()));
        assert_eq!(c.get("bach").map(|g| g.seq), Some(1));
        assert!(c.get("mozart").is_none(), "another group is not this one");
        assert!(c.invalidate(), "a group is shown");
        c.sent = Some(at(1, "bach"));
        assert!(!c.landed(&at(0, "bach"), ClassicalGroupRows::default()), "read before the change: dropped");
        assert!(c.landed(&at(1, "bach"), ClassicalGroupRows::default()));
        assert_eq!(c.get("bach").map(|g| g.seq), Some(2));
    }
}
