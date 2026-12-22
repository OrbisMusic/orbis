use crate::region_views::Dirty;
use crate::state::OrbisApp;
use orbis_types::ListenLaterKind;
use orbis_types::catalog_keys::{KeyMove, Renames};

/// What the session keys by a renamed album or artist follows it: ratings, Listen Later and bookmarks. What the new
/// key already has always wins. Returns whether the session changed.
pub(crate) fn carry_renamed_keys(r: &Renames, session: &mut orbis_types::PersistedSession) -> bool {
    let mut dirty = false;
    type KeyMoveOp<'a> = (&'a KeyMove, ListenLaterKind, &'a str, fn(&str) -> String);
    let mut moves: Vec<KeyMoveOp<'_>> = Vec::new();
    moves.extend(r.albums.iter().map(|m| (m, ListenLaterKind::Album, "albums", crate::rating::album_key as fn(&str) -> String)));
    moves.extend(r.artists.iter().map(|m| (m, ListenLaterKind::Artist, "artists", crate::rating::artist_key as fn(&str) -> String)));
    for (m, kind, route, rating_key) in moves {
        // Copied, not moved: a placeholder album that splits gives each real album the same stars.
        let (ro, rn) = (rating_key(&m.old), rating_key(&m.new));
        if !session.ratings.contains_key(&rn)
            && let Some(v) = session.ratings.get(&ro).copied()
        {
            session.ratings.insert(rn, v);
            dirty = true;
        }
        let has_new = session.listen_later.iter().any(|i| i.kind == kind && i.key == m.new);
        let before = session.listen_later.len();
        session.listen_later.retain(|i| !(has_new && i.kind == kind && i.key == m.old));
        dirty |= session.listen_later.len() != before;
        for item in session.listen_later.iter_mut().filter(|i| i.kind == kind && i.key == m.old) {
            item.key = m.new.clone();
            item.title = m.title.clone();
            if kind == ListenLaterKind::Album {
                item.subtitle = m.subtitle.clone();
            }
            dirty = true;
        }
        let (old_route, new_route) = (format!("{route}/{}", m.old), format!("{route}/{}", m.new));
        for b in session.bookmarks.iter_mut().filter(|b| b.route == old_route) {
            b.route = new_route.clone();
            b.title = m.title.clone();
            dirty = true;
        }
    }
    dirty
}

impl OrbisApp {
    /// Persists what [`carry_renamed_keys`] moved and keeps an open album/artist page on its new key.
    pub(crate) fn carry_renamed(&mut self, r: &Renames) {
        let dirty = carry_renamed_keys(r, &mut self.session);
        if dirty {
            self.stats_rev = self.stats_rev.wrapping_add(1);
        }
        if !r.albums.is_empty() {
            let moves: Vec<KeyMove> = r.albums.iter().cloned().collect();
            self.audio.when(self.writes.write(orbis_types::StoreWrite::CarryDossiers(moves.clone())), move |app, carried, cx| {
                if matches!(carried, Ok(true)) {
                    moves.iter().for_each(|m| app.engine_ui.meta.albums.forget(&m.new));
                    app.invalidate_each(Dirty::meta(), cx);
                }
            });
        }
        if let Some(m) = r.albums.iter().find(|m| self.selected_album.as_deref() == Some(m.old.as_str())) {
            self.selected_album = Some(m.new.clone());
        }
        if let Some(m) = r.artists.iter().find(|m| self.artists_view.selected_artist.as_deref() == Some(m.old.as_str())) {
            self.artists_view.selected_artist = Some(m.new.clone());
        }
        for m in &r.albums {
            self.nav_history.rename_detail(&crate::state::ActiveNav::Albums, &m.old, &m.new);
        }
        for m in &r.artists {
            self.nav_history.rename_detail(&crate::state::ActiveNav::Artists, &m.old, &m.new);
        }
        if dirty {
            self.persist();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{KeyMove, Renames, carry_renamed_keys};
    use orbis_types::{Bookmark, ListenLaterItem, ListenLaterKind};

    #[test]
    fn carry_moves_keyed_data_without_overwriting_the_target() {
        let mv = |old: &str, new: &str| KeyMove { old: old.into(), new: new.into(), title: "Born".into(), subtitle: "Bond".into() };
        let r = Renames { albums: [mv("x::local", "bond::born"), mv("x::other", "bond::taken")].into(), artists: [mv("x", "bond")].into() };
        let mut s = orbis_types::PersistedSession::default();
        s.ratings.insert("al:x::local".into(), 4);
        s.ratings.insert("al:x::other".into(), 2);
        s.ratings.insert("al:bond::taken".into(), 5);
        s.listen_later.push(ListenLaterItem {
            kind: ListenLaterKind::Album,
            key: "x::local".into(),
            title: "Local Library".into(),
            subtitle: "x".into(),
            added_at_unix: 1,
        });
        s.bookmarks.push(Bookmark { route: "artists/x".into(), title: "x".into(), subtitle: String::new(), added_at_unix: 1 });

        assert!(carry_renamed_keys(&r, &mut s));
        assert_eq!(s.ratings.get("al:bond::born"), Some(&4));
        assert_eq!(s.ratings.get("al:bond::taken"), Some(&5), "target's own rating wins");
        assert_eq!((s.listen_later[0].key.as_str(), s.listen_later[0].title.as_str()), ("bond::born", "Born"));
        assert_eq!(s.bookmarks[0].route, "artists/bond");
        assert!(!carry_renamed_keys(&r, &mut s), "second pass changes nothing");
    }
}
