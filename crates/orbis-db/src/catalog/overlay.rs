//! The online overlay: verified online data laid over the file tags for display, never written to the files.

use orbis_types::catalog_keys::{KeyMove, Renames, artist_key, norm_key};
use orbis_types::{AlbumMetadata, ArtistMetadata, Track, TrackMetadata};
use std::collections::HashMap;

/// (disc, track number) a track sits at on its release, by track id.
pub(crate) type ReleasePos = HashMap<String, (Option<u16>, u16)>;

/// Canonical titles and downloaded covers replace what the files say (re-applied on every refresh, since a rescan
/// restores file tags). Covers only fill tracks that have none of their own. Verified names also rename the album
/// (placeholder tags like "Local Library") and the artist (uploader names like "BONDshineOficial" -> "Bond"); every key
/// that changes is recorded in `renames`. `albums` is keyed by the tags' cluster key, `artists` by the tags' artist key.
/// Returns whether anything changed and each numbered track's release position.
pub(crate) fn overlay_tracks(
    tracks: &mut [Track],
    albums: &HashMap<String, AlbumMetadata>,
    track_meta: &HashMap<String, TrackMetadata>,
    artists: &HashMap<String, ArtistMetadata>,
    renames: &mut Renames,
) -> (bool, ReleasePos) {
    let clean = |s: Option<&str>| s.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let mut changed = false;
    let mut release_pos = ReleasePos::new();
    for tr in tracks.iter_mut() {
        let old_ck = tr.cluster_key();
        let tm = track_meta.get(&tr.id);
        let album = albums.get(&old_ck);
        let online_tr = album.and_then(|a| a.online_tracks.iter().find(|o| o.track_id == tr.id));
        let listed = album.and_then(|a| a.tracklist.iter().find(|e| e.track_id == tr.id));
        // The file's own number first (the user's edition), then this album's tracklist: a track's
        // metadata may number it on another release (a compilation).
        let numbered = tr
            .file_position()
            .map(|(disc, n)| (disc.or(tm.and_then(|m| m.disc_number)), Some(n)))
            .or_else(|| online_tr.or(listed).map(|o| (o.disc_number, o.track_number)).filter(|(_, n)| n.is_some()))
            .or_else(|| {
                tm.filter(|m| m.track_number.is_some() && m.canonical_album.as_deref().is_none_or(|a| norm_key(a) == norm_key(&tr.album)))
                    .map(|m| (m.disc_number, m.track_number))
            });
        if let Some((disc, Some(n))) = numbered {
            release_pos.insert(tr.id.clone(), (disc, n));
        }
        // The user's own tags win: a tagged file only takes catalog names when its title is a placeholder
        // (file name, "Track 01") or differs by case alone. Untagged rips (no real album) take everything.
        let tagged = tr.has_album();
        let user_of = |k: &str| tm.and_then(|m| m.field_sources.get(k)).map(String::as_str) == Some("user");
        let title = (!user_of("title"))
            .then(|| {
                clean(tm.and_then(|m| m.canonical_title.as_deref()).or(online_tr.map(|o| o.title.as_str())))
                    .filter(|t| !tagged || title_is_placeholder(tr) || norm_key(t) == norm_key(&tr.title))
            })
            .flatten();
        if let Some(t) = title
            && tr.title != t
        {
            tr.title = t;
            changed = true;
        }
        if tr.cover_path.is_none() {
            let cover = tm
                .and_then(|m| m.cover_path.as_deref())
                .into_iter()
                .chain(album.and_then(|a| a.cover_path.as_deref()))
                .map(std::path::PathBuf::from)
                .find(|p| p.is_file());
            if let Some(c) = cover {
                tr.cover_path = Some(c);
                changed = true;
            }
        }
        // Only placeholder albums ("Local Library") are renamed: catalog searches ignore the album tag
        // and often return a compilation, which would split a correctly tagged album apart.
        // The track's own verified release wins; the album's only covers tracks on its tracklist.
        let album_name =
            clean(tm.and_then(|m| m.canonical_album.as_deref())).or_else(|| clean(online_tr.and(album).and_then(|a| a.canonical_title.as_deref())));
        if !user_of("album")
            && !tr.has_album()
            && let Some(a) = album_name
            && tr.album != a
        {
            tr.album = a;
            changed = true;
        }
        let old_artist = tr.artist.clone();
        let artist_placeholder = !tagged || tr.artist.trim().is_empty() || tr.artist.eq_ignore_ascii_case("Unknown Artist");
        if !user_of("artist")
            && artist_placeholder
            && let Some(c) = clean(artists.get(&artist_key(&tr.artist)).and_then(|m| m.canonical_name.as_deref()))
            && tr.artist != c
        {
            tr.artist = c;
            changed = true;
            let (old, new) = (artist_key(&old_artist), artist_key(&tr.artist));
            if old != new {
                renames.artists.insert(KeyMove { old, new, title: tr.artist.clone(), subtitle: String::new() });
            }
        }
        let new_ck = tr.cluster_key();
        if new_ck != old_ck {
            renames.albums.insert(KeyMove { old: old_ck, new: new_ck, title: tr.album.clone(), subtitle: tr.artist.clone() });
        }
    }
    (changed, release_pos)
}

/// [`overlay_tracks`], then each album in release order, over a whole display list (the tests' oracle).
#[cfg(test)]
pub(crate) fn apply_online_overlay(
    tracks: &mut [Track],
    albums: &HashMap<String, AlbumMetadata>,
    track_meta: &HashMap<String, TrackMetadata>,
    artists: &HashMap<String, ArtistMetadata>,
    renames: &mut Renames,
) -> bool {
    let (changed, release_pos) = overlay_tracks(tracks, albums, track_meta, artists, renames);
    order_albums_by_release(tracks, &release_pos) || changed
}

/// Puts each album's tracks in release order (disc, then track number). Tracks only swap among their own
/// album's slots, so the library order around them stays; unnumbered tracks keep their order after the numbered.
/// With no known disc, a track's folder stands in for it, so "CD1/01" and "CD2/01" don't interleave.
pub(crate) fn order_albums_by_release(tracks: &mut [Track], release_pos: &ReleasePos) -> bool {
    if release_pos.is_empty() {
        return false;
    }
    let mut slots_by_album: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, t) in tracks.iter().enumerate().filter(|(_, t)| t.has_album()) {
        slots_by_album.entry(t.cluster_key()).or_default().push(i);
    }
    let mut moved = false;
    for slots in slots_by_album.values().filter(|s| s.len() > 1) {
        let folder = |j: usize| tracks[slots[j]].audio_path.parent().map(std::path::Path::to_path_buf);
        let mut folders: Vec<_> = (0..slots.len()).map(folder).collect();
        folders.sort();
        folders.dedup();
        let folder_disc = |j: usize| folders.binary_search(&folder(j)).map_or(0, |i| u16::try_from(i + 1).unwrap_or(u16::MAX));
        let mut order: Vec<usize> = (0..slots.len()).collect();
        order.sort_by_key(|&j| match release_pos.get(&tracks[slots[j]].id) {
            Some(&(disc, n)) => (disc.unwrap_or_else(|| folder_disc(j)), n),
            None => (u16::MAX, u16::MAX),
        });
        // cur[j]: which original album position sits in slots[j] right now.
        let mut cur: Vec<usize> = (0..slots.len()).collect();
        for (j, want) in order.into_iter().enumerate() {
            let Some(from) = cur.iter().position(|&x| x == want) else { continue };
            if from != j {
                tracks.swap(slots[j], slots[from]);
                cur.swap(j, from);
                moved = true;
            }
        }
    }
    moved
}

/// True when the title is not a real tag: empty, only digits, "Track 01", or the file name itself.
fn title_is_placeholder(tr: &Track) -> bool {
    let t = norm_key(&tr.title);
    let stem = tr.audio_path.file_stem().map(|s| norm_key(&s.to_string_lossy()));
    t.is_empty()
        || t.chars().all(|c| c.is_ascii_digit())
        || t.strip_prefix("track").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        || stem.is_some_and(|s| s == t)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
