#![allow(clippy::unwrap_used)]
//! Ported from orbis-player@18944aa crates/ui/src/tracks/page_cache.rs (the `PageCache` tests), plus the source rules.

use super::page_cache::{MAX_PAGES, PageCache};
use super::page_source::{Landed, PageSource};
use super::track_cache::{MAX_TRACKS, TrackCache};
use orbis_types::library_query::{GroupKind, GroupRow, Listing, ListingId, ListingInfo, PAGE_ROWS};
use orbis_types::{QueryHandle, Track};
use std::path::PathBuf;

/// The pure logic never sends: a handle whose readers are gone.
fn closed() -> QueryHandle {
    QueryHandle(async_channel::bounded(1).0)
}

fn group(n: u64) -> GroupRow {
    GroupRow { key: n.to_string(), name: String::new(), track_count: 0, album_count: 0, lead_id: String::new() }
}

fn track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: String::new(),
        album: String::new(),
        artist: String::new(),
        genre: String::new(),
        duration: 180.0,
        sample_rate: 48_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: PathBuf::from("demo.flac"),
    }
}

fn info(id: u64, total: u64, generation: u64) -> ListingInfo {
    ListingInfo { id: ListingId(id), total, generation }
}

fn source() -> PageSource<GroupRow> {
    PageSource::new(Listing::Groups(GroupKind::Album), closed(), |p| &mut p.albums)
}

/// Sends the open and answers it.
fn open(src: &mut PageSource<GroupRow>, id: u64, total: u64, generation: u64) {
    let (seq, _) = src.begin_open().unwrap();
    src.opened(seq, Some(info(id, total, generation)));
}

fn key(src: &PageSource<GroupRow>, n: u64) -> Option<&str> {
    src.row(n).map(|g| g.key.as_str())
}

#[test]
fn stale_page_reply_is_dropped() {
    let mut src = source();
    open(&mut src, 1, 600, 7);
    let (seq1, id1, pages) = src.plan_pages(0..10).unwrap();
    assert_eq!(pages, vec![0, 1]);

    // A new sort: the old listing's reply is not stored and the pages are asked for again once it opens.
    src.set_listing(Listing::Groups(GroupKind::Artist));
    assert_eq!(src.paged(seq1, id1, 0, Some(vec![group(0)])), Landed::Drop);
    assert_eq!(key(&src, 0), None);
    let (seq2, _) = src.begin_open().unwrap();
    assert_eq!(src.opened(seq2, Some(info(2, 600, 7))), (false, Some((seq2, ListingId(2), vec![0, 1]))));

    // A catalog change: a reply read at the old generation is dropped too.
    assert!(src.invalidate());
    assert_eq!(src.paged(seq2, ListingId(2), 0, Some(vec![group(0)])), Landed::Drop);
    assert_eq!(key(&src, 0), None);
    let (seq3, _) = src.begin_open().unwrap();
    assert_eq!(src.opened(seq3, Some(info(3, 600, 8))).1, Some((seq3, ListingId(3), vec![0, 1])));
    assert_eq!(src.paged(seq3, ListingId(3), 0, Some(vec![group(0)])), Landed::Show);
    assert_eq!(key(&src, 0), Some("0"));
}

#[test]
fn lru_never_exceeds_64_pages() {
    let mut src = source();
    open(&mut src, 1, 1_000_000, 1);
    for page in 0..200 {
        let row = page * PAGE_ROWS;
        let Some((seq, id, pages)) = src.plan_pages(row..row + 1) else { continue };
        for p in pages {
            // Only the page on screen repaints; the prefetched margin pages land quietly.
            let landed = if p == page { Landed::Show } else { Landed::Drop };
            assert_eq!(src.paged(seq, id, p, Some(vec![group(p)])), landed);
        }
        assert!(src.page_count() <= MAX_PAGES);
    }
    assert_eq!(src.page_count(), MAX_PAGES);
    assert_eq!(key(&src, 199 * PAGE_ROWS), Some("199"));
}

#[test]
fn track_cache_never_exceeds_5000() {
    let mut cache = TrackCache::new(closed());
    let ids: Vec<String> = (0..6_000).map(|i| i.to_string()).collect();
    assert!(cache.queue(&ids[0]));
    assert!(ids[1..].iter().all(|id| !cache.queue(id)));
    assert!(!cache.queue(&ids[0]), "a pending id is asked for once");
    let (generation, sent) = cache.take_missing().unwrap();
    assert_eq!(sent, ids);
    assert!(cache.landed(generation, &sent, Some(sent.iter().map(|id| track(id)).collect())));
    assert_eq!(cache.len(), MAX_TRACKS);
    assert!(cache.cached("5999").is_some());

    // After a change, rows stay shown while their refresh is read, and the old reply is dropped.
    assert!(cache.invalidate());
    assert!(cache.queue("5999"));
    assert!(!cache.landed(generation, &sent, Some(vec![track("x")])));
    assert!(cache.cached("5999").is_some() && cache.cached("x").is_none());
}

#[test]
fn a_closed_listing_reopens_once_and_keeps_unchanged_pages() {
    let mut src = source();
    open(&mut src, 1, 600, 7);
    let (seq, id, _) = src.plan_pages(0..1).unwrap();
    assert_eq!(src.paged(seq, id, 0, Some(vec![group(0)])), Landed::Show);
    assert_eq!(src.paged(seq, id, 1, None), Landed::Reopen);
    let (seq2, _) = src.begin_open().unwrap();
    // Same generation: page 0 is still current, only page 1 is read again.
    assert_eq!(src.opened(seq2, Some(info(2, 600, 7))).1, Some((seq2, ListingId(2), vec![1])));
    assert_eq!(src.paged(seq2, ListingId(2), 1, None), Landed::Drop, "no reopen loop on a broken reader");
    assert_eq!(key(&src, 0), Some("0"));
}

#[test]
fn the_empty_state_waits_for_the_latest_open() {
    let mut src = source();
    assert_eq!(src.total(), None);
    open(&mut src, 1, 0, 1);
    assert!(src.is_empty());
    src.set_listing(Listing::Groups(GroupKind::Genre));
    assert!(!src.is_empty());
    assert_eq!(src.total(), Some(0), "the old count stays until the new one lands");
    let (seq, _) = src.begin_open().unwrap();
    assert!(src.begin_open().is_none(), "one open in flight");
    assert_eq!(src.opened(seq - 1, Some(info(9, 5, 1))), (false, None));
    assert!(src.opened(seq, Some(info(2, 5, 1))).0);
    assert_eq!(src.total(), Some(5));
}

#[test]
fn requests_mark_pages_pending_once() {
    let mut cache: PageCache<u64> = PageCache::default();
    assert_eq!(cache.request(0..300), vec![0, 1]);
    assert!(cache.request(0..300).is_empty());
    assert!(cache.insert(0, 1, vec![256]));
    assert_eq!(cache.get(256), Some(&256));
    assert_eq!(cache.get(0), None);
    assert!(!cache.insert(0, 5, vec![999]));
    assert_eq!(cache.get(5 * PAGE_ROWS), None);
    assert_eq!(cache.page_count(), 1);
}

#[test]
fn the_least_recent_pages_are_evicted_beyond_the_cap() {
    let mut cache: PageCache<u64> = PageCache::default();
    for page in 0..MAX_PAGES as u64 + 10 {
        if page == MAX_PAGES as u64 {
            assert!(cache.request(0..1).is_empty());
        }
        let row = page * PAGE_ROWS;
        assert_eq!(cache.request(row..row + 1), vec![page]);
        assert!(cache.insert(0, page, vec![page]));
    }
    assert_eq!(cache.page_count(), MAX_PAGES);
    assert_eq!(cache.get(0), Some(&0));
    assert_eq!(cache.get(PAGE_ROWS), None);
}

#[test]
fn late_pages_never_evict_the_wanted_ones() {
    let mut cache: PageCache<u64> = PageCache::default();
    assert_eq!(cache.request(0..1), vec![0]);
    assert!(cache.insert(0, 0, vec![0]));
    for page in 1..=MAX_PAGES as u64 {
        let row = page * PAGE_ROWS;
        assert_eq!(cache.request(row..row + 1), vec![page]);
    }
    assert!(cache.request(0..1).is_empty());
    for page in 1..=MAX_PAGES as u64 {
        assert!(!cache.insert(0, page, vec![page]));
    }
    assert_eq!(cache.page_count(), 1);
    assert_eq!(cache.get(0), Some(&0));
    assert_eq!(cache.request(PAGE_ROWS..PAGE_ROWS + 1), vec![1]);
    assert!(cache.insert(0, 1, vec![1]));
}

#[test]
fn a_new_listing_keeps_old_rows_until_replaced() {
    let mut cache: PageCache<&str> = PageCache::default();
    cache.reset(1);
    assert_eq!(cache.request(0..1), vec![0]);
    assert!(cache.insert(1, 0, vec!["a"]));
    cache.reset(2);
    assert_eq!(cache.get(0), Some(&"a"));
    assert_eq!(cache.request(0..1), vec![0]);
    assert!(!cache.insert(1, 0, vec!["b"]));
    assert_eq!(cache.get(0), Some(&"a"));
    assert!(cache.insert(2, 0, vec!["c"]));
    assert_eq!(cache.get(0), Some(&"c"));
}

#[test]
fn a_failed_page_is_requested_again() {
    let mut cache: PageCache<u64> = PageCache::default();
    cache.reset(2);
    assert_eq!(cache.request(0..1), vec![0]);
    cache.fail(1, 0);
    assert!(cache.request(0..1).is_empty());
    cache.fail(2, 0);
    assert_eq!(cache.request(0..1), vec![0]);
}

#[test]
fn stale_pages_never_push_the_cache_past_its_cap() {
    let mut cache: PageCache<u64> = PageCache::default();
    cache.reset(1);
    for page in 0..MAX_PAGES as u64 {
        let row = page * PAGE_ROWS;
        assert_eq!(cache.request(row..row + 1), vec![page]);
        assert!(cache.insert(1, page, vec![page]));
    }
    cache.reset(2);
    for page in 0..5 {
        let row = page * PAGE_ROWS;
        assert_eq!(cache.request(row..row + 1), vec![page]);
        assert!(cache.insert(2, page, vec![100 + page]));
    }
    assert_eq!(cache.page_count(), MAX_PAGES);
    assert_eq!(cache.get(0), Some(&100));
}

#[test]
fn prefetched_pages_off_screen_do_not_repaint() {
    let mut src = source();
    open(&mut src, 1, 600, 7);
    let (seq, id, pages) = src.plan_pages(0..10).unwrap();
    assert_eq!(pages, vec![0, 1]);
    assert_eq!(src.paged(seq, id, 1, Some(vec![group(1)])), Landed::Drop, "margin page");
    assert_eq!(src.paged(seq, id, 0, Some(vec![group(0)])), Landed::Show);
}
