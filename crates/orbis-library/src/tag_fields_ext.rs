use crate::tag_editor::file_stamp;
use crate::tag_fields::{file_writable_reason, read_file_tag_snapshot};
use crate::tag_fields_ext_io::write_extended_to_file;
use crate::{Error, Result};
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::mp4::{AtomData, AtomIdent, Ilst};
use lofty::ogg::VorbisComments;
use orbis_types::{FieldEdit, TagDiff, Track};
use std::collections::BTreeMap;
use std::time::SystemTime;

const CORE_VORBIS_KEYS: &[&str] = &[
    "TITLE",
    "ARTIST",
    "ALBUMARTIST",
    "ALBUM ARTIST",
    "ALBUM",
    "GENRE",
    "DATE",
    "YEAR",
    "TRACKNUMBER",
    "TRACKTOTAL",
    "TOTALTRACKS",
    "DISCNUMBER",
    "DISCTOTAL",
    "TOTALDISCS",
    "COMMENT",
    "DESCRIPTION",
    "LYRICS",
    "UNSYNCEDLYRICS",
    "COMPOSER",
    "CONDUCTOR",
    "WORK",
    "MOVEMENTNAME",
    "MOVEMENT",
    "LABEL",
    "ORGANIZATION",
    "PUBLISHER",
    "CATALOGNUMBER",
    "PRODUCER",
    "ENGINEER",
    "MIXER",
    "MASTERING",
    "MASTERING ENGINEER",
    "MASTEREDBY",
    "SOLOIST",
    "ORCHESTRA",
    "ENSEMBLE",
    "ISRC",
    "BARCODE",
];

const CORE_USER_KEYS: &[&str] = &[
    "CATALOGNUMBER",
    "PRODUCER",
    "ENGINEER",
    "MASTERING",
    "MASTERING ENGINEER",
    "SOLOIST",
    "ORCHESTRA",
    "ENSEMBLE",
    "WORK",
    "BARCODE",
];

#[derive(Debug, Clone, Default)]
pub struct ExtendedWriteOutcome {
    pub track_id: String,
    pub diffs: Vec<TagDiff>,
    pub undo_extended: Vec<(String, Option<String>)>,
    pub post_stamp: Option<(u64, SystemTime)>,
}

pub(crate) fn extract_id3_extended(tag: &Id3v2Tag) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for fr in tag {
        if let Frame::UserText(u) = fr
            && !u.description.trim().is_empty()
            && !CORE_USER_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&u.description))
        {
            out.insert(u.description.to_uppercase(), u.content.clone());
        }
    }
    out
}

pub(crate) fn extract_vorbis_extended(vc: &VorbisComments) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, v) in vc.items() {
        let up = k.to_uppercase();
        if !CORE_VORBIS_KEYS.contains(&up.as_str()) {
            out.entry(up).and_modify(|s: &mut String| s.push_str(&format!("; {v}"))).or_insert_with(|| v.to_string());
        }
    }
    out
}

pub(crate) fn extract_ilst_extended(ilst: &Ilst) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for atom in ilst {
        if let AtomIdent::Freeform { name, .. } = atom.ident()
            && !CORE_USER_KEYS.iter().any(|k| k.eq_ignore_ascii_case(name))
            && let Some(val) = atom.data().find_map(|d| match d {
                AtomData::UTF8(s) | AtomData::UTF16(s) => Some(s.clone()),
                _ => None,
            })
        {
            out.insert(name.to_uppercase(), val);
        }
    }
    out
}

pub fn apply_extended_plan_one(track: &Track, edits: &BTreeMap<String, FieldEdit<String>>, dry_run: bool) -> Result<ExtendedWriteOutcome> {
    match file_writable_reason(&track.audio_path, &track.format) {
        Some("CUE") => return Err(Error::CueTrack),
        Some("DFF") => return Err(Error::UnsupportedFormat("DFF".into())),
        Some(_) => return Err(Error::NotRegularFile(track.audio_path.clone())),
        None => {}
    }
    for key in edits.keys() {
        let trimmed = key.trim();
        if trimmed.is_empty() || trimmed.contains('=') || !trimmed.is_ascii() {
            return Err(Error::InvalidFieldValue("extended_key", key.clone()));
        }
    }
    let snap = read_file_tag_snapshot(&track.audio_path)?;
    let (mut diffs, mut undo_extended) = (Vec::new(), Vec::new());
    for (k, edit) in edits {
        let up = k.trim().to_uppercase();
        let before = snap.extended.get(&up).cloned();
        match edit {
            FieldEdit::Keep => {}
            FieldEdit::Set(next) if before.as_deref() != Some(next.as_str()) => {
                diffs.push(TagDiff { track_id: track.id.clone(), field: up.clone(), before: before.clone().unwrap_or_default(), after: next.clone() });
                undo_extended.push((up, before));
            }
            FieldEdit::Clear if before.is_some() => {
                diffs.push(TagDiff { track_id: track.id.clone(), field: up.clone(), before: before.clone().unwrap_or_default(), after: String::new() });
                undo_extended.push((up, before));
            }
            _ => {}
        }
    }
    if dry_run || diffs.is_empty() {
        return Ok(ExtendedWriteOutcome { track_id: track.id.clone(), diffs, undo_extended, post_stamp: None });
    }
    let before = file_stamp(&track.audio_path)?;
    write_extended_to_file(&track.audio_path, edits, before)?;
    let post_stamp = file_stamp(&track.audio_path).ok();
    Ok(ExtendedWriteOutcome { track_id: track.id.clone(), diffs, undo_extended, post_stamp })
}
