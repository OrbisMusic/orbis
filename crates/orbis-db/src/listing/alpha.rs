use super::{albums, artists};
use crate::Result;
use orbis_types::alpha::{AlphaIndex, AlphaTarget, alpha_bucket};
use orbis_types::library_query::AlbumSort;
use rusqlite::Connection;

pub(super) fn alpha_index(conn: &Connection, target: &AlphaTarget) -> Result<AlphaIndex> {
    if !target.is_alpha() {
        return Ok(AlphaIndex::default());
    }
    let (order, select) = match target {
        AlphaTarget::Albums(q) => {
            let col = if q.sort == AlbumSort::ByArtist { "g.artist" } else { "g.album" };
            (albums::order(q), col)
        }
        AlphaTarget::Artists(q) => (artists::order(q), "g.name"),
    };
    let mut offsets = [None; 27];
    let mut idx = 0_u64;
    let mut filled = 0_usize;
    order.scan(conn, select, None, i64::MAX as u64, |row| {
        if filled < 27 {
            let name: String = row.get(0)?;
            let b = alpha_bucket(&name);
            if offsets[b].is_none() {
                offsets[b] = Some(idx);
                filled += 1;
            }
        }
        idx += 1;
        Ok(())
    })?;
    Ok(AlphaIndex { offsets })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use orbis_types::Track;
    use orbis_types::artist_view::{ArtistQuery, ArtistSort};
    use orbis_types::library_query::AlbumQuery;

    fn mk(id: &str, album: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("Title {id}"),
            album: album.into(),
            artist: artist.into(),
            genre: "Jazz".into(),
            duration: 60.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/m/{id}.flac").into(),
        }
    }

    #[test]
    fn albums_by_title_and_by_artist_index_buckets_and_respects_filters() {
        let dir = std::env::temp_dir().join(format!("orbis-alpha-albums-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
        let tracks = vec![mk("t1", "2001", "Zebra"), mk("t2", "Astral", "Maelstrom"), mk("t3", "Bravo", "Astrid"), mk("t4", "Blue", "100 Monkeys")];
        db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(std::sync::Arc::new(tracks)).unwrap();

        let by_title = alpha_index(&raw, &AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByTitle, ..Default::default() })).unwrap();
        assert_eq!(by_title.offsets[0], Some(0)); // "2001"
        assert_eq!(by_title.offsets[1], Some(1)); // "Astral"
        assert_eq!(by_title.offsets[2], Some(2)); // "Blue" before "Bravo"
        assert_eq!(by_title.offsets[3], None);

        let by_artist = alpha_index(&raw, &AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByArtist, ..Default::default() })).unwrap();
        assert_eq!(by_artist.offsets[0], Some(0)); // "100 Monkeys"
        assert_eq!(by_artist.offsets[1], Some(1)); // "Astrid"
        assert_eq!(by_artist.offsets[13], Some(2)); // "Maelstrom"
        assert_eq!(by_artist.offsets[26], Some(3)); // "Zebra"

        let filtered = alpha_index(&raw, &AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByTitle, query: "bravo".into(), ..Default::default() })).unwrap();
        assert_eq!(filtered.offsets[2], Some(0));
        assert_eq!(filtered.offsets[0], None);
        assert_eq!(filtered.offsets[1], None);

        drop(raw);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn artists_by_name_index_buckets_and_non_alpha_returns_empty() {
        let dir = std::env::temp_dir().join(format!("orbis-alpha-artists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
        let tracks = vec![mk("t1", "Al1", "99ers"), mk("t2", "Al2", "Bjork"), mk("t3", "Al3", "miles davis")];
        db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(std::sync::Arc::new(tracks)).unwrap();

        let idx = alpha_index(&raw, &AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByName, ..Default::default() })).unwrap();
        assert_eq!(idx.offsets[0], Some(0));
        assert_eq!(idx.offsets[2], Some(1));
        assert_eq!(idx.offsets[13], Some(2));

        let non_alpha = alpha_index(&raw, &AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByAlbums, ..Default::default() })).unwrap();
        assert_eq!(non_alpha, AlphaIndex::default());

        drop(raw);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn alpha_index_query_plans_avoid_unexpected_table_scans() {
        let dir = std::env::temp_dir().join(format!("orbis-alpha-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
        let tracks: Vec<Track> = (0..400).map(|i| mk(&format!("t{i}"), &format!("Album {}", i % 37), &format!("Artist {}", i % 11))).collect();
        db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(std::sync::Arc::new(tracks)).unwrap();
        raw.execute_batch("ANALYZE").unwrap();

        let album_order = albums::order(&AlbumQuery { sort: AlbumSort::ByTitle, ..Default::default() });
        for sql in album_order.statements("g.album") {
            let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                assert!(!detail.starts_with("SCAN l"), "album alpha plan: {detail}\n{sql}");
            }
        }
        let artist_order = artists::order(&ArtistQuery { sort: ArtistSort::ByName, ..Default::default() });
        for sql in artist_order.statements("g.name") {
            let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                assert!(!detail.starts_with("SCAN t "), "artist alpha plan: {detail}\n{sql}");
            }
        }

        drop(raw);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
