//! What the user-list pages (favorites, playlists, smart playlists, listen later, bookmarks) read of the catalog besides
//! their rows: a set's summary by query (kept per catalog epoch), the smart editor's match count, and the sources
//! only they use (the liked albums, a playlist's rows with their slots, the add-track picker).

use super::LibraryPages;
use super::fetch::PageRow;
use super::page_source::PageSource;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::library_query::{GroupRow, LibraryQuery, Listing, ListingId};
use orbis_types::user_reads::{SetSummary, UserRead};
use orbis_types::{QueryHandle, QueryRequest, RuleGroup, SmartRules, Track};
use std::collections::HashMap;
use std::future::Future;

/// Summaries kept at once; a page asks for a handful (a header, a few listen-later items, a bookmark list).
const MAX_SUMMARIES: usize = 256;

/// One row of a playlist listing: the track and its slot in the playlist (a track in it twice is two rows).
pub struct SlotTrack {
    pub slot: u64,
    pub track: Track,
}

impl PageRow for SlotTrack {
    #[allow(clippy::manual_async_fn)]
    fn read_page(queries: QueryHandle, id: ListingId, page: u64) -> impl Future<Output = Option<Vec<Self>>> + 'static {
        async move {
            let slots = queries.ask(|r| QueryRequest::SlotPage(id, page, r)).await?;
            let ids: Vec<String> = slots.iter().map(|(_, id)| id.clone()).collect();
            let mut rows = queries.ask(|r| QueryRequest::Rows(ids, r)).await?.into_iter().peekable();
            // `Rows` leaves out an id the catalog lost between the two reads: its slot goes with it.
            Some(slots.into_iter().filter_map(|(slot, id)| rows.next_if(|t| t.id == id).map(|track| SlotTrack { slot, track })).collect())
        }
    }

    fn remember(rows: &[Self], cache: &mut super::TrackCache) {
        for r in rows {
            cache.remember(std::slice::from_ref(&r.track));
        }
    }
}

#[derive(Default)]
struct Entry {
    value: Option<SetSummary>,
    /// The epoch the last read was sent at: one read per epoch.
    asked: Option<u64>,
}

#[derive(Default)]
struct MatchCount {
    value: Option<u64>,
    asked: Option<(u64, RuleGroup)>,
}

pub struct UserPages {
    pub liked_albums: PageSource<GroupRow>,
    /// The add-track picker's matches (the playlist drawer, the tag picker): only one is open at a time.
    pub picker: PageSource<Track>,
    /// Hash of the playlists the writer took last (`LibraryPages::user_state_saved`).
    pub(super) playlists_sig: Option<u64>,
    /// Moves with every catalog or user-state change; summaries read at an older one are read again.
    epoch: u64,
    summaries: HashMap<LibraryQuery, Entry>,
    smart: MatchCount,
}

impl UserPages {
    pub(super) fn new(queries: &QueryHandle) -> Self {
        Self {
            liked_albums: PageSource::new(Listing::LikedAlbums(String::new()), queries.clone(), |p| &mut p.user.liked_albums),
            picker: PageSource::new(Listing::Tracks(LibraryQuery::default()), queries.clone(), |p| &mut p.user.picker),
            playlists_sig: None,
            epoch: 0,
            summaries: HashMap::new(),
            smart: MatchCount::default(),
        }
    }

    /// The catalog or the user state changed: sources reopen and summaries are read again on next use. True when
    /// something shown may be stale.
    pub(super) fn invalidate(&mut self) -> bool {
        self.epoch += 1;
        // Non-short-circuit `|`: every source must be marked.
        self.liked_albums.invalidate() | self.picker.invalidate()
    }

    /// Takes a summary read sent at `epoch`; true when what is shown changed.
    fn landed(&mut self, q: &LibraryQuery, epoch: u64, got: Option<SetSummary>) -> bool {
        let Some(got) = got.filter(|_| epoch == self.epoch) else { return false };
        let Some(entry) = self.summaries.get_mut(q) else { return false };
        entry.value.replace(got.clone()) != Some(got)
    }
}

impl LibraryPages {
    pub fn queries(&self) -> QueryHandle {
        self.cache.queries.clone()
    }

    /// The last summary read of `q`, kept through a change until the new one lands; `None` before the first answer.
    pub fn summary(&self, q: &LibraryQuery) -> Option<&SetSummary> {
        self.user.summaries.get(q)?.value.as_ref()
    }

    /// Reads `q`'s summary if none was sent since the last change; call (via `after_render`) while it is shown.
    pub fn want_summary(&mut self, q: LibraryQuery, cx: &mut Context<'_, OrbisApp>) {
        let epoch = self.user.epoch;
        if self.user.summaries.len() >= MAX_SUMMARIES
            && !self.user.summaries.contains_key(&q)
            && let Some(victim) = self.user.summaries.keys().next().cloned()
        {
            self.user.summaries.remove(&victim);
        }
        let entry = self.user.summaries.entry(q.clone()).or_default();
        if entry.asked.replace(epoch) == Some(epoch) {
            return;
        }
        let queries = self.queries();
        cx.spawn(async move |this, cx| {
            let got = queries.ask(|r| QueryRequest::User(UserRead::Summary(q.clone(), r))).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.user.landed(&q, epoch, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }

    /// Keeps a summary read outside the page flow (a bookmark about to be saved) as this change's answer for `q`.
    pub fn keep_summary(&mut self, q: LibraryQuery, summary: SetSummary) {
        let epoch = self.user.epoch;
        let entry = self.user.summaries.entry(q).or_default();
        entry.value = Some(summary);
        entry.asked = Some(epoch);
    }

    /// How many tracks the editor's rules matched at the last answer.
    pub fn smart_matches(&self) -> Option<u64> {
        self.user.smart.value
    }

    /// Counts the tracks matching `root` (the smart editor's "n match") if it changed since the last read; `last` is
    /// built only then.
    pub fn want_smart_matches(&mut self, root: &RuleGroup, last: impl FnOnce() -> Vec<(String, u64)>, now: u64, cx: &mut Context<'_, OrbisApp>) {
        let epoch = self.user.epoch;
        if self.user.smart.asked.as_ref().is_some_and(|(e, r)| *e == epoch && r == root) {
            return;
        }
        self.user.smart.asked = Some((epoch, root.clone()));
        let (queries, rules, last) = (self.queries(), SmartRules { root: root.clone(), ..SmartRules::default() }, last());
        cx.spawn(async move |this, cx| {
            let got = queries.ask(|reply| QueryRequest::User(UserRead::SmartCount { rules, last, now, reply })).await;
            let _ = this.update(cx, |app, cx| {
                let smart = &mut app.pages.user.smart;
                if epoch == app.pages.user.epoch && got.is_some() && std::mem::replace(&mut smart.value, got) != got {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }
}
