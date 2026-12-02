#![allow(clippy::unwrap_used)]

use super::*;

fn p(s: &str) -> PathBuf {
    Path::new("/r").join(s)
}

#[test]
fn rotation_lock_history_and_favourites() {
    let root = Path::new("/r");
    let list = vec![p("G/a.milk"), p("G/b.milk")];
    let mut rot = Rotation { rng: 7, ..Default::default() };
    rot.landed(Pick::Next, p("G/a.milk"));

    // Locking the preset on screen must not reload it.
    let locked = Prefs { locked: Some("G/a.milk".into()), ..Default::default() };
    assert_eq!(rot.on_prefs(&Prefs::default(), &locked, root), None);

    // A lock that fails to load (deleted file) is tried once, not every frame.
    let mut fresh = Rotation::default();
    let gone = Prefs { locked: Some("Gone/x.milk".into()), ..Default::default() };
    assert_eq!(fresh.due(&gone, true, true), Some(Pick::Locked));
    fresh.path(Pick::Locked, &gone, root, &list);
    assert_eq!(fresh.due(&gone, true, true), None);

    // `]` then `[` comes back to the same preset, and `]` again replays the forward one.
    let next = rot.path(Pick::Next, &Prefs::default(), root, &list).unwrap();
    assert_eq!(next, p("G/b.milk"), "never repeats the preset on screen");
    rot.landed(Pick::Next, next.clone());
    let prev = rot.path(Pick::Prev, &Prefs::default(), root, &list).unwrap();
    assert_eq!(prev, p("G/a.milk"));
    rot.landed(Pick::Prev, prev);
    assert_eq!(rot.path(Pick::Next, &Prefs::default(), root, &list), Some(next));

    // Favourites-only with every favourite removed falls back to the whole list.
    let favs = Prefs { favorites_only: true, favorites: vec!["Gone/x.milk".into()], ..Default::default() };
    assert!(list.contains(&Rotation { rng: 3, ..Default::default() }.path(Pick::Next, &favs, root, &list).unwrap()));
}
