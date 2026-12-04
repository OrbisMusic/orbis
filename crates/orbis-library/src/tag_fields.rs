use crate::cover_ops::probe_image_dimensions;
use crate::dsf_tags::read_dsf_id3v2;
use crate::tag_fields_ext::{extract_id3_extended, extract_ilst_extended, extract_vorbis_extended};
use crate::tag_fields_id3::read_id3_field;
use crate::tag_fields_vorbis_mp4::{read_ilst_field, read_vorbis_field};
use crate::{Error, Result};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::Mp4File;
use lofty::mpeg::MpegFile;
use lofty::ogg::{OggPictureStorage, OpusFile, VorbisComments, VorbisFile};
use lofty::picture::{Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag, TagItem, TagType};
use orbis_types::{FieldEdit, TagFieldId};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverMeta {
    pub width: u32,
    pub height: u32,
    pub byte_len: usize,
    pub mime: String,
}

#[derive(Debug, Clone, Default)]
pub struct FileTagSnapshot {
    pub fields: BTreeMap<TagFieldId, String>,
    pub extended: BTreeMap<String, String>,
    pub cover: Option<CoverMeta>,
}

pub fn file_writable_reason(path: &Path, format: &str) -> Option<&'static str> {
    if format.eq_ignore_ascii_case("CUE") {
        return Some("CUE");
    }
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("dff") {
        return Some("DFF");
    }
    if !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return Some("Missing");
    }
    None
}

pub fn read_file_tag_snapshot(path: &Path) -> Result<FileTagSnapshot> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return Err(Error::NotRegularFile(path.to_path_buf()));
    }
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("dff") {
        return Err(Error::UnsupportedFormat("DFF".into()));
    }
    if ext.eq_ignore_ascii_case("dsf") {
        let Some(tag) = read_dsf_id3v2(path)? else { return Ok(FileTagSnapshot::default()) };
        let mut fields = BTreeMap::new();
        for f in TagFieldId::ALL {
            if let Some(v) = read_id3_field(&tag, f) {
                fields.insert(f, v);
            }
        }
        let pic = id3_front_picture(&tag);
        let extended = extract_id3_extended(&tag);
        return Ok(FileTagSnapshot { fields, extended, cover: pic.map(cover_meta_from_picture) });
    }
    let probe = Probe::open(path)?.guess_file_type()?;
    let ft = probe.file_type();
    let opts = ParseOptions::new().read_properties(false);
    let mut f = File::open(path)?;
    match ft {
        Some(FileType::Mpeg) => {
            let file = MpegFile::read_from(&mut f, opts)?;
            if let Some(id3) = file.id3v2() {
                let fields = collect_map(|fid| read_id3_field(id3, fid));
                return Ok(FileTagSnapshot { fields, extended: extract_id3_extended(id3), cover: id3_front_picture(id3).map(cover_meta_from_picture) });
            }
        }
        Some(FileType::Wav) => {
            if let Some(id3) = WavFile::read_from(&mut f, opts)?.id3v2() {
                let fields = collect_map(|fid| read_id3_field(id3, fid));
                return Ok(FileTagSnapshot { fields, extended: extract_id3_extended(id3), cover: id3_front_picture(id3).map(cover_meta_from_picture) });
            }
        }
        Some(FileType::Aiff) => {
            if let Some(id3) = AiffFile::read_from(&mut f, opts)?.id3v2() {
                let fields = collect_map(|fid| read_id3_field(id3, fid));
                return Ok(FileTagSnapshot { fields, extended: extract_id3_extended(id3), cover: id3_front_picture(id3).map(cover_meta_from_picture) });
            }
        }
        Some(FileType::Mp4) => {
            if let Some(ilst) = Mp4File::read_from(&mut f, opts)?.ilst() {
                let fields = collect_map(|fid| read_ilst_field(ilst, fid));
                let pic = ilst.pictures().and_then(|mut it| it.next());
                return Ok(FileTagSnapshot { fields, extended: extract_ilst_extended(ilst), cover: pic.map(cover_meta_from_picture) });
            }
        }
        Some(FileType::Flac) => {
            let flac = FlacFile::read_from(&mut f, opts)?;
            let mut snap = flac.vorbis_comments().map(vorbis_snapshot).unwrap_or_default();
            let pic = flac.pictures().iter().find(|(p, _)| p.pic_type() == PictureType::CoverFront).or_else(|| flac.pictures().first()).map(|(p, _)| p);
            snap.cover = snap.cover.or_else(|| pic.map(cover_meta_from_picture));
            return Ok(snap);
        }
        Some(FileType::Vorbis) => {
            let v = VorbisFile::read_from(&mut f, opts)?;
            return Ok(vorbis_snapshot(v.vorbis_comments()));
        }
        Some(FileType::Opus) => {
            let o = OpusFile::read_from(&mut f, opts)?;
            return Ok(vorbis_snapshot(o.vorbis_comments()));
        }
        _ => {}
    }
    let tagged = Probe::open(path)?.read()?;
    let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) else {
        return Ok(FileTagSnapshot::default());
    };
    let fields = collect_map(|fid| read_generic_field(tag, fid));
    let pic = tag.pictures().iter().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| tag.pictures().first());
    Ok(FileTagSnapshot { fields, extended: BTreeMap::new(), cover: pic.map(cover_meta_from_picture) })
}

fn id3_front_picture(tag: &Id3v2Tag) -> Option<&Picture> {
    let mut first = None;
    for fr in tag {
        if let Frame::Picture(p) = fr {
            if p.picture.pic_type() == PictureType::CoverFront {
                return Some(&p.picture);
            }
            if first.is_none() {
                first = Some(&p.picture);
            }
        }
    }
    first
}

fn vorbis_snapshot(vc: &VorbisComments) -> FileTagSnapshot {
    let fields = collect_map(|fid| read_vorbis_field(vc, fid));
    let extended = extract_vorbis_extended(vc);
    let pic = vc.pictures().iter().find(|(p, _)| p.pic_type() == PictureType::CoverFront).or_else(|| vc.pictures().first()).map(|(p, _)| p);
    FileTagSnapshot { fields, extended, cover: pic.map(cover_meta_from_picture) }
}

fn collect_map(read: impl Fn(TagFieldId) -> Option<String>) -> BTreeMap<TagFieldId, String> {
    let mut fields = BTreeMap::new();
    for f in TagFieldId::ALL {
        if let Some(v) = read(f) {
            fields.insert(f, v);
        }
    }
    fields
}

fn cover_meta_from_picture(p: &Picture) -> CoverMeta {
    let mime = p.mime_type().map(|m| m.as_str().to_string()).unwrap_or_else(|| "image/*".into());
    let (width, height) = probe_image_dimensions(p.data());
    CoverMeta { width, height, byte_len: p.data().len(), mime }
}

pub(crate) fn item_key_of(f: TagFieldId) -> ItemKey {
    match f {
        TagFieldId::Title => ItemKey::TrackTitle,
        TagFieldId::Artist => ItemKey::TrackArtist,
        TagFieldId::AlbumArtist => ItemKey::AlbumArtist,
        TagFieldId::Album => ItemKey::AlbumTitle,
        TagFieldId::Genre => ItemKey::Genre,
        TagFieldId::Year => ItemKey::Year,
        TagFieldId::TrackNumber => ItemKey::TrackNumber,
        TagFieldId::TrackTotal => ItemKey::TrackTotal,
        TagFieldId::DiscNumber => ItemKey::DiscNumber,
        TagFieldId::DiscTotal => ItemKey::DiscTotal,
        TagFieldId::Comment => ItemKey::Comment,
        TagFieldId::Lyrics => ItemKey::Lyrics,
        TagFieldId::Composer => ItemKey::Composer,
        TagFieldId::Conductor => ItemKey::Conductor,
        TagFieldId::Work => ItemKey::Work,
        TagFieldId::Movement => ItemKey::Movement,
        TagFieldId::MovementNumber => ItemKey::MovementNumber,
        TagFieldId::Label => ItemKey::Label,
        TagFieldId::CatalogNumber => ItemKey::CatalogNumber,
        TagFieldId::Producer => ItemKey::Producer,
        TagFieldId::Engineer => ItemKey::Engineer,
        TagFieldId::Mastering => ItemKey::Unknown("MASTERING".into()),
        TagFieldId::Soloist => ItemKey::Unknown("SOLOIST".into()),
        TagFieldId::Orchestra => ItemKey::Unknown("ORCHESTRA".into()),
        TagFieldId::Isrc => ItemKey::Isrc,
        TagFieldId::Barcode => ItemKey::Barcode,
    }
}

pub(crate) fn read_generic_field(tag: &Tag, f: TagFieldId) -> Option<String> {
    let k = item_key_of(f);
    tag.get_string(&k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) fn apply_generic_field(tag: &mut Tag, f: TagFieldId, edit: &FieldEdit<String>) -> bool {
    let k = item_key_of(f);
    match edit {
        FieldEdit::Keep => false,
        FieldEdit::Clear => {
            tag.remove_key(&k);
            true
        }
        FieldEdit::Set(v) => {
            if tag.tag_type() != TagType::Id3v1 {
                tag.insert(TagItem::new(k, lofty::tag::ItemValue::Text(v.clone())));
            } else {
                tag.insert_text(k, v.clone());
            }
            true
        }
    }
}
