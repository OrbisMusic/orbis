use super::{Order, albums, artists};
use crate::Result;
use orbis_types::alpha::{AlphaIndex, AlphaTarget};
use orbis_types::library_query::{AlbumSort, Listing, QuerySort};
use rusqlite::Connection;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "alpha_tests.rs"]
mod tests;

pub(super) fn alpha_expr(target: &AlphaTarget) -> Option<&'static str> {
    match target {
        AlphaTarget::Albums(q) if target.is_alpha() => Some(if q.sort == AlbumSort::ByArtist { "g.artist" } else { "g.album" }),
        AlphaTarget::Artists(_) if target.is_alpha() => Some("g.name"),
        AlphaTarget::Tracks(q) => match q.sort {
            QuerySort::Title => Some("tracks.title_sort"),
            QuerySort::Artist => Some("tracks.artist_sort"),
            QuerySort::Album => Some("tracks.album_sort"),
            QuerySort::Genre => Some("tracks.genre_sort"),
            QuerySort::Format => Some("lower(tracks.format)"),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn alpha_index(conn: &Connection, target: &AlphaTarget) -> Result<AlphaIndex> {
    let Some(expr) = alpha_expr(target) else {
        return Ok(AlphaIndex::default());
    };
    let order = match target {
        AlphaTarget::Albums(q) => albums::order(q),
        AlphaTarget::Artists(q) => artists::order(q),
        AlphaTarget::Tracks(q) => Order::of(&Listing::Tracks(q.clone())),
    };
    let select = format!("alpha_bucket_idx({expr})");
    let mut offsets = [None; 27];
    let mut idx = 0_u64;
    let mut filled = 0_usize;
    order.scan(conn, &select, None, i64::MAX as u64, |row| {
        if filled < 27
            && let Ok(b) = usize::try_from(row.get::<_, i64>(0)?)
            && b < 27
            && offsets[b].is_none()
        {
            offsets[b] = Some(idx);
            filled += 1;
        }
        idx += 1;
        Ok(())
    })?;
    Ok(AlphaIndex { offsets })
}
