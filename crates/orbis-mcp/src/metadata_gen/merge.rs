use super::identity::album_total_from_tags;
use crate::metadata_online::{OnlineRelease, OnlineTrack, match_tracks};
use orbis_types::{AlbumMetadata, Credit, CreditRole, MetadataCredit, OnlineTrackInfo, Track, TrackMetadata};
use std::collections::HashMap;
use std::path::Path;

/// Whether the album holds a value for one of [`orbis_types::ALBUM_FACT_FIELDS`].
fn album_fact_present(a: &AlbumMetadata, field: &str) -> bool {
    match field {
        "release_date" => a.release_date.is_some(),
        "record_label" => a.record_label.is_some(),
        "catalog_number" => a.catalog_number.is_some(),
        "country" => a.country.is_some(),
        "recording_studio" => a.recording_studio.is_some(),
        "release_type" => a.release_type.is_some(),
        "recording_period" => a.recording_period.is_some(),
        "genres" => !a.genres.is_empty(),
        "producers" => !a.producers.is_empty(),
        "engineers" => !a.engineers.is_empty(),
        "personnel" => !a.personnel.is_empty(),
        "awards" => !a.awards.is_empty(),
        "chart_peaks" => !a.chart_peaks.is_empty(),
        "barcode" => a.barcode.is_some(),
        "copyright" => a.copyright.is_some(),
        "total_tracks" => a.total_tracks.is_some(),
        "total_discs" => a.total_discs.is_some(),
        _ => false,
    }
}

/// Marks every fact the model filled as `ai`; catalog and tag values then overwrite field and source.
pub(super) fn stamp_ai_album(album: &mut AlbumMetadata) {
    for &f in orbis_types::ALBUM_FACT_FIELDS {
        if album_fact_present(album, f) {
            album.field_sources.insert(f.into(), "ai".into());
        }
    }
}

/// Tags beat every catalog: the most common non-empty tag value across the album's tracks wins.
pub(super) fn apply_tag_facts(album: &mut AlbumMetadata, facts: &HashMap<String, orbis_types::TagFacts>) {
    fn most_common<T: Clone + Eq + std::hash::Hash + Ord>(vals: impl Iterator<Item = T>) -> Option<T> {
        let mut counts: HashMap<T, usize> = HashMap::new();
        for v in vals {
            *counts.entry(v).or_default() += 1;
        }
        counts.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0))).map(|(v, _)| v)
    }
    let mut tagged = Vec::new();
    if let Some(v) = most_common(facts.values().filter_map(|f| f.label.clone())) {
        album.record_label = Some(v);
        tagged.push("record_label");
    }
    if let Some(v) = most_common(facts.values().filter_map(|f| f.catalog_number.clone())) {
        album.catalog_number = Some(v);
        tagged.push("catalog_number");
    }
    if let Some(v) = most_common(facts.values().filter_map(|f| f.barcode.clone())) {
        album.barcode = Some(v);
        tagged.push("barcode");
    }
    if let Some(v) = album_total_from_tags(facts) {
        album.total_tracks = Some(v);
        tagged.push("total_tracks");
    }
    if let Some(v) = most_common(facts.values().filter_map(|f| f.total_discs)) {
        album.total_discs = Some(v);
        tagged.push("total_discs");
    }
    for f in tagged {
        album.field_sources.insert(f.into(), "tags".into());
    }
}

/// Verified catalog facts win over the model's guesses; the model's prose fields are kept.
pub(super) fn apply_release(album: &mut AlbumMetadata, rel: &OnlineRelease, cover: Option<&Path>, tracks: &[Track]) {
    album.canonical_title = Some(rel.album_title.clone());
    album.canonical_artist = Some(rel.artist.clone());
    album.online_source = Some(rel.source.into());
    let src = rel.source.to_lowercase();
    let sources = &mut album.field_sources;
    let mut keep = |field: &str, dst: &mut Option<String>, val: &Option<String>| {
        if val.is_some() {
            dst.clone_from(val);
            sources.insert(field.into(), src.clone());
        }
    };
    keep("release_date", &mut album.release_date, &rel.release_date);
    keep("record_label", &mut album.record_label, &rel.label);
    keep("country", &mut album.country, &rel.country);
    keep("catalog_number", &mut album.catalog_number, &rel.catalog_number);
    keep("release_type", &mut album.release_type, &rel.release_type);
    keep("copyright", &mut album.copyright, &rel.copyright);
    keep("barcode", &mut album.barcode, &rel.barcode);
    for (field, dst, val) in [("total_tracks", &mut album.total_tracks, rel.total_tracks), ("total_discs", &mut album.total_discs, rel.total_discs)] {
        if val.is_some() {
            *dst = val;
            album.field_sources.insert(field.into(), src.clone());
        }
    }
    album.musicbrainz_release_id.clone_from(&rel.mb_release_id);
    album.itunes_collection_id = rel.itunes_collection_id;
    if let Some(g) = &rel.genre
        && !album.genres.iter().any(|x| x.eq_ignore_ascii_case(g))
    {
        album.genres.insert(0, g.clone());
        album.field_sources.insert("genres".into(), src.clone());
    }
    if let Some(c) = cover {
        album.cover_path = Some(c.to_string_lossy().into_owned());
    }
    // Catalog credits are facts: merge them into the AI dossier without duplicating names.
    let mut prod_pos = 0;
    for c in rel.credits.iter().chain(rel.tracks.iter().flat_map(|t| &t.credits)) {
        if c.role == "producer" {
            if !album.producers.iter().any(|x| x.eq_ignore_ascii_case(&c.name)) {
                album.producers.insert(prod_pos, c.name.clone());
                prod_pos += 1;
                album.field_sources.insert("producers".into(), src.clone());
            }
        } else if !album.personnel.iter().any(|x| x.name.eq_ignore_ascii_case(&c.name) && x.role.eq_ignore_ascii_case(&c.role)) {
            album.personnel.push(c.clone());
            album.field_sources.insert("personnel".into(), src.clone());
        }
    }
    if rel.tracks.is_empty() {
        // The catalog found the release but not its songs (second lookup failed): keep the AI's tracklist.
        link_ai_tracklist(album, tracks);
        album.online_tracks.clear();
        return;
    }
    album.tracklist = rel
        .tracks
        .iter()
        .map(|o| OnlineTrackInfo {
            track_id: String::new(),
            title: o.title.clone(),
            track_number: o.track_number,
            disc_number: o.disc_number,
            isrc: o.isrc.clone(),
        })
        .collect();
    for (t, m) in tracks.iter().zip(match_tracks(tracks, &rel.tracks)) {
        if let Some(i) = m {
            album.tracklist[i].track_id = t.id.clone();
        }
    }
    album.online_tracks = album.tracklist.iter().filter(|e| !e.track_id.is_empty()).cloned().collect();
}

/// Cleans the AI's tracklist (drops echoed placeholders) and pins library track ids onto the entries they match.
pub(super) fn link_ai_tracklist(album: &mut AlbumMetadata, tracks: &[Track]) {
    album.tracklist.retain(|e| !e.title.trim().is_empty() && e.title != "...");
    let as_online: Vec<OnlineTrack> = album
        .tracklist
        .iter()
        .map(|e| OnlineTrack { title: e.title.clone(), track_number: e.track_number, disc_number: e.disc_number, ..Default::default() })
        .collect();
    for e in &mut album.tracklist {
        e.track_id.clear();
    }
    for (t, m) in tracks.iter().zip(match_tracks(tracks, &as_online)) {
        if let Some(i) = m {
            album.tracklist[i].track_id = t.id.clone();
        }
    }
}

/// MusicBrainz relationship type -> graph role; `None` for types the graph doesn't track (photography, liner notes…).
fn graph_role(c: &MetadataCredit) -> Option<CreditRole> {
    Some(match c.role.as_str() {
        "producer" | "co-producer" | "executive producer" => CreditRole::Producer,
        "mastering" => CreditRole::Mastering,
        "engineer" | "mix" | "recording" | "sound" | "balance" | "audio" => CreditRole::Engineer,
        "composer" | "writer" => CreditRole::Composer,
        "arranger" => CreditRole::Arranger,
        "conductor" => CreditRole::Conductor,
        "performer" => CreditRole::Soloist,
        _ => return None,
    })
}

/// Album-level credits go on every matched local track; recording-level ones only on their own track.
pub(super) fn catalog_credits(rel: &OnlineRelease, tracks: &[Track]) -> Vec<Credit> {
    let mut out = Vec::new();
    for (t, m) in tracks.iter().zip(match_tracks(tracks, &rel.tracks)) {
        let Some(m) = m else { continue };
        for c in rel.credits.iter().chain(&rel.tracks[m].credits) {
            if let Some(role) = graph_role(c)
                && !out.iter().any(|x: &Credit| x.track_id == t.id && x.role == role && x.person.eq_ignore_ascii_case(&c.name))
            {
                out.push(Credit { track_id: t.id.clone(), person: c.name.clone(), role });
            }
        }
    }
    out
}

pub fn apply_online_track(meta: &mut TrackMetadata, info: &OnlineTrackInfo, source: Option<&str>) {
    meta.canonical_title = Some(info.title.clone());
    meta.track_number = info.track_number.or(meta.track_number);
    meta.disc_number = info.disc_number.or(meta.disc_number);
    if info.isrc.is_some() {
        meta.isrc.clone_from(&info.isrc);
    }
    meta.online_source = source.map(str::to_string);
    if let Some(src) = source.map(str::to_lowercase) {
        for (field, set) in [("track_number", info.track_number.is_some()), ("disc_number", info.disc_number.is_some()), ("isrc", info.isrc.is_some())] {
            if set {
                meta.field_sources.insert(field.into(), src.clone());
            }
        }
    }
}

/// Marks the facts the model filled for a track as `ai`; catalog and measured values overwrite them.
pub(super) fn stamp_ai_track(meta: &mut TrackMetadata) {
    let present = [
        ("release_year", meta.release_year.is_some()),
        ("genre", meta.genre.is_some()),
        ("bpm", meta.bpm.is_some()),
        ("musical_key", meta.musical_key.is_some()),
        ("composers", !meta.composers.is_empty()),
        ("lyricists", !meta.lyricists.is_empty()),
        ("producers", !meta.producers.is_empty()),
        ("performers", !meta.performers.is_empty()),
    ];
    for (field, set) in present {
        if set {
            meta.field_sources.insert(field.into(), "ai".into());
        }
    }
}
