use anyhow::Result;
use orbis_types::{FacetBucket, LensCriteria, LensResult};
use rusqlite::Connection;
use sea_query::{Alias, Cond, Expr, ExprTrait, LikeExpr, Order, Query, SqliteQueryBuilder, Value};
use std::collections::{BTreeMap, HashSet};

const MAX_FACET_FILTERS: usize = 64;
const MAX_QUERY_CHARS: usize = 256;
const MAX_ID_LOOKUPS: usize = 5_000;

fn escape_like_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars().take(MAX_QUERY_CHARS) {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// `< 5ms` dynamic Facet Lens query and multi-dimensional histogram builder powered by `SeaQuery`.
/// `only_ids` (from the tantivy index) replaces the SQL `LIKE` scan for `criteria.query`.
pub fn query_lens(conn: &Connection, criteria: &LensCriteria, only_ids: Option<&[String]>) -> Result<LensResult> {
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
    // `genre` holds "A; B"; each included genre must be one of its elements (AND), case-insensitive.
    for (genres, op) in [(&criteria.include_genres, "LIKE"), (&criteria.exclude_genres, "NOT LIKE")] {
        for g in genres.iter().take(MAX_FACET_FILTERS).map(|g| g.trim()).filter(|g| !g.is_empty()) {
            cond = cond.add(Expr::cust_with_values(
                format!("(';' || REPLACE(genre, '; ', ';') || ';') {op} ? ESCAPE '\\'"),
                [Value::from(format!("%;{};%", escape_like_literal(g)))],
            ));
        }
    }
    if !criteria.include_formats.is_empty() {
        let vals: Vec<Value> = criteria.include_formats.iter().take(MAX_FACET_FILTERS).map(|f| Value::from(f.to_uppercase())).collect();
        cond = cond.add(Expr::col(Alias::new("format")).is_in(vals));
    }
    if !criteria.exclude_formats.is_empty() {
        let vals: Vec<Value> = criteria.exclude_formats.iter().take(MAX_FACET_FILTERS).map(|f| Value::from(f.to_uppercase())).collect();
        cond = cond.add(Expr::col(Alias::new("format")).is_not_in(vals));
    }
    if let Some(min_lra) = criteria.min_lra
        && min_lra.is_finite()
    {
        cond = cond.add(Expr::col(Alias::new("lra")).gte(f64::from(min_lra)));
    }
    if let Some(min_dr) = criteria.min_dr
        && min_dr.is_finite()
    {
        cond = cond.add(Expr::cust_with_values("COALESCE(dr_score, lra) >= ?", [Value::from(f64::from(min_dr))]));
    }
    for tag in criteria.include_tags.iter().take(16) {
        let clean = tag.trim();
        if !clean.is_empty() {
            cond = cond.add(Expr::cust_with_values(
                "EXISTS (SELECT 1 FROM track_tags tt WHERE tt.track_id = tracks.id AND LOWER(tt.tag) = LOWER(?))",
                [Value::from(clean.to_string())],
            ));
        }
    }
    for tag in criteria.exclude_tags.iter().take(16) {
        let clean = tag.trim();
        if !clean.is_empty() {
            cond = cond.add(Expr::cust_with_values(
                "NOT EXISTS (SELECT 1 FROM track_tags tt WHERE tt.track_id = tracks.id AND LOWER(tt.tag) = LOWER(?))",
                [Value::from(clean.to_string())],
            ));
        }
    }
    if let Some(ref person) = criteria.credit_person
        && !person.trim().is_empty()
    {
        let trimmed: String = person.trim().chars().take(MAX_QUERY_CHARS).collect();
        cond = cond.add(Expr::cust_with_values(
            // Dossier/MusicBrainz credits aren't in `credits`, so the track artist also counts as a match.
            "(EXISTS (SELECT 1 FROM credits cr WHERE cr.track_id = tracks.id AND LOWER(cr.person) = LOWER(?)) OR LOWER(tracks.artist) = LOWER(?))",
            [Value::from(trimmed.clone()), Value::from(trimmed)],
        ));
    }
    if let Some(y) = criteria.min_year {
        cond = cond.add(Expr::col(Alias::new("year")).gte(i64::from(y)));
    }
    if let Some(y) = criteria.max_year {
        cond = cond.add(Expr::col(Alias::new("year")).lte(i64::from(y)));
    }
    if let Some(v) = criteria.min_bpm
        && v.is_finite()
    {
        cond = cond.add(Expr::col(Alias::new("bpm")).gte(f64::from(v)));
    }
    if let Some(v) = criteria.max_bpm
        && v.is_finite()
    {
        cond = cond.add(Expr::col(Alias::new("bpm")).lte(f64::from(v)));
    }
    // "Bb", "Am" and "A minor" all mean the stored spelling ("A# major", "A minor").
    let keys: Vec<Value> = criteria
        .keys
        .iter()
        .take(MAX_FACET_FILTERS)
        .map(|k| k.trim())
        .map(|k| orbis_types::parse_key_token(&k.replace(' ', "")).unwrap_or_else(|| k.to_string()).to_lowercase())
        .filter(|k| !k.is_empty())
        .map(Value::from)
        .collect();
    if !keys.is_empty() {
        cond = cond.add(Expr::cust("LOWER(musical_key)").is_in(keys));
    }
    if let Some(min_sr) = criteria.min_sample_rate {
        cond = cond.add(Expr::col(Alias::new("sample_rate")).gte(i64::from(min_sr)));
    }
    if let Some(ref lbl) = criteria.label
        && !lbl.trim().is_empty()
    {
        let trimmed: String = lbl.trim().chars().take(MAX_QUERY_CHARS).collect();
        cond = cond.add(Expr::col(Alias::new("label")).eq(trimmed));
    }
    // Small id sets use primary-key lookups; big ones are cheaper as a hash filter over the covering-index scan.
    let id_filter: Option<HashSet<&str>> = only_ids.filter(|ids| ids.len() > MAX_ID_LOOKUPS).map(|ids| ids.iter().map(String::as_str).collect());
    if let Some(ids) = only_ids.filter(|ids| ids.len() <= MAX_ID_LOOKUPS) {
        cond = cond.add(Expr::cust_with_values("id IN (SELECT value FROM json_each(?))", [Value::from(serde_json::to_string(ids)?)]));
    }
    // Every word must match some field ("miles kind" = Miles Davis AND Kind of Blue).
    for term in criteria.query.iter().filter(|_| only_ids.is_none()).flat_map(|q| q.split_whitespace()).take(8) {
        let pat = format!("%{}%", escape_like_literal(term));
        let mut any = Cond::any();
        for col in ["title", "artist", "album", "genre"] {
            any = any.add(Expr::col(Alias::new(col)).like(LikeExpr::new(pat.clone()).escape('\\')));
        }
        cond = cond.add(any);
    }

    let (sql, sea_values) = Query::select()
        .columns([
            Alias::new("id"),
            Alias::new("genre"),
            Alias::new("format"),
            Alias::new("sample_rate"),
            Alias::new("lra"),
            Alias::new("dr_score"),
            Alias::new("musical_key"),
        ])
        .from(Alias::new("tracks"))
        .cond_where(cond)
        .order_by(Alias::new("id"), Order::Asc)
        .build(SqliteQueryBuilder);

    let rusqlite_params: Vec<rusqlite::types::Value> = sea_values.into_iter().map(sea_to_rusqlite_value).collect();

    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(rusqlite_params.iter()))?;

    let mut track_ids = Vec::new();
    let mut genres = BTreeMap::<String, u64>::new();
    let mut formats = BTreeMap::<String, u64>::new();
    let mut sample_rates = BTreeMap::<u32, u64>::new();
    let mut lra_buckets = BTreeMap::<&'static str, u64>::new();
    let mut keys = BTreeMap::<String, u64>::new();
    let mut total = 0_u64;
    let limit = criteria.bounded_limit();

    // Borrowed column reads + keyed counters: this loop runs once per matching track (300K+ on big libraries).
    while let Some(r) = rows.next()? {
        let (Ok(id), Ok(genre), Ok(format), Ok(sr), Ok(lra), Ok(dr), Ok(key)) = (
            r.get_ref(0).and_then(|v| Ok(v.as_str()?)),
            r.get_ref(1).and_then(|v| Ok(v.as_str()?)),
            r.get_ref(2).and_then(|v| Ok(v.as_str()?)),
            r.get::<_, u32>(3),
            r.get::<_, Option<f32>>(4),
            r.get::<_, Option<f32>>(5),
            r.get_ref(6).and_then(|v| Ok(v.as_str_or_null()?)),
        ) else {
            continue;
        };
        if id_filter.as_ref().is_some_and(|f| !f.contains(id)) {
            continue;
        }
        total += 1;
        if track_ids.len() < limit {
            track_ids.push(id.to_string());
        }
        for g in genre.split(';').map(str::trim) {
            bump(&mut genres, g);
        }
        bump(&mut formats, format);
        if let Some(k) = key {
            bump(&mut keys, k);
        }
        *sample_rates.entry(sr).or_insert(0) += 1;
        let dr_lbl = match dr.or(lra) {
            Some(v) if v >= 12.0 => "DR 12+ (Audiophile)",
            Some(v) if v >= 8.0 => "DR 8–12 (Dynamic)",
            Some(_) => "DR <8 (Loud)",
            None => "Unanalyzed",
        };
        *lra_buckets.entry(dr_lbl).or_insert(0) += 1;
    }
    let sample_rates: BTreeMap<String, u64> = sample_rates.into_iter().map(|(sr, n)| (format!("{:.1} kHz", f64::from(sr) / 1000.0), n)).collect();
    let lra_buckets: BTreeMap<String, u64> = lra_buckets.into_iter().map(|(k, n)| (k.to_string(), n)).collect();

    Ok(LensResult {
        total_tracks: total,
        track_ids,
        genres: sorted_buckets(genres),
        formats: sorted_buckets(formats),
        sample_rates: sorted_buckets(sample_rates),
        lra_buckets: sorted_buckets(lra_buckets),
        keys: sorted_buckets(keys),
    })
}

fn bump(map: &mut BTreeMap<String, u64>, key: &str) {
    match map.get_mut(key) {
        Some(n) => *n += 1,
        None => {
            map.insert(key.to_string(), 1);
        }
    }
}

fn sorted_buckets(map: BTreeMap<String, u64>) -> Vec<FacetBucket> {
    let mut out: Vec<FacetBucket> = map.into_iter().map(|(label, count)| FacetBucket { label, count }).collect();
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
