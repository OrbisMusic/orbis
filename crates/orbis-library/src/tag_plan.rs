use crate::dsf_tags::write_dsf_id3v2;
use crate::tag_editor::{file_stamp, write_tag_atomically};
use crate::tag_fields::{FileTagSnapshot, apply_generic_field, file_writable_reason, read_file_tag_snapshot};
use crate::tag_fields_id3::apply_id3_field;
use crate::tag_fields_vorbis_mp4::{apply_ilst_field, apply_vorbis_field};
use crate::{Error, Result};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::Mp4File;
use lofty::mpeg::MpegFile;
use lofty::ogg::{OpusFile, VorbisComments, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::{Tag, TagExt};
use orbis_types::{FieldEdit, TagDiff, TagFieldId, TagFormPatch, Track};
use std::fs::File;
use std::path::Path;
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct PrevFieldEdit {
    pub field: TagFieldId,
    pub before: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TrackWriteOutcome {
    pub track_id: String,
    pub diffs: Vec<TagDiff>,
    pub undo_fields: Vec<PrevFieldEdit>,
    pub post_stamp: Option<(u64, SystemTime)>,
}

pub fn compute_form_diffs(track_id: &str, snap: &FileTagSnapshot, form: &TagFormPatch) -> (Vec<TagDiff>, Vec<PrevFieldEdit>) {
    let mut diffs = Vec::new();
    let mut undo = Vec::new();
    for (&field, edit) in &form.fields {
        let before = snap.fields.get(&field).cloned();
        match edit {
            FieldEdit::Keep => {}
            FieldEdit::Set(next) if before.as_deref() != Some(next.as_str()) => {
                diffs.push(TagDiff {
                    track_id: track_id.to_string(),
                    field: field.key().to_string(),
                    before: before.clone().unwrap_or_default(),
                    after: next.clone(),
                });
                undo.push(PrevFieldEdit { field, before });
            }
            FieldEdit::Clear if before.is_some() => {
                diffs.push(TagDiff {
                    track_id: track_id.to_string(),
                    field: field.key().to_string(),
                    before: before.clone().unwrap_or_default(),
                    after: String::new(),
                });
                undo.push(PrevFieldEdit { field, before });
            }
            _ => {}
        }
    }
    (diffs, undo)
}

pub fn apply_tag_form_one(track: &Track, form: &TagFormPatch, dry_run: bool) -> Result<TrackWriteOutcome> {
    match file_writable_reason(&track.audio_path, &track.format) {
        Some("CUE") => return Err(Error::CueTrack),
        Some("DFF") => return Err(Error::UnsupportedFormat("DFF".into())),
        Some(_) => return Err(Error::NotRegularFile(track.audio_path.clone())),
        None => {}
    }
    validate_form_patch(form, &track.audio_path)?;
    let snap = read_file_tag_snapshot(&track.audio_path)?;
    let (diffs, undo_fields) = compute_form_diffs(&track.id, &snap, form);
    if dry_run || diffs.is_empty() {
        return Ok(TrackWriteOutcome { track_id: track.id.clone(), diffs, undo_fields, post_stamp: None });
    }
    let before = file_stamp(&track.audio_path)?;
    write_form_to_file(&track.audio_path, form, before)?;
    let post_stamp = file_stamp(&track.audio_path).ok();
    Ok(TrackWriteOutcome { track_id: track.id.clone(), diffs, undo_fields, post_stamp })
}

fn apply_all(form: &TagFormPatch, mut f: impl FnMut(TagFieldId, &FieldEdit<String>) -> bool) -> bool {
    let mut dirty = false;
    for (&field, edit) in &form.fields {
        dirty |= f(field, edit);
    }
    dirty
}

fn write_form_to_file(path: &Path, form: &TagFormPatch, before: (u64, SystemTime)) -> Result<()> {
    if path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dsf")) {
        return write_dsf_id3v2(path, before, |tag| apply_all(form, |f, e| apply_id3_field(tag, f, e)));
    }
    if write_native_form(path, form, before)? {
        return Ok(());
    }
    let mut tagged = Probe::open(path)?.read()?;
    let tag_type = tagged.primary_tag_type();
    if tagged.primary_tag().is_none() {
        let mut seed = tagged.first_tag().cloned().unwrap_or_else(|| Tag::new(tag_type));
        seed.re_map(tag_type);
        tagged.insert_tag(seed);
    }
    let Some(tag) = tagged.primary_tag_mut() else {
        return Err(Error::NoWritableTag(path.to_path_buf()));
    };
    let _ = apply_all(form, |f, e| apply_generic_field(tag, f, e));
    write_tag_atomically(path, before, |tmp| Ok(tag.save_to_path(tmp, WriteOptions::default())?))
}

fn write_native_form(path: &Path, form: &TagFormPatch, before: (u64, SystemTime)) -> Result<bool> {
    let Some(ft) = Probe::open(path)?.guess_file_type()?.file_type() else {
        return Ok(false);
    };
    let mut f = File::open(path)?;
    let opts = ParseOptions::new().read_properties(false);
    match ft {
        FileType::Mpeg => save_id3(MpegFile::read_from(&mut f, opts)?.id3v2_mut(), path, form, before),
        FileType::Wav => save_id3(WavFile::read_from(&mut f, opts)?.id3v2_mut(), path, form, before),
        FileType::Aiff => save_id3(AiffFile::read_from(&mut f, opts)?.id3v2_mut(), path, form, before),
        FileType::Mp4 => {
            let mut mp4 = Mp4File::read_from(&mut f, opts)?;
            let Some(ilst) = mp4.ilst_mut() else { return Ok(false) };
            if apply_all(form, |k, e| apply_ilst_field(ilst, k, e)) {
                write_tag_atomically(path, before, |tmp| Ok(ilst.save_to_path(tmp, WriteOptions::default())?))?;
            }
            Ok(true)
        }
        FileType::Flac => {
            let mut flac = FlacFile::read_from(&mut f, opts)?;
            if flac.vorbis_comments().is_none() {
                flac.set_vorbis_comments(VorbisComments::default());
            }
            let dirty = flac.vorbis_comments_mut().is_some_and(|vc| apply_all(form, |k, e| apply_vorbis_field(vc, k, e)));
            if dirty {
                write_tag_atomically(path, before, |tmp| Ok(flac.save_to_path(tmp, WriteOptions::default())?))?;
            }
            Ok(true)
        }
        FileType::Vorbis => save_vc(VorbisFile::read_from(&mut f, opts)?.vorbis_comments_mut(), path, form, before),
        FileType::Opus => save_vc(OpusFile::read_from(&mut f, opts)?.vorbis_comments_mut(), path, form, before),
        _ => Ok(false),
    }
}

fn validate_form_patch(form: &TagFormPatch, path: &Path) -> Result<()> {
    let is_mp4 = path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("m4a") || e.eq_ignore_ascii_case("mp4"));
    for (&field, edit) in &form.fields {
        let FieldEdit::Set(val) = edit else { continue };
        match field {
            TagFieldId::TrackNumber | TagFieldId::TrackTotal | TagFieldId::DiscNumber | TagFieldId::DiscTotal => {
                val.trim().parse::<u32>().map_err(|_| Error::InvalidFieldValue(field.key(), val.clone()))?;
            }
            TagFieldId::MovementNumber if is_mp4 => {
                val.trim().parse::<i32>().map_err(|_| Error::InvalidFieldValue(field.key(), val.clone()))?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn save_id3(tag: Option<&mut lofty::id3::v2::Id3v2Tag>, path: &Path, form: &TagFormPatch, before: (u64, SystemTime)) -> Result<bool> {
    let Some(t) = tag else { return Ok(false) };
    if apply_all(form, |k, e| apply_id3_field(t, k, e)) {
        write_tag_atomically(path, before, |tmp| Ok(t.save_to_path(tmp, WriteOptions::default())?))?;
    }
    Ok(true)
}

fn save_vc(vc: &mut VorbisComments, path: &Path, form: &TagFormPatch, before: (u64, SystemTime)) -> Result<bool> {
    if apply_all(form, |k, e| apply_vorbis_field(vc, k, e)) {
        write_tag_atomically(path, before, |tmp| Ok(vc.save_to_path(tmp, WriteOptions::default())?))?;
    }
    Ok(true)
}
