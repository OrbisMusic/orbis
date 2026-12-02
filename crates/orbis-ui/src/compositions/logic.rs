use crate::composers::logic::ClassicalViewState;
use orbis_types::classical_view::{ClassicalSort, album_without_disc};
use orbis_types::{ClassicalGraphIndex, Track};
use std::collections::HashMap;

pub fn sort_label_key(sort: ClassicalSort) -> &'static str {
    match sort {
        ClassicalSort::ByName => "compositions.sort_title",
        ClassicalSort::ByCount => "compositions.sort_performances",
    }
}

/// One performance of a work: its movements from one album by one performer.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Stable identity (album without disc marker | artist, lowercase), used to pin a reference recording.
    pub key: String,
    pub album: String,
    pub performer: String,
    pub track_indices: Vec<usize>,
    pub duration: f64,
    /// Earliest tagged year among its movements.
    pub year: Option<u16>,
}

/// Order of the recordings listed under one work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordingSort {
    /// Library order (first seen).
    #[default]
    Library,
    /// Conductor first when credited, else the performer.
    Performer,
    /// Oldest first; untagged years last.
    Year,
    /// Shortest first.
    Duration,
}

impl RecordingSort {
    pub fn next(self) -> Self {
        match self {
            Self::Library => Self::Performer,
            Self::Performer => Self::Year,
            Self::Year => Self::Duration,
            Self::Duration => Self::Library,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Library => "compositions.rec_sort_library",
            Self::Performer => "compositions.rec_sort_performer",
            Self::Year => "compositions.rec_sort_year",
            Self::Duration => "compositions.rec_sort_duration",
        }
    }

    /// The recordings in this order with the pinned reference first; ties keep library order.
    pub fn apply<'a>(self, recs: &'a [Recording], pinned: Option<&str>) -> Vec<&'a Recording> {
        let mut out: Vec<&Recording> = recs.iter().collect();
        match self {
            Self::Library => {}
            Self::Performer => out.sort_by_cached_key(|r| r.performer.to_lowercase()),
            Self::Year => out.sort_by_key(|r| r.year.unwrap_or(u16::MAX)),
            Self::Duration => out.sort_by(|a, b| a.duration.total_cmp(&b.duration)),
        }
        out.sort_by_key(|r| Some(r.key.as_str()) != pinned);
        out
    }
}

/// Splits a work's tracks into recordings keyed by lowercase (album without disc marker, artist), in first-seen order.
/// The performer shown is the tagged conductor/orchestra/soloist when there is one, else the track artist.
pub(super) fn group_recordings(tracks: &[Track], list: &[usize], graph: &ClassicalGraphIndex) -> Vec<Recording> {
    let mut out: Vec<Recording> = Vec::new();
    let mut idx: HashMap<(String, String), usize> = HashMap::new();
    for &i in list {
        let t = &tracks[i];
        let album = album_without_disc(&t.album);
        let k = (album.to_lowercase(), t.artist.to_lowercase());
        let at = *idx.entry(k.clone()).or_insert_with(|| {
            let performer = graph.performers_by_track.get(&t.id).filter(|v| !v.is_empty()).map_or_else(|| t.artist.clone(), |v| v.join(" · "));
            out.push(Recording { key: format!("{}|{}", k.0, k.1), album: album.to_string(), performer, track_indices: Vec::new(), duration: 0.0, year: None });
            out.len() - 1
        });
        let rec = &mut out[at];
        rec.track_indices.push(i);
        rec.duration += t.duration;
        if let Some(&y) = graph.year_by_track.get(&t.id) {
            rec.year = Some(rec.year.map_or(y, |old| old.min(y)));
        }
    }
    // Library order is not movement order (discs, odd track numbers); untagged movements keep theirs at the end.
    for rec in &mut out {
        rec.track_indices.sort_by_key(|&i| graph.movement_idx_by_track.get(&tracks[i].id).copied().unwrap_or(u32::MAX));
    }
    out
}

/// Splits one work's tracks into performances; title-only groups are separate tracks, so each track is its own recording.
pub(super) fn work_recordings(key: &str, tracks: &[Track], list: &[usize], graph: &ClassicalGraphIndex) -> Vec<Recording> {
    if key.starts_with("work:") {
        return group_recordings(tracks, list, graph);
    }
    list.iter()
        .map(|&i| Recording {
            key: tracks[i].id.clone(),
            album: tracks[i].album.clone(),
            performer: tracks[i].artist.clone(),
            track_indices: vec![i],
            duration: tracks[i].duration,
            year: None,
        })
        .collect()
}

/// The recording to play for a work: the pinned reference when it still exists, else the first.
pub fn reference_recording<'a>(recordings: &'a [Recording], pinned: Option<&str>) -> Option<&'a Recording> {
    pinned.and_then(|k| recordings.iter().find(|r| r.key == k)).or_else(|| recordings.first())
}

pub type CompositionsViewState = ClassicalViewState;
