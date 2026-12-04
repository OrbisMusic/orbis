//! Smart playlist rules as SQL over the catalog (the ids a playlist holds, and how many tracks match). Likes, ratings and
//! play counts are the catalog's mirror of the session; "last played" comes from the history the caller sends.

use crate::OrbisStore;
use crate::Result;
use orbis_types::catalog_keys::sort_key;
use orbis_types::{Condition, Rule, RuleField, RuleGroup, RuleOp, SmartRules, SmartSort};
use rusqlite::params_from_iter;
use rusqlite::types::Value;

const DAY: f64 = 86_400.0;

const TITLE: &str = "IIF(tracks.disp_sig IS NULL, tracks.title, tracks.disp_title)";
const ARTIST: &str = "IIF(tracks.disp_sig IS NULL, tracks.artist, tracks.disp_artist)";
const ALBUM: &str = "IIF(tracks.disp_sig IS NULL, tracks.album, tracks.disp_album)";

/// One condition. An unfinished value (a blank number or day count) leaves the condition out, as the editor shows while
/// typing, rather than emptying the list.
fn cond(c: &Condition, now: u64, args: &mut Vec<Value>) -> String {
    let v = c.value.trim();
    match c.field {
        RuleField::Title | RuleField::Artist | RuleField::Album | RuleField::Genre | RuleField::Format => {
            let col = match c.field {
                RuleField::Title => TITLE,
                RuleField::Artist => ARTIST,
                RuleField::Album => ALBUM,
                RuleField::Genre => "tracks.genre",
                _ => "tracks.format",
            };
            args.push(sort_key(v).into());
            match c.op {
                RuleOp::NotContains => format!("NOT contains_ci({col}, ?)"),
                RuleOp::Is => format!("sort_key(trim({col})) = ?"),
                RuleOp::IsNot => format!("sort_key(trim({col})) != ?"),
                _ => format!("contains_ci({col}, ?)"),
            }
        }
        RuleField::LastPlayed | RuleField::Added => {
            let Ok(days) = v.parse::<f64>() else { return "1".into() };
            let at = if c.field == RuleField::Added { "COALESCE(tracks.added_at, 0)" } else { "COALESCE(l.at, 0)" };
            args.push((days * DAY).into());
            let within = format!("({at} > 0 AND MAX({now} - {at}, 0) <= ?)");
            if c.op == RuleOp::InLast { within } else { format!("NOT {within}") }
        }
        RuleField::Liked => {
            let liked = "EXISTS (SELECT 1 FROM likes WHERE likes.track_id = tracks.id)";
            if c.op == RuleOp::Is { liked.into() } else { format!("NOT {liked}") }
        }
        f => {
            let Ok(want) = v.parse::<f64>() else { return "1".into() };
            let have = match f {
                RuleField::Rating => "tracks.rating",
                RuleField::Plays => "tracks.play_count",
                RuleField::Year => "tracks.year",
                RuleField::SampleRate => "(tracks.sample_rate / 1000.0)",
                RuleField::BitDepth => "tracks.bit_depth",
                _ => "(tracks.duration / 60.0)",
            };
            args.push(want.into());
            // A track with no value (no year) matches no comparison.
            let test = match c.op {
                RuleOp::AtMost => format!("{have} <= ? + 1e-9"),
                RuleOp::Is => format!("abs({have} - ?) < 1e-6"),
                RuleOp::IsNot => format!("abs({have} - ?) >= 1e-6"),
                _ => format!("{have} >= ? - 1e-9"),
            };
            format!("COALESCE({test}, 0)")
        }
    }
}

/// An empty group matches everything, for "any" too.
fn group(g: &RuleGroup, now: u64, args: &mut Vec<Value>) -> String {
    if g.rules.is_empty() {
        return "1".into();
    }
    let parts: Vec<String> = g
        .rules
        .iter()
        .map(|r| match r {
            Rule::Cond(c) => cond(c, now, args),
            Rule::Group(g) => group(g, now, args),
        })
        .collect();
    format!("({})", parts.join(if g.any { " OR " } else { " AND " }))
}

fn mentions_last(g: &RuleGroup) -> bool {
    g.rules.iter().any(|r| match r {
        Rule::Cond(c) => c.field == RuleField::LastPlayed,
        Rule::Group(g) => mentions_last(g),
    })
}

/// `SELECT {select} FROM … WHERE …{order}`: the join of the history only when the rules or the sort read it.
fn statement(select: &str, rules: &SmartRules, last: &[(String, u64)], now: u64, sorted: bool) -> Result<(String, Vec<Value>)> {
    let mut args: Vec<Value> = Vec::new();
    let mut sql = format!("SELECT {select} FROM tracks");
    if mentions_last(&rules.root) || (sorted && rules.sort == SmartSort::LastPlayed) {
        sql.push_str(
            " LEFT JOIN (SELECT CAST(json_extract(value, '$[0]') AS TEXT) AS id, CAST(json_extract(value, '$[1]') AS INTEGER) AS at \
             FROM json_each(?)) l ON l.id = tracks.id",
        );
        args.push(serde_json::to_string(last)?.into());
    }
    let test = group(&rules.root, now, &mut args);
    sql.push_str(&format!(" WHERE tracks.visible = 1 AND {test}"));
    if sorted {
        sql.push_str(match rules.sort {
            SmartSort::Natural => " ORDER BY tracks.lib_order",
            SmartSort::Title => " ORDER BY tracks.title_sort, tracks.lib_order",
            SmartSort::Artist => " ORDER BY tracks.artist_sort, tracks.album_sort, tracks.title_sort, tracks.lib_order",
            SmartSort::Album => " ORDER BY tracks.album_sort, tracks.title_sort, tracks.lib_order",
            SmartSort::Rating => " ORDER BY (tracks.rating = 0), tracks.rating DESC, tracks.lib_order",
            SmartSort::MostPlayed => " ORDER BY tracks.play_count DESC, tracks.lib_order",
            SmartSort::LastPlayed => " ORDER BY COALESCE(l.at, 0) DESC, tracks.lib_order",
            SmartSort::Added => " ORDER BY tracks.rowid DESC, tracks.lib_order",
        });
        sql.push_str(" LIMIT ?");
        args.push(rules.limit.map_or(10_000, i64::from).clamp(1, 10_000).into());
    }
    Ok((sql, args))
}

/// The ids matching `rules` in the playlist's order, cut to its limit.
pub(super) fn ids(store: &OrbisStore, rules: &SmartRules, last: &[(String, u64)], now: u64) -> Result<Vec<String>> {
    let (sql, args) = statement("tracks.id", rules, last, now, true)?;
    let mut stmt = store.conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// How many tracks the rule tree matches (the editor's "n match"), whatever the sort and limit.
pub(super) fn count(store: &OrbisStore, rules: &SmartRules, last: &[(String, u64)], now: u64) -> Result<u64> {
    let (sql, args) = statement("COUNT(*)", rules, last, now, false)?;
    let n: i64 = store.conn.prepare_cached(&sql)?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n.max(0) as u64)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use orbis_types::Track;

    fn track(id: &str, title: &str, genre: &str, bits: u8) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: "A".into(),
            artist: "X".into(),
            genre: genre.into(),
            duration: 120.0,
            sample_rate: 44_100,
            bit_depth: bits,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/x/{id}.flac").into(),
        }
    }

    fn cond_rule(field: RuleField, op: RuleOp, value: &str) -> Rule {
        Rule::Cond(Condition { field, op, value: value.into() })
    }

    #[test]
    fn rules_match_in_sql_like_the_old_evaluation() {
        let dir = std::env::temp_dir().join(format!("orbis-smart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, store, _) = crate::testing::open(&dir, "db.sqlite");
        let tracks = vec![track("1", "So What", "Jazz", 16), track("2", "Blue", "Jazz", 24), track("3", "Rain", "Pop", 24)];
        db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(std::sync::Arc::new(tracks)).unwrap();
        let rules = |any: bool, rules: Vec<Rule>| SmartRules { root: RuleGroup { any, rules }, ..Default::default() };
        let run = |r: &SmartRules| ids(&store, r, &[], 1_000).unwrap();
        assert_eq!(run(&rules(false, vec![cond_rule(RuleField::Genre, RuleOp::Is, "jazz")])), ["1", "2"]);
        assert_eq!(run(&rules(false, vec![cond_rule(RuleField::BitDepth, RuleOp::AtLeast, "24"), cond_rule(RuleField::Title, RuleOp::Contains, "bl")])), ["2"]);
        assert_eq!(run(&rules(true, vec![cond_rule(RuleField::Title, RuleOp::Is, "rain"), cond_rule(RuleField::Title, RuleOp::NotContains, "o")])), ["2", "3"]);
        assert_eq!(run(&rules(false, vec![cond_rule(RuleField::Plays, RuleOp::AtLeast, "")])), ["1", "2", "3"], "a blank value is ignored");
        assert_eq!(run(&rules(false, vec![cond_rule(RuleField::Year, RuleOp::AtMost, "2000")])), Vec::<String>::new(), "no year matches nothing");
        assert_eq!(count(&store, &rules(false, vec![cond_rule(RuleField::Genre, RuleOp::Is, "jazz")]), &[], 1_000).unwrap(), 2);
        let last = [("1".to_owned(), 900_u64)];
        let recent = rules(false, vec![cond_rule(RuleField::LastPlayed, RuleOp::InLast, "1")]);
        assert_eq!(ids(&store, &recent, &last, 1_000).unwrap(), ["1"]);
        let limited = SmartRules { limit: Some(1), ..Default::default() };
        assert_eq!(run(&limited), ["1"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
