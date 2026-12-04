use crate::library_query::from_where;
use crate::{OrbisDb, OrbisStore, Result};
use orbis_types::catalog_keys::{KeyMove, Renames};
use orbis_types::{AggregatedValue, TagFieldId, TagTarget};
use rusqlite::{Connection, params, params_from_iter, types::Value};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) fn load_embedded_positions(conn: &Connection, ids: &[String]) -> Result<HashMap<String, (Option<u16>, u16)>> {
    let mut out = HashMap::new();
    let json = serde_json::to_string(ids)?;
    let mut stmt = conn.prepare_cached(
        "SELECT track_id, disc_number, track_number FROM track_tag_facts \
         WHERE track_number IS NOT NULL AND track_id IN (SELECT value FROM json_each(?1))",
    )?;
    let rows = stmt.query_map([json], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<u16>>(1)?, r.get::<_, u16>(2)?)))?;
    for row in rows.flatten() {
        out.insert(row.0, (row.1, row.2));
    }
    Ok(out)
}

fn target_clause(target: &TagTarget) -> (String, Vec<Value>) {
    match target {
        TagTarget::TrackIds { ids } => {
            let json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".into());
            (" FROM tracks WHERE visible = 1 AND id IN (SELECT value FROM json_each(?))".into(), vec![json.into()])
        }
        TagTarget::Album { cluster_key } => (" FROM tracks WHERE visible = 1 AND cluster_key = ?".into(), vec![cluster_key.clone().into()]),
        TagTarget::Artist { artist_key } => (" FROM tracks WHERE visible = 1 AND artist_key = ?".into(), vec![artist_key.clone().into()]),
        TagTarget::Query { query, excluded } => {
            let (mut fw, mut args) = from_where(query);
            if !excluded.is_empty() {
                let json = serde_json::to_string(excluded).unwrap_or_else(|_| "[]".into());
                fw.push_str(" AND tracks.id NOT IN (SELECT value FROM json_each(?))");
                args.push(json.into());
            }
            (fw, args)
        }
    }
}

pub fn count_tag_target(conn: &Connection, target: &TagTarget) -> Result<u64> {
    let (fw, args) = target_clause(target);
    let sql = format!("SELECT COUNT(DISTINCT tracks.id){fw}");
    let n: i64 = conn.prepare_cached(&sql)?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n.max(0) as u64)
}

pub fn resolve_tag_target_ids(conn: &Connection, target: &TagTarget, limit: usize, offset: usize) -> Result<Vec<String>> {
    let (fw, mut args) = target_clause(target);
    args.push((limit as i64).into());
    args.push((offset as i64).into());
    let sql = format!("SELECT DISTINCT tracks.id{fw} ORDER BY tracks.track_row ASC LIMIT ? OFFSET ?");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| r.get::<_, String>(0))?;
    Ok(rows.flatten().collect())
}

pub fn aggregate_sql_fields(conn: &Connection, target: &TagTarget) -> Result<BTreeMap<TagFieldId, AggregatedValue>> {
    let (fw, args) = target_clause(target);
    let mut out = BTreeMap::new();
    let cols = [
        (TagFieldId::Title, "tracks.title"),
        (TagFieldId::Artist, "tracks.artist"),
        (TagFieldId::Album, "tracks.album"),
        (TagFieldId::Genre, "tracks.genre"),
        (TagFieldId::Label, "tracks.label"),
        (TagFieldId::Year, "CAST(tracks.year AS TEXT)"),
    ];
    for (fid, expr) in cols {
        let sql = format!("SELECT COALESCE(MIN({expr}), ''), COUNT(DISTINCT COALESCE({expr}, '')) {fw}");
        if let Ok((val, cnt)) = conn.prepare_cached(&sql)?.query_row(params_from_iter(args.clone()), |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            let agg = match cnt {
                0 => AggregatedValue::Empty,
                1 if val.trim().is_empty() => AggregatedValue::Empty,
                1 => AggregatedValue::Same(val),
                n => AggregatedValue::Mixed { distinct: n.max(2) as usize },
            };
            out.insert(fid, agg);
        }
    }
    Ok(out)
}

pub fn detect_full_renames_conn(
    conn: &Connection,
    old_album_pairs: &[(String, String)],
    old_artist_pairs: &[(String, String)],
    moved_ids: &[String],
) -> Result<Renames> {
    let mut out = Renames::default();
    let moved_json = serde_json::to_string(moved_ids)?;
    let unique_albums: HashSet<&str> = old_album_pairs.iter().map(|(o, _)| o.as_str()).collect();
    for old_ck in unique_albums {
        let still_has: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM tracks WHERE visible = 1 AND album_key = ?1)", [old_ck], |r| r.get(0))?;
        if still_has {
            continue;
        }
        let mut stmt = conn.prepare_cached("SELECT DISTINCT album_key, album, artist FROM tracks WHERE id IN (SELECT value FROM json_each(?1))")?;
        let mut rows: Vec<(String, String, String)> =
            stmt.query_map([&moved_json], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.flatten().collect();
        rows.dedup_by(|a, b| a.0 == b.0);
        if rows.len() == 1
            && let Some((new_ck, album, artist)) = rows.into_iter().next()
            && new_ck != old_ck
        {
            out.albums.insert(KeyMove { old: old_ck.to_string(), new: new_ck, title: album, subtitle: artist });
        }
    }
    let unique_artists: HashSet<&str> = old_artist_pairs.iter().map(|(o, _)| o.as_str()).collect();
    for old_ak in unique_artists {
        let still_has: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM tracks WHERE visible = 1 AND artist_key = ?1)", [old_ak], |r| r.get(0))?;
        if still_has {
            continue;
        }
        let mut stmt = conn.prepare_cached("SELECT DISTINCT artist_key, artist FROM tracks WHERE id IN (SELECT value FROM json_each(?1))")?;
        let mut rows: Vec<(String, String)> = stmt.query_map([&moved_json], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.flatten().collect();
        rows.dedup_by(|a, b| a.0 == b.0);
        if rows.len() == 1
            && let Some((new_ak, artist)) = rows.into_iter().next()
            && new_ak != old_ak
        {
            out.artists.insert(KeyMove { old: old_ak.to_string(), new: new_ak, title: artist, subtitle: String::new() });
        }
    }
    Ok(out)
}

impl OrbisStore {
    pub fn count_tag_target(&self, target: &TagTarget) -> Result<u64> {
        count_tag_target(&self.conn, target)
    }

    pub fn resolve_tag_target_ids(&self, target: &TagTarget, limit: usize, offset: usize) -> Result<Vec<String>> {
        resolve_tag_target_ids(&self.conn, target, limit, offset)
    }

    pub fn aggregate_sql_fields(&self, target: &TagTarget) -> Result<BTreeMap<TagFieldId, AggregatedValue>> {
        aggregate_sql_fields(&self.conn, target)
    }
}

impl OrbisDb {
    pub fn resolve_tag_target_ids(&self, target: &TagTarget, limit: usize, offset: usize) -> Result<Vec<String>> {
        self.with_reader(|c| resolve_tag_target_ids(c, target, limit, offset))
    }

    pub fn count_tag_target(&self, target: &TagTarget) -> Result<u64> {
        self.with_reader(|c| count_tag_target(c, target))
    }

    pub fn detect_full_renames(&self, old_album_pairs: &[(String, String)], old_artist_pairs: &[(String, String)], moved_ids: &[String]) -> Result<Renames> {
        let _ = params![0];
        self.with_reader(|c| detect_full_renames_conn(c, old_album_pairs, old_artist_pairs, moved_ids))
    }
}
