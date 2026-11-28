use anyhow::Result;
use orbis_types::{FacetBucket, LensCriteria, LensResult};
use rusqlite::Connection;
use sea_query::{Alias, Cond, Expr, ExprTrait, Order, Query, SqliteQueryBuilder, Value};
use std::collections::BTreeMap;

/// `< 5ms` dynamic Facet Lens query and multi-dimensional histogram builder powered by `SeaQuery`.
pub fn query_lens(conn: &Connection, criteria: &LensCriteria) -> Result<LensResult> {
    let mut cond = Cond::all();
    if criteria.online_only {
        cond = cond.add(Expr::col(Alias::new("is_online")).eq(1_i64));
    }
    if criteria.exclude_hidden {
        cond = cond.add(Expr::col(Alias::new("curation_state")).ne("hidden"));
    }
    if let Some(cur) = criteria.curation {
        cond = cond.add(Expr::col(Alias::new("curation_state")).eq(cur.as_str()));
    }
    if !criteria.include_genres.is_empty() {
        let vals: Vec<Value> = criteria
            .include_genres
            .iter()
            .map(|g| Value::from(g.clone()))
            .collect();
        cond = cond.add(Expr::col(Alias::new("genre")).is_in(vals));
    }
    if !criteria.exclude_genres.is_empty() {
        let vals: Vec<Value> = criteria
            .exclude_genres
            .iter()
            .map(|g| Value::from(g.clone()))
            .collect();
        cond = cond.add(Expr::col(Alias::new("genre")).is_not_in(vals));
    }
    if !criteria.include_formats.is_empty() {
        let vals: Vec<Value> = criteria
            .include_formats
            .iter()
            .map(|f| Value::from(f.to_uppercase()))
            .collect();
        cond = cond.add(Expr::col(Alias::new("format")).is_in(vals));
    }
    if !criteria.exclude_formats.is_empty() {
        let vals: Vec<Value> = criteria
            .exclude_formats
            .iter()
            .map(|f| Value::from(f.to_uppercase()))
            .collect();
        cond = cond.add(Expr::col(Alias::new("format")).is_not_in(vals));
    }
    if let Some(min_lra) = criteria.min_lra {
        cond = cond.add(Expr::col(Alias::new("lra")).gte(f64::from(min_lra)));
    }
    if let Some(min_sr) = criteria.min_sample_rate {
        cond = cond.add(Expr::col(Alias::new("sample_rate")).gte(i64::from(min_sr)));
    }
    if let Some(ref lbl) = criteria.label
        && !lbl.trim().is_empty()
    {
        cond = cond.add(Expr::col(Alias::new("label")).eq(lbl.trim()));
    }
    if let Some(ref q) = criteria.query
        && !q.trim().is_empty()
    {
        let pat = format!("%{}%", q.trim());
        cond = cond.add(
            Cond::any()
                .add(Expr::col(Alias::new("title")).like(&pat))
                .add(Expr::col(Alias::new("artist")).like(&pat))
                .add(Expr::col(Alias::new("album")).like(&pat)),
        );
    }

    let (sql, sea_values) = Query::select()
        .columns([
            Alias::new("id"),
            Alias::new("genre"),
            Alias::new("format"),
            Alias::new("sample_rate"),
            Alias::new("lra"),
        ])
        .from(Alias::new("tracks"))
        .cond_where(cond)
        .order_by(Alias::new("id"), Order::Asc)
        .build(SqliteQueryBuilder);

    let rusqlite_params: Vec<rusqlite::types::Value> =
        sea_values.into_iter().map(sea_to_rusqlite_value).collect();

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(rusqlite_params.iter()), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, u32>(3)?,
            r.get::<_, Option<f32>>(4)?,
        ))
    })?;

    let mut track_ids = Vec::new();
    let mut genres = BTreeMap::<String, u64>::new();
    let mut formats = BTreeMap::<String, u64>::new();
    let mut sample_rates = BTreeMap::<String, u64>::new();
    let mut lra_buckets = BTreeMap::<String, u64>::new();
    let mut total = 0_u64;
    let limit = criteria.bounded_limit();

    for row in rows.flatten() {
        let (id, genre, format, sr, lra) = row;
        total += 1;
        if track_ids.len() < limit {
            track_ids.push(id);
        }
        *genres.entry(genre).or_insert(0) += 1;
        *formats.entry(format).or_insert(0) += 1;
        let sr_lbl = format!("{:.1} kHz", f64::from(sr) / 1000.0);
        *sample_rates.entry(sr_lbl).or_insert(0) += 1;
        let dr_lbl = match lra {
            Some(v) if v >= 12.0 => "DR 12+ (Audiophile)",
            Some(v) if v >= 8.0 => "DR 8–12 (Dynamic)",
            Some(_) => "DR <8 (Loud)",
            None => "Unanalyzed",
        };
        *lra_buckets.entry(dr_lbl.to_string()).or_insert(0) += 1;
    }

    Ok(LensResult {
        total_tracks: total,
        track_ids,
        genres: sorted_buckets(genres),
        formats: sorted_buckets(formats),
        sample_rates: sorted_buckets(sample_rates),
        lra_buckets: sorted_buckets(lra_buckets),
    })
}

fn sorted_buckets(map: BTreeMap<String, u64>) -> Vec<FacetBucket> {
    let mut out: Vec<FacetBucket> = map
        .into_iter()
        .map(|(label, count)| FacetBucket { label, count })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.label.cmp(&b.label)));
    out
}

fn sea_to_rusqlite_value(v: Value) -> rusqlite::types::Value {
    match v {
        Value::Bool(Some(b)) => rusqlite::types::Value::Integer(i64::from(b)),
        Value::TinyInt(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::SmallInt(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::Int(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::BigInt(Some(n)) => rusqlite::types::Value::Integer(n),
        Value::TinyUnsigned(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::SmallUnsigned(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::Unsigned(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::BigUnsigned(Some(n)) => rusqlite::types::Value::Integer(n as i64),
        Value::Float(Some(f)) => rusqlite::types::Value::Real(f64::from(f)),
        Value::Double(Some(f)) => rusqlite::types::Value::Real(f),
        Value::String(Some(s)) => rusqlite::types::Value::Text(s),
        Value::Bytes(Some(b)) => rusqlite::types::Value::Blob(b),
        _ => rusqlite::types::Value::Null,
    }
}
