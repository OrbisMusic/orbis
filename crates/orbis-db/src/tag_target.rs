use crate::library_query::from_where;
use crate::{OrbisDb, OrbisStore, Result};
use orbis_types::catalog_keys::{KeyMove, Renames};
use orbis_types::{AggregatedValue, TagFieldId, TagTarget};
use rusqlite::{Connection, params_from_iter, types::Value};
use std::collections::{BTreeMap, HashMap};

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

/// Keyset page of `(track_row, track_id)` strictly after `after_row`. Never uses `OFFSET`.
pub fn resolve_tag_target_ids(conn: &Connection, target: &TagTarget, after_row: i64, limit: usize) -> Result<Vec<(i64, String)>> {
    let (fw, mut args) = target_clause(target);
    args.push(after_row.into());
    args.push((limit as i64).into());
    let sql = format!("SELECT DISTINCT tracks.track_row, tracks.id{fw} AND tracks.track_row > ? ORDER BY tracks.track_row ASC LIMIT ?");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.flatten().collect())
}

fn to_agg(val: String, cnt: i64) -> AggregatedValue {
    match cnt {
        0 => AggregatedValue::Empty,
        1 if val.trim().is_empty() => AggregatedValue::Empty,
        1 => AggregatedValue::Same(val),
        n => AggregatedValue::Mixed { distinct: n.max(2) as usize },
    }
}

pub fn aggregate_sql_fields(conn: &Connection, target: &TagTarget) -> Result<BTreeMap<TagFieldId, AggregatedValue>> {
    let (fw, args) = target_clause(target);
    let sql = format!(
        "SELECT \
         COALESCE(MIN(tracks.title), ''), COUNT(DISTINCT COALESCE(tracks.title, '')), \
         COALESCE(MIN(tracks.artist), ''), COUNT(DISTINCT COALESCE(tracks.artist, '')), \
         COALESCE(MIN(tracks.album), ''), COUNT(DISTINCT COALESCE(tracks.album, '')), \
         COALESCE(MIN(tracks.genre), ''), COUNT(DISTINCT COALESCE(tracks.genre, '')), \
         COALESCE(MIN(tracks.label), ''), COUNT(DISTINCT COALESCE(tracks.label, '')), \
         COALESCE(MIN(CAST(tracks.year AS TEXT)), ''), COUNT(DISTINCT COALESCE(CAST(tracks.year AS TEXT), '')) \
         {fw}"
    );
    let fields = [TagFieldId::Title, TagFieldId::Artist, TagFieldId::Album, TagFieldId::Genre, TagFieldId::Label, TagFieldId::Year];
    let mut out = BTreeMap::new();
    if let Ok(aggs) = conn.prepare_cached(&sql)?.query_row(params_from_iter(args), |r| {
        let mut items = Vec::with_capacity(fields.len());
        for i in 0..fields.len() {
            let v: String = r.get(i * 2)?;
            let c: i64 = r.get(i * 2 + 1)?;
            items.push(to_agg(v, c));
        }
        Ok(items)
    }) {
        for (fid, agg) in fields.into_iter().zip(aggs) {
            out.insert(fid, agg);
        }
    }
    Ok(out)
}

pub fn detect_full_renames_conn(conn: &Connection, album_groups: &[(String, Vec<String>)], artist_groups: &[(String, Vec<String>)]) -> Result<Renames> {
    let mut out = Renames::default();
    for (old_ck, moved_ids) in album_groups {
        if moved_ids.is_empty() {
            continue;
        }
        let still_has: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM tracks WHERE visible = 1 AND album_key = ?1)", [old_ck], |r| r.get(0))?;
        if still_has {
            continue;
        }
        let moved_json = serde_json::to_string(moved_ids)?;
        let mut stmt = conn.prepare_cached(
            "SELECT DISTINCT album_key, album, artist FROM tracks WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY album_key, album, artist",
        )?;
        let mut rows: Vec<(String, String, String)> =
            stmt.query_map([&moved_json], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.flatten().collect();
        rows.dedup_by(|a, b| a.0 == b.0);
        if rows.len() == 1
            && let Some((new_ck, album, artist)) = rows.into_iter().next()
            && new_ck != *old_ck
        {
            out.albums.insert(KeyMove { old: old_ck.clone(), new: new_ck, title: album, subtitle: artist });
        }
    }
    for (old_ak, moved_ids) in artist_groups {
        if moved_ids.is_empty() {
            continue;
        }
        let still_has: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM tracks WHERE visible = 1 AND artist_key = ?1)", [old_ak], |r| r.get(0))?;
        if still_has {
            continue;
        }
        let moved_json = serde_json::to_string(moved_ids)?;
        let mut stmt =
            conn.prepare_cached("SELECT DISTINCT artist_key, artist FROM tracks WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY artist_key, artist")?;
        let mut rows: Vec<(String, String)> = stmt.query_map([&moved_json], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.flatten().collect();
        rows.dedup_by(|a, b| a.0 == b.0);
        if rows.len() == 1
            && let Some((new_ak, artist)) = rows.into_iter().next()
            && new_ak != *old_ak
        {
            out.artists.insert(KeyMove { old: old_ak.clone(), new: new_ak, title: artist, subtitle: String::new() });
        }
    }
    Ok(out)
}

impl OrbisStore {
    pub fn count_tag_target(&self, target: &TagTarget) -> Result<u64> {
        count_tag_target(&self.conn, target)
    }

    pub fn resolve_tag_target_ids(&self, target: &TagTarget, after_row: i64, limit: usize) -> Result<Vec<(i64, String)>> {
        resolve_tag_target_ids(&self.conn, target, after_row, limit)
    }

    pub fn aggregate_sql_fields(&self, target: &TagTarget) -> Result<BTreeMap<TagFieldId, AggregatedValue>> {
        aggregate_sql_fields(&self.conn, target)
    }
}

impl OrbisDb {
    pub fn resolve_tag_target_ids(&self, target: &TagTarget, after_row: i64, limit: usize) -> Result<Vec<(i64, String)>> {
        self.with_reader(|c| resolve_tag_target_ids(c, target, after_row, limit))
    }

    pub fn count_tag_target(&self, target: &TagTarget) -> Result<u64> {
        self.with_reader(|c| count_tag_target(c, target))
    }

    pub fn count_tag_target_by_disc(&self, target: &TagTarget) -> Result<(u32, BTreeMap<u32, u32>)> {
        self.with_reader(|c| count_tag_target_by_disc(c, target))
    }

    pub fn detect_full_renames(&self, album_groups: &[(String, Vec<String>)], artist_groups: &[(String, Vec<String>)]) -> Result<Renames> {
        self.with_reader(|c| detect_full_renames_conn(c, album_groups, artist_groups))
    }
}

fn count_tag_target_by_disc(conn: &Connection, target: &TagTarget) -> Result<(u32, BTreeMap<u32, u32>)> {
    let (fw, args) = target_clause(target);
    let sql = if let Some((from_part, where_part)) = fw.split_once(" WHERE ") {
        format!(
            "SELECT COALESCE(track_tag_facts.disc_number, 1), COUNT(DISTINCT tracks.id){from_part} \
             LEFT JOIN track_tag_facts ON track_tag_facts.track_id = tracks.id \
             WHERE {where_part} GROUP BY COALESCE(track_tag_facts.disc_number, 1)"
        )
    } else {
        format!(
            "SELECT COALESCE(track_tag_facts.disc_number, 1), COUNT(DISTINCT tracks.id) \
             FROM tracks LEFT JOIN track_tag_facts ON track_tag_facts.track_id = tracks.id \
             WHERE tracks.id IN (SELECT DISTINCT tracks.id{fw}) GROUP BY COALESCE(track_tag_facts.disc_number, 1)"
        )
    };
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    let (mut total, mut by_disc) = (0_u32, BTreeMap::new());
    for (disc, cnt) in rows.flatten() {
        let d = disc.max(1) as u32;
        let c = cnt.max(0) as u32;
        *by_disc.entry(d).or_insert(0) += c;
        total = total.saturating_add(c);
    }
    Ok((total, by_disc))
}
