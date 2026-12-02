//! The Genres page's grid as a listing: the cards of `GroupKind::Genre`, by most albums or by name, optionally with
//! the canonical genres the library holds no tracks of (cards with no tracks and no albums).

use super::Order;
use crate::Result;
use crate::library_query::{GROUP_KEYS, group_count, group_parts};
use orbis_types::library_query::{CANONICAL_GENRES, GenreCards, GroupKind};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

/// Albums desc, tracks desc, name, then first appearance (unique).
const BY_ALBUMS: [(&str, bool); 4] = [("g.albums", true), ("g.n", true), ("sort_key(g.name)", false), ("g.first", false)];

/// `FROM … WHERE 1` over the genre cards (`g.key`, `g.name`, `g.n`, `g.albums`, `g.first`, `g.fid`): `groups_from`
/// for genres, plus (`include_all`) one card per canonical genre no card has, whose name is the `?` JSON array.
fn cards_from(include_all: bool) -> String {
    let (key, name, albums, filter) = group_parts(GroupKind::Genre);
    let extra = if include_all {
        format!(
            " UNION ALL SELECT sort_key(j.value), j.value, 0, 0, 9223372036854775807, '' FROM json_each(?) j \
               WHERE NOT EXISTS (SELECT 1 FROM tracks t WHERE t.visible = 1 AND {filter} AND {key} = sort_key(j.value))"
        )
    } else {
        String::new()
    };
    format!(
        " FROM (SELECT s.key, {name} AS name, s.n, s.albums, s.first, f.id AS fid \
           FROM (SELECT {key} AS key, COUNT(*) AS n, {albums} AS albums, MIN(t.lib_order) AS first \
                 FROM tracks t WHERE t.visible = 1 AND {filter} GROUP BY {key}) s \
           CROSS JOIN tracks f ON f.visible = 1 AND f.lib_order = s.first{extra}) g WHERE 1"
    )
}

pub(super) fn order(cards: GenreCards) -> Order {
    let args = if cards.include_all { vec![Value::Text(serde_json::to_string(&CANONICAL_GENRES).unwrap_or_default())] } else { Vec::new() };
    Order { from_where: cards_from(cards.include_all), args, keys: if cards.by_albums { BY_ALBUMS.to_vec() } else { GROUP_KEYS.to_vec() } }
}

pub(super) fn count(conn: &Connection, cards: GenreCards) -> Result<u64> {
    if !cards.include_all {
        return group_count(conn, GroupKind::Genre);
    }
    let o = order(cards);
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*){}", o.from_where))?.query_row(params_from_iter(&o.args), |r| r.get(0))?;
    Ok(n as u64)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "genres_tests.rs"]
mod tests;
