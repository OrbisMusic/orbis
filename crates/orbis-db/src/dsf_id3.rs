use crate::{Error, Result};
use lofty::config::ParseOptions;
use lofty::file::AudioFile;
use lofty::id3::v2::Id3v2Tag;
use lofty::iff::wav::WavFile;
use lofty::tag::Tag;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

const MAX_DSF_ID3V2_BYTES: usize = 32 * 1024 * 1024;

pub struct DsfLayout {
    pub audio_end: u64,
    pub metadata_offset: u64,
    pub file_len: u64,
}

pub fn inspect_dsf_layout(f: &mut File) -> Result<DsfLayout> {
    let file_len = f.metadata()?.len();
    if file_len < 92 {
        return Err(Error::InvalidDsf);
    }
    f.seek(SeekFrom::Start(0))?;
    let mut dsd = [0_u8; 28];
    f.read_exact(&mut dsd)?;
    if &dsd[0..4] != b"DSD " {
        return Err(Error::InvalidDsf);
    }
    let dsd_sz = u64::from_le_bytes(dsd[4..12].try_into().map_err(|_| Error::InvalidDsf)?);
    let metadata_offset = u64::from_le_bytes(dsd[20..28].try_into().map_err(|_| Error::InvalidDsf)?);
    if dsd_sz < 28 || dsd_sz > file_len {
        return Err(Error::InvalidDsf);
    }
    f.seek(SeekFrom::Start(dsd_sz))?;
    let mut fmt_hdr = [0_u8; 12];
    f.read_exact(&mut fmt_hdr)?;
    if &fmt_hdr[0..4] != b"fmt " {
        return Err(Error::InvalidDsf);
    }
    let fmt_sz = u64::from_le_bytes(fmt_hdr[4..12].try_into().map_err(|_| Error::InvalidDsf)?);
    let data_pos = dsd_sz.checked_add(fmt_sz).ok_or(Error::InvalidDsf)?;
    if fmt_sz < 52 || data_pos.saturating_add(12) > file_len {
        return Err(Error::InvalidDsf);
    }
    f.seek(SeekFrom::Start(data_pos))?;
    let mut data_hdr = [0_u8; 12];
    f.read_exact(&mut data_hdr)?;
    if &data_hdr[0..4] != b"data" {
        return Err(Error::InvalidDsf);
    }
    let data_sz = u64::from_le_bytes(data_hdr[4..12].try_into().map_err(|_| Error::InvalidDsf)?);
    let audio_end = data_pos.checked_add(data_sz).ok_or(Error::InvalidDsf)?;
    if data_sz < 12 || audio_end > file_len {
        return Err(Error::InvalidDsf);
    }
    Ok(DsfLayout { audio_end, metadata_offset, file_len })
}

/// Reads the trailing ID3v2 tag of a `.dsf` file, if present, with its pictures.
pub fn read_dsf_id3v2(path: &Path) -> Result<Option<Id3v2Tag>> {
    read_id3v2(path, true)
}

/// Like [`read_dsf_id3v2`] for the scan: embedded pictures are skipped (the cover is the folder file), so a tag with an
/// image of several MB parses without keeping it.
pub fn read_dsf_id3v2_text(path: &Path) -> Result<Option<Id3v2Tag>> {
    read_id3v2(path, false)
}

fn read_id3v2(path: &Path, cover_art: bool) -> Result<Option<Id3v2Tag>> {
    let mut f = File::open(path)?;
    let layout = inspect_dsf_layout(&mut f)?;
    if layout.metadata_offset < layout.audio_end || layout.metadata_offset >= layout.file_len {
        return Ok(None);
    }
    let avail = (layout.file_len - layout.metadata_offset) as usize;
    if avail > MAX_DSF_ID3V2_BYTES {
        return Err(Error::InvalidDsf);
    }
    f.seek(SeekFrom::Start(layout.metadata_offset))?;
    // The tag is read straight into the RIFF/WAVE wrapper lofty parses (an ID3 chunk), so it is held once.
    let pad = avail % 2;
    let id3_len = u32::try_from(avail).map_err(|_| Error::InvalidDsf)?;
    let riff_size = 12_u32.checked_add(id3_len).and_then(|n| n.checked_add(pad as u32)).ok_or(Error::InvalidDsf)?;
    let mut wav = vec![0_u8; 20 + avail + pad];
    wav[0..4].copy_from_slice(b"RIFF");
    wav[4..8].copy_from_slice(&riff_size.to_le_bytes());
    wav[8..16].copy_from_slice(b"WAVEID3 ");
    wav[16..20].copy_from_slice(&id3_len.to_le_bytes());
    f.read_exact(&mut wav[20..20 + avail])?;
    if avail < 10 || &wav[20..23] != b"ID3" {
        return Ok(None);
    }
    let parsed = WavFile::read_from(&mut Cursor::new(wav), ParseOptions::new().read_properties(false).read_cover_art(cover_art))?;
    Ok(parsed.id3v2().cloned())
}

pub fn read_dsf_as_generic_tag(path: &Path) -> Option<Tag> {
    read_dsf_id3v2(path).ok().flatten().map(Into::into)
}
