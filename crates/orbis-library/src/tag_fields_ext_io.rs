use crate::dsf_tags::write_dsf_id3v2;
use crate::tag_editor::write_tag_atomically;
use crate::tag_fields_id3::set_user_text_ci;
use crate::{Error, Result};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::id3::v2::Id3v2Tag;
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::{OpusFile, VorbisComments, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::TagExt;
use orbis_types::FieldEdit;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;
use std::time::SystemTime;

pub(crate) fn write_extended_to_file(path: &Path, edits: &BTreeMap<String, FieldEdit<String>>, before: (u64, SystemTime)) -> Result<()> {
    if path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dsf")) {
        return write_dsf_id3v2(path, before, |tag| apply_id3_ext(tag, edits));
    }
    let Some(ft) = Probe::open(path)?.guess_file_type()?.file_type() else {
        return Err(Error::NoWritableTag(path.to_path_buf()));
    };
    let mut f = File::open(path)?;
    let opts = ParseOptions::new().read_properties(false);
    match ft {
        FileType::Mpeg => save_id3_ext(MpegFile::read_from(&mut f, opts)?.id3v2_mut(), path, edits, before),
        FileType::Wav => save_id3_ext(WavFile::read_from(&mut f, opts)?.id3v2_mut(), path, edits, before),
        FileType::Aiff => save_id3_ext(AiffFile::read_from(&mut f, opts)?.id3v2_mut(), path, edits, before),
        FileType::Mp4 => {
            let mut mp4 = Mp4File::read_from(&mut f, opts)?;
            let Some(ilst) = mp4.ilst_mut() else { return Err(Error::NoWritableTag(path.to_path_buf())) };
            if apply_ilst_ext(ilst, edits) {
                write_tag_atomically(path, before, |tmp| Ok(ilst.save_to_path(tmp, WriteOptions::default())?))?;
            }
            Ok(())
        }
        FileType::Flac => {
            let mut flac = FlacFile::read_from(&mut f, opts)?;
            if flac.vorbis_comments().is_none() {
                flac.set_vorbis_comments(VorbisComments::default());
            }
            if flac.vorbis_comments_mut().is_some_and(|vc| apply_vc_ext(vc, edits)) {
                write_tag_atomically(path, before, |tmp| Ok(flac.save_to_path(tmp, WriteOptions::default())?))?;
            }
            Ok(())
        }
        FileType::Vorbis => save_vc_ext(VorbisFile::read_from(&mut f, opts)?.vorbis_comments_mut(), path, edits, before),
        FileType::Opus => save_vc_ext(OpusFile::read_from(&mut f, opts)?.vorbis_comments_mut(), path, edits, before),
        _ => Err(Error::NoWritableTag(path.to_path_buf())),
    }
}

fn save_id3_ext(tag: Option<&mut Id3v2Tag>, path: &Path, edits: &BTreeMap<String, FieldEdit<String>>, before: (u64, SystemTime)) -> Result<()> {
    let Some(t) = tag else { return Err(Error::NoWritableTag(path.to_path_buf())) };
    if apply_id3_ext(t, edits) {
        write_tag_atomically(path, before, |tmp| Ok(t.save_to_path(tmp, WriteOptions::default())?))?;
    }
    Ok(())
}

fn save_vc_ext(vc: &mut VorbisComments, path: &Path, edits: &BTreeMap<String, FieldEdit<String>>, before: (u64, SystemTime)) -> Result<()> {
    if apply_vc_ext(vc, edits) {
        write_tag_atomically(path, before, |tmp| Ok(vc.save_to_path(tmp, WriteOptions::default())?))?;
    }
    Ok(())
}

fn apply_id3_ext(tag: &mut Id3v2Tag, edits: &BTreeMap<String, FieldEdit<String>>) -> bool {
    let mut dirty = false;
    for (k, edit) in edits {
        match edit {
            FieldEdit::Keep => {}
            FieldEdit::Clear => {
                set_user_text_ci(tag, k.trim(), None);
                dirty = true;
            }
            FieldEdit::Set(v) => {
                set_user_text_ci(tag, &k.trim().to_uppercase(), Some(v.clone()));
                dirty = true;
            }
        }
    }
    dirty
}

fn apply_vc_ext(vc: &mut VorbisComments, edits: &BTreeMap<String, FieldEdit<String>>) -> bool {
    let mut dirty = false;
    for (k, edit) in edits {
        let up = k.trim().to_uppercase();
        match edit {
            FieldEdit::Keep => {}
            FieldEdit::Clear => {
                let _ = vc.remove(&up).count();
                dirty = true;
            }
            FieldEdit::Set(v) => {
                let _ = vc.remove(&up).count();
                vc.insert(up, v.clone());
                dirty = true;
            }
        }
    }
    dirty
}

fn apply_ilst_ext(ilst: &mut Ilst, edits: &BTreeMap<String, FieldEdit<String>>) -> bool {
    let mut dirty = false;
    for (k, edit) in edits {
        let up = k.trim().to_uppercase();
        let ident = AtomIdent::Freeform { mean: Cow::Borrowed("com.apple.iTunes"), name: Cow::Owned(up) };
        match edit {
            FieldEdit::Keep => {}
            FieldEdit::Clear => {
                let _ = ilst.remove(&ident).count();
                dirty = true;
            }
            FieldEdit::Set(v) => {
                ilst.replace_atom(Atom::new(ident, AtomData::UTF8(v.clone())));
                dirty = true;
            }
        }
    }
    dirty
}
