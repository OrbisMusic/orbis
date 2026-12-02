use crate::state::OrbisApp;
use orbis_types::catalog_keys::{KeyMove, Renames};
use orbis_types::{AlbumMetadata, ListenLaterKind};
use std::collections::HashMap;

/// Everything keyed by a renamed album or artist follows it: dossiers, ratings, Listen Later and
/// bookmarks. What the new key already has always wins. Returns the album dossiers to save and whether
/// the session changed.
pub(crate) fn carry_renamed_keys(
    r: &Renames,
    album_meta: &mut HashMap<String, AlbumMetadata>,
    session: &mut orbis_types::PersistedSession,
) -> (Vec<AlbumMetadata>, bool) {
    let mut to_save = Vec::new();
    let mut dirty = false;
    type KeyMoveOp<'a> = (&'a KeyMove, ListenLaterKind, &'a str, fn(&str) -> String);
    let mut moves: Vec<KeyMoveOp<'_>> = Vec::new();
    moves.extend(r.albums.iter().map(|m| (m, ListenLaterKind::Album, "albums", crate::rating::album_key as fn(&str) -> String)));
    moves.extend(r.artists.iter().map(|m| (m, ListenLaterKind::Artist, "artists", crate::rating::artist_key as fn(&str) -> String)));
    for (m, kind, route, rating_key) in moves {
        if kind == ListenLaterKind::Album
            && !album_meta.contains_key(&m.new)
            && let Some(mut meta) = album_meta.get(&m.old).cloned()
        {
            meta.cluster_key = m.new.clone();
            to_save.push(meta.clone());
            album_meta.insert(m.new.clone(), meta);
        }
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
    (to_save, dirty)
}

impl OrbisApp {
    /// Persists what [`carry_renamed_keys`] moved and keeps an open album/artist page on its new key.
    pub(crate) fn carry_renamed(&mut self, r: &Renames) {
        let (to_save, dirty) = carry_renamed_keys(r, &mut self.engine_ui.meta.album_meta, &mut self.session);
        if dirty {
            self.stats_rev = self.stats_rev.wrapping_add(1);
        }
        for m in &to_save {
            self.store_write(orbis_types::StoreWrite::AlbumMetadata(m.clone()), |_, _| {});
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
    use orbis_types::{AlbumMetadata, Bookmark, ListenLaterItem, ListenLaterKind};
    use std::collections::HashMap;

    #[test]
    fn carry_moves_keyed_data_without_overwriting_the_target() {
        let mv = |old: &str, new: &str| KeyMove { old: old.into(), new: new.into(), title: "Born".into(), subtitle: "Bond".into() };
        let r = Renames { albums: [mv("x::local", "bond::born"), mv("x::other", "bond::taken")].into(), artists: [mv("x", "bond")].into() };
        let mut metas = HashMap::from([
            ("x::local".to_string(), AlbumMetadata { cluster_key: "x::local".into(), review_summary: "old".into(), ..Default::default() }),
            ("x::other".to_string(), AlbumMetadata { cluster_key: "x::other".into(), review_summary: "old".into(), ..Default::default() }),
            ("bond::taken".to_string(), AlbumMetadata { cluster_key: "bond::taken".into(), review_summary: "mine".into(), ..Default::default() }),
        ]);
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

        let (saved, dirty) = carry_renamed_keys(&r, &mut metas, &mut s);
        assert!(dirty);
        assert_eq!(saved.len(), 1, "only the album without a dossier gets one");
        assert_eq!(metas["bond::born"].cluster_key, "bond::born");
        assert_eq!(metas["bond::taken"].review_summary, "mine", "target's own dossier wins");
        assert_eq!(s.ratings.get("al:bond::born"), Some(&4));
        assert_eq!(s.ratings.get("al:bond::taken"), Some(&5), "target's own rating wins");
        assert_eq!((s.listen_later[0].key.as_str(), s.listen_later[0].title.as_str()), ("bond::born", "Born"));
        assert_eq!(s.bookmarks[0].route, "artists/bond");
        assert!(!carry_renamed_keys(&r, &mut metas, &mut s).1, "second pass changes nothing");
    }
}
