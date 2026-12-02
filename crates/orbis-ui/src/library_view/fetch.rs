//! Sends the reads of `PageSource` and `TrackCache` to the catalog readers and hands the replies back on the UI thread.
//! Only a wanted page or a new row count repaints, and only the stage.

use super::LibraryPages;
use super::page_source::{Landed, PageSource};
use super::track_cache::TrackCache;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::classical_view::WorkRow;
use orbis_types::library_query::{GroupRow, ListingId};
use orbis_types::{QueryHandle, QueryRequest, Track};
use std::future::Future;
use std::ops::Range;

/// A row type a listing pages through, and how one page of it is read.
pub trait PageRow: Sized + 'static {
    fn read_page(queries: QueryHandle, id: ListingId, page: u64) -> impl Future<Output = Option<Vec<Self>>> + 'static;
    /// Keeps a landed page's track rows in the rows by id too.
    fn remember(_rows: &[Self], _cache: &mut TrackCache) {}
}

impl PageRow for Track {
    #[allow(clippy::manual_async_fn)]
    fn read_page(queries: QueryHandle, id: ListingId, page: u64) -> impl Future<Output = Option<Vec<Self>>> + 'static {
        async move {
            let ids = queries.ask(|r| QueryRequest::TrackPage(id, page, r)).await?;
            queries.ask(|r| QueryRequest::Rows(ids, r)).await
        }
    }

    fn remember(rows: &[Self], cache: &mut TrackCache) {
        cache.remember(rows);
    }
}

impl PageRow for GroupRow {
    #[allow(clippy::manual_async_fn)]
    fn read_page(queries: QueryHandle, id: ListingId, page: u64) -> impl Future<Output = Option<Vec<Self>>> + 'static {
        async move { queries.ask(|r| QueryRequest::GroupPage(id, page, r)).await }
    }
}

impl PageRow for WorkRow {
    #[allow(clippy::manual_async_fn)]
    fn read_page(queries: QueryHandle, id: ListingId, page: u64) -> impl Future<Output = Option<Vec<Self>>> + 'static {
        async move { queries.ask(|r| QueryRequest::WorkPage(id, page, r)).await }
    }
}

impl<T: PageRow> PageSource<T> {
    /// Call from every render of the list with the rows on screen (`0..0` before the count is known): opens the listing
    /// on first use or after a change, and reads the pages around `rows` that are missing.
    pub fn want(&mut self, rows: Range<u64>, cx: &mut Context<'_, OrbisApp>) {
        self.open(cx);
        if let Some((seq, id, pages)) = self.plan_pages(rows) {
            self.read(seq, id, pages, cx);
        }
    }

    fn open(&mut self, cx: &mut Context<'_, OrbisApp>) {
        let Some((seq, listing)) = self.begin_open() else { return };
        let (queries, pick) = (self.queries.clone(), self.pick);
        cx.spawn(async move |this, cx| {
            let info = queries.ask(|r| QueryRequest::Open(listing, r)).await;
            // An error means the app is gone.
            let _ = this.update(cx, |app, cx| {
                let src = pick(&mut app.pages);
                let (repaint, read) = src.opened(seq, info);
                if let Some((seq, id, pages)) = read {
                    src.read(seq, id, pages, cx);
                }
                if repaint {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }

    fn read(&self, seq: u64, id: ListingId, pages: Vec<u64>, cx: &mut Context<'_, OrbisApp>) {
        for page in pages {
            let (queries, pick) = (self.queries.clone(), self.pick);
            cx.spawn(async move |this, cx| {
                let rows = T::read_page(queries, id, page).await;
                let _ = this.update(cx, |app, cx| {
                    if let Some(rows) = &rows {
                        T::remember(rows, &mut app.pages.cache);
                    }
                    let landed = pick(&mut app.pages).paged(seq, id, page, rows);
                    match landed {
                        Landed::Show => app.invalidate(Dirty::Library, cx),
                        Landed::Reopen => pick(&mut app.pages).open(cx),
                        Landed::Drop => {}
                    }
                });
            })
            .detach();
        }
    }
}

/// From a render, which sees only `&OrbisApp`: runs `f` on the pages once this frame is built (set listings, `want`
/// rows). Nothing repaints unless a read it starts lands rows on screen.
pub fn after_render(cx: &mut Context<'_, OrbisApp>, f: impl FnOnce(&mut LibraryPages, &mut Context<'_, OrbisApp>) + 'static) {
    let this = cx.entity();
    cx.defer(move |cx| this.update(cx, |app, cx| f(&mut app.pages, cx)));
}

impl TrackCache {
    /// The catalog row of `id`; `None` while it is read (draw a placeholder). Misses of one frame go out as one read.
    pub fn get(&mut self, id: &str, cx: &mut Context<'_, OrbisApp>) -> Option<&Track> {
        if self.queue(id) {
            // Runs after this frame, so every miss of the frame is in one batch.
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |app, cx| app.pages.cache.flush(cx));
            })
            .detach();
        }
        self.cached(id)
    }

    /// Reads the rows renders looked up (`lookup`) since the last call; the event loop calls it once per wake.
    pub fn ask_looked_up(&mut self, cx: &mut Context<'_, OrbisApp>) {
        if self.queue_looked_up() {
            self.flush(cx);
        }
    }

    fn flush(&mut self, cx: &mut Context<'_, OrbisApp>) {
        let Some((generation, ids)) = self.take_missing() else { return };
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let rows = queries.ask(|r| QueryRequest::Rows(ids.clone(), r)).await;
            let _ = this.update(cx, |app, cx| {
                // Rows by id show on pages and in the player (the current track).
                if app.pages.cache.landed(generation, &ids, rows) {
                    app.invalidate_each([Dirty::Library, Dirty::Track], cx);
                    app.notify_other_windows(cx);
                }
            });
        })
        .detach();
    }
}
