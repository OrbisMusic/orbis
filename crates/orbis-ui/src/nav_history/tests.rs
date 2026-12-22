use super::*;

use super::{NavFocus, NavLocation};

fn loc(nav: ActiveNav, d: Option<&str>) -> NavLocation {
    NavLocation { nav, detail: d.map(String::from), focus: NavFocus::default() }
}

fn back(h: &mut NavHistory) -> Option<NavLocation> {
    h.find(true, |_| true).and_then(|i| h.jump(i))
}

#[test]
fn history_back_forward_and_branch_truncation() {
    let mut h = NavHistory::default();
    h.record(loc(ActiveNav::Home, None));
    h.record(loc(ActiveNav::Albums, None));
    h.record(loc(ActiveNav::Albums, None));
    h.record(loc(ActiveNav::Albums, Some("x")));
    assert_eq!(back(&mut h), Some(loc(ActiveNav::Albums, None)));
    h.record(loc(ActiveNav::Albums, None)); // landing on the cursor is a no-op
    assert!(h.can_forward());
    assert_eq!(back(&mut h), Some(loc(ActiveNav::Home, None)));
    assert!(!h.can_back());
    h.record(loc(ActiveNav::Queue, None)); // new visit drops the forward branch
    assert!(!h.can_forward());
    assert_eq!(back(&mut h), Some(loc(ActiveNav::Home, None)));
}

#[test]
fn history_skips_deleted_pages_without_moving_on_failure() {
    let mut h = NavHistory::default();
    for n in [ActiveNav::Home, ActiveNav::Playlist("gone".into()), ActiveNav::Queue] {
        h.record(loc(n, None));
    }
    let alive = |l: &NavLocation| !matches!(l.nav, ActiveNav::Playlist(_));
    assert_eq!(h.find(true, alive).and_then(|i| h.jump(i)), Some(loc(ActiveNav::Home, None)));
    assert_eq!(h.find(false, alive).and_then(|i| h.jump(i)), Some(loc(ActiveNav::Queue, None)));
    assert_eq!(h.find(false, alive), None);
    assert!(h.can_back()); // a failed search leaves the cursor in place
}

#[test]
fn routes_round_trip() {
    // Every variant: this match stops compiling when a page is added, so `parse` cannot be forgotten.
    let all = |n: &ActiveNav| match n {
        ActiveNav::Home
        | ActiveNav::Search
        | ActiveNav::Genres
        | ActiveNav::ListenLater
        | ActiveNav::Tags
        | ActiveNav::Queue
        | ActiveNav::History
        | ActiveNav::Albums
        | ActiveNav::Artists
        | ActiveNav::Tracks
        | ActiveNav::Favorites
        | ActiveNav::Composers
        | ActiveNav::Compositions
        | ActiveNav::LiveRadio
        | ActiveNav::Playlist(_)
        | ActiveNav::Settings
        | ActiveNav::Bookmarks
        | ActiveNav::MadeForYou
        | ActiveNav::Mix(_) => (),
    };
    let navs = [
        ActiveNav::Home,
        ActiveNav::Search,
        ActiveNav::Genres,
        ActiveNav::ListenLater,
        ActiveNav::Tags,
        ActiveNav::Queue,
        ActiveNav::History,
        ActiveNav::Albums,
        ActiveNav::Artists,
        ActiveNav::Tracks,
        ActiveNav::Favorites,
        ActiveNav::Composers,
        ActiveNav::Compositions,
        ActiveNav::LiveRadio,
        ActiveNav::Playlist("afterdark".into()),
        ActiveNav::Settings,
        ActiveNav::Bookmarks,
        ActiveNav::MadeForYou,
        ActiveNav::Mix("discover".into()),
    ];
    assert_eq!(navs.len(), 19, "add the new variant to `navs` too");
    for n in navs {
        all(&n);
        let is_pl = matches!(n, ActiveNav::Playlist(_) | ActiveNav::Mix(_));
        for d in [None, Some("nara ellis/in bloom")] {
            let l = NavLocation { nav: n.clone(), detail: if is_pl { None } else { d.map(String::from) }, focus: NavFocus::default() };
            assert_eq!(NavLocation::parse(&l.route()), Some(l));
        }
    }
    assert_eq!(NavLocation::parse("nope"), None);
    assert_eq!(NavLocation::parse("playlist"), None);
    assert_eq!(NavLocation::parse("mix"), None);

    let focused = NavLocation {
        nav: ActiveNav::Tracks,
        detail: None,
        focus: NavFocus { format: Some("FLAC".into()), genre: Some("Pop / Rock".into()), min_rating: 4, lossless: false, hires: false },
    };
    assert_eq!(NavLocation::parse(&focused.route()), Some(focused));

    let classical = NavLocation { nav: ActiveNav::Composers, detail: None, focus: NavFocus { lossless: true, hires: true, ..Default::default() } };
    assert_eq!(NavLocation::parse(&classical.route()), Some(classical));

    let q_detail = NavLocation { nav: ActiveNav::Albums, detail: Some("What's Going On?".into()), focus: NavFocus::default() };
    assert_eq!(NavLocation::parse(&q_detail.route()), Some(q_detail));
}

#[test]
fn history_preserves_scroll_offset_on_back_and_forward() {
    let mut h = NavHistory::default();
    h.record(loc(ActiveNav::Albums, None));
    h.current_scroll().set_offset(gpui::point(gpui::px(0.0), gpui::px(-420.0)));
    h.current_base().set(7);

    h.record(loc(ActiveNav::Albums, Some("album-a")));
    assert_eq!(h.current_scroll().offset(), gpui::Point::default());
    assert_eq!(h.current_base().get(), 0);
    h.current_scroll().set_offset(gpui::point(gpui::px(0.0), gpui::px(-150.0)));

    assert_eq!(back(&mut h), Some(loc(ActiveNav::Albums, None)));
    assert_eq!(h.current_scroll().offset(), gpui::point(gpui::px(0.0), gpui::px(-420.0)));
    assert_eq!(h.current_base().get(), 7);

    let fwd = h.find(false, |_| true).and_then(|i| h.jump(i));
    assert_eq!(fwd, Some(loc(ActiveNav::Albums, Some("album-a"))));
    assert_eq!(h.current_scroll().offset(), gpui::point(gpui::px(0.0), gpui::px(-150.0)));

    assert_eq!(back(&mut h), Some(loc(ActiveNav::Albums, None)));
    h.record(loc(ActiveNav::Albums, Some("album-b")));
    assert_eq!(h.current_scroll().offset(), gpui::Point::default());
}
