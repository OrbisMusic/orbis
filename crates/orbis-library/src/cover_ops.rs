use crate::dsf_tags::{read_dsf_id3v2, write_dsf_id3v2};
use crate::tag_editor::{file_stamp, write_tag_atomically};
use crate::tag_fields::file_writable_reason;
use crate::tag_plan::TrackWriteOutcome;
use crate::{Error, Result};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::id3::v2::Id3v2Tag;
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::Mp4File;
use lofty::mpeg::MpegFile;
use lofty::ogg::{OggPictureStorage, OpusFile, VorbisFile};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Tag, TagExt};
use orbis_types::{CoverEdit, TagDiff, Track};
use std::fs::File;
use std::path::Path;
use std::time::SystemTime;

pub fn probe_image_dimensions(bytes: &[u8]) -> (u32, u32) {
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return (w, h);
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2_usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if matches!(marker, 0xC0 | 0xC1 | 0xC2 | 0xC3) {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]);
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]);
                return (u32::from(w), u32::from(h));
            }
            let seg = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
            if seg < 2 {
                break;
            }
            i = i.saturating_add(2 + seg);
        }
    }
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        if &bytes[12..16] == b"VP8X" {
            let w = 1 + (u32::from(bytes[24]) | (u32::from(bytes[25]) << 8) | (u32::from(bytes[26]) << 16));
            let h = 1 + (u32::from(bytes[27]) | (u32::from(bytes[28]) << 8) | (u32::from(bytes[29]) << 16));
            return (w, h);
        }
        if &bytes[12..16] == b"VP8 " && bytes[23..26] == [0x9D, 0x01, 0x2A] {
            let w = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF);
            let h = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF);
            return (w, h);
        }
    }
    (0, 0)
}

fn pick_id3_pic(tag: &Id3v2Tag) -> Option<&Picture> {
    let mut first = None;
    for fr in tag {
        if let lofty::id3::v2::Frame::Picture(p) = fr {
            if p.picture.pic_type() == PictureType::CoverFront {
                return Some(&p.picture);
            }
            first = first.or(Some(&p.picture));
        }
    }
    first
}

fn pic_tuple(p: Option<&Picture>) -> Option<(Vec<u8>, String)> {
    let p = p?;
    let mime = p.mime_type().map(|m| m.as_str().to_string()).unwrap_or_else(|| "image/jpeg".into());
    Some((p.data().to_vec(), mime))
}

pub fn read_embedded_cover(path: &Path) -> Result<Option<(Vec<u8>, String)>> {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("dsf") {
        let Some(tag) = read_dsf_id3v2(path)? else { return Ok(None) };
        return Ok(pic_tuple(pick_id3_pic(&tag)));
    }
    let opts = ParseOptions::new().read_properties(false);
    let ft = Probe::open(path)?.guess_file_type()?.file_type();
    let mut f = File::open(path)?;
    match ft {
        Some(FileType::Mpeg) => Ok(pic_tuple(MpegFile::read_from(&mut f, opts)?.id3v2().and_then(pick_id3_pic))),
        Some(FileType::Wav) => Ok(pic_tuple(WavFile::read_from(&mut f, opts)?.id3v2().and_then(pick_id3_pic))),
        Some(FileType::Aiff) => Ok(pic_tuple(AiffFile::read_from(&mut f, opts)?.id3v2().and_then(pick_id3_pic))),
        Some(FileType::Mp4) => Ok(pic_tuple(Mp4File::read_from(&mut f, opts)?.ilst().and_then(|i| i.pictures().and_then(|mut it| it.next())))),
        Some(FileType::Flac) => {
            let fl = FlacFile::read_from(&mut f, opts)?;
            let p = fl.pictures().iter().find(|(p, _)| p.pic_type() == PictureType::CoverFront).or_else(|| fl.pictures().first()).map(|(p, _)| p);
            Ok(pic_tuple(p))
        }
        Some(FileType::Vorbis) => {
            let v = VorbisFile::read_from(&mut f, opts)?;
            let vc = v.vorbis_comments();
            Ok(pic_tuple(vc.pictures().iter().find(|(p, _)| p.pic_type() == PictureType::CoverFront).or_else(|| vc.pictures().first()).map(|(p, _)| p)))
        }
        Some(FileType::Opus) => {
            let o = OpusFile::read_from(&mut f, opts)?;
            let vc = o.vorbis_comments();
            Ok(pic_tuple(vc.pictures().iter().find(|(p, _)| p.pic_type() == PictureType::CoverFront).or_else(|| vc.pictures().first()).map(|(p, _)| p)))
        }
        _ => {
            let tagged = Probe::open(path)?.read()?;
            let pic = tagged.primary_tag().and_then(|t| t.pictures().iter().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| t.pictures().first()));
            Ok(pic_tuple(pic))
        }
    }
}

fn cover_summary_str(bytes: &[u8], mime: &str) -> String {
    let (w, h) = probe_image_dimensions(bytes);
    let kb = (bytes.len() / 1024).max(1);
    if w > 0 && h > 0 { format!("{w}x{h} {mime} ({kb} KB)") } else { format!("{mime} ({kb} KB)") }
}

pub fn apply_cover_edit_one(track: &Track, edit: &CoverEdit, dry_run: bool) -> Result<TrackWriteOutcome> {
    match file_writable_reason(&track.audio_path, &track.format) {
        Some("CUE") => return Err(Error::CueTrack),
        Some("DFF") => return Err(Error::UnsupportedFormat("DFF".into())),
        Some(_) => return Err(Error::NotRegularFile(track.audio_path.clone())),
        None => {}
    }
    let existing = read_embedded_cover(&track.audio_path).ok().flatten();
    let before = existing.as_ref().map(|(b, m)| cover_summary_str(b, m)).unwrap_or_default();
    let after = match edit {
        CoverEdit::Remove if existing.is_none() => return Ok(TrackWriteOutcome { track_id: track.id.clone(), ..Default::default() }),
        CoverEdit::Remove => "Removed".into(),
        CoverEdit::Replace { bytes, mime } => cover_summary_str(bytes, mime),
    };
    let diffs = vec![TagDiff { track_id: track.id.clone(), field: "cover".into(), before, after }];
    if dry_run {
        return Ok(TrackWriteOutcome { track_id: track.id.clone(), diffs, ..Default::default() });
    }
    let stamp_before = file_stamp(&track.audio_path)?;
    let pic = match edit {
        CoverEdit::Remove => None,
        CoverEdit::Replace { bytes, mime } => Some(Picture::new_unchecked(PictureType::CoverFront, Some(MimeType::from_str(mime)), None, bytes.clone())),
    };
    write_cover_to_file(&track.audio_path, pic, stamp_before)?;
    let post_stamp = file_stamp(&track.audio_path).ok();
    Ok(TrackWriteOutcome { track_id: track.id.clone(), diffs, undo_fields: Vec::new(), post_stamp })
}

fn apply_cover_id3(tag: &mut Id3v2Tag, pic: Option<Picture>) {
    let pts: Vec<PictureType> = (&*tag)
        .into_iter()
        .filter_map(|fr| match fr {
            lofty::id3::v2::Frame::Picture(p) => Some(p.picture.pic_type()),
            _ => None,
        })
        .collect();
    for pt in pts {
        tag.remove_picture_type(pt);
    }
    if let Some(p) = pic {
        let _ = tag.insert_picture(p);
    }
}

fn write_cover_to_file(path: &Path, pic: Option<Picture>, before: (u64, SystemTime)) -> Result<()> {
    if path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dsf")) {
        return write_dsf_id3v2(path, before, |tag| {
            apply_cover_id3(tag, pic);
            true
        });
    }
    let ft = Probe::open(path)?.guess_file_type()?.file_type();
    let mut f = File::open(path)?;
    let opts = ParseOptions::new().read_properties(false);
    match ft {
        Some(FileType::Mpeg) if save_id3_pic(MpegFile::read_from(&mut f, opts)?.id3v2_mut(), path, pic.clone(), before)? => Ok(()),
        Some(FileType::Wav) if save_id3_pic(WavFile::read_from(&mut f, opts)?.id3v2_mut(), path, pic.clone(), before)? => Ok(()),
        Some(FileType::Aiff) if save_id3_pic(AiffFile::read_from(&mut f, opts)?.id3v2_mut(), path, pic.clone(), before)? => Ok(()),
        Some(FileType::Mp4) => {
            let mut mp4 = Mp4File::read_from(&mut f, opts)?;
            let Some(ilst) = mp4.ilst_mut() else { return Err(Error::NoWritableTag(path.to_path_buf())) };
            ilst.remove_pictures();
            if let Some(p) = pic {
                ilst.insert_picture(p);
            }
            write_tag_atomically(path, before, |tmp| Ok(ilst.save_to_path(tmp, WriteOptions::default())?))
        }
        Some(FileType::Flac) => {
            let mut flac = FlacFile::read_from(&mut f, opts)?;
            flac.remove_pictures();
            if let Some(p) = pic {
                let _ = flac.insert_picture(p, None);
            }
            write_tag_atomically(path, before, |tmp| Ok(flac.save_to_path(tmp, WriteOptions::default())?))
        }
        Some(FileType::Vorbis) => {
            let mut v = VorbisFile::read_from(&mut f, opts)?;
            v.vorbis_comments_mut().remove_pictures();
            if let Some(p) = pic {
                let _ = v.vorbis_comments_mut().insert_picture(p, None);
            }
            write_tag_atomically(path, before, |tmp| Ok(v.vorbis_comments().save_to_path(tmp, WriteOptions::default())?))
        }
        Some(FileType::Opus) => {
            let mut o = OpusFile::read_from(&mut f, opts)?;
            o.vorbis_comments_mut().remove_pictures();
            if let Some(p) = pic {
                let _ = o.vorbis_comments_mut().insert_picture(p, None);
            }
            write_tag_atomically(path, before, |tmp| Ok(o.vorbis_comments().save_to_path(tmp, WriteOptions::default())?))
        }
        _ => save_generic_pic(path, pic, before),
    }
}

fn save_id3_pic(tag: Option<&mut Id3v2Tag>, path: &Path, pic: Option<Picture>, before: (u64, SystemTime)) -> Result<bool> {
    let Some(t) = tag else { return Ok(false) };
    apply_cover_id3(t, pic);
    write_tag_atomically(path, before, |tmp| Ok(t.save_to_path(tmp, WriteOptions::default())?))?;
    Ok(true)
}

fn save_generic_pic(path: &Path, pic: Option<Picture>, before: (u64, SystemTime)) -> Result<()> {
    let mut tagged = Probe::open(path)?.read()?;
    let tag_type = tagged.primary_tag_type();
    if tagged.primary_tag().is_none() {
        tagged.insert_tag(Tag::new(tag_type));
    }
    let Some(t) = tagged.primary_tag_mut() else { return Err(Error::NoWritableTag(path.to_path_buf())) };
    let pts: Vec<PictureType> = t.pictures().iter().map(Picture::pic_type).collect();
    for pt in pts {
        t.remove_picture_type(pt);
    }
    if let Some(p) = pic {
        t.push_picture(p);
    }
    write_tag_atomically(path, before, |tmp| Ok(t.save_to_path(tmp, WriteOptions::default())?))
}
