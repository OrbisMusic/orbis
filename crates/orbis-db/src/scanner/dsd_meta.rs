//! DSF / DFF header read for the scan: rate, channel count and the real length, without opening the decoder.

use super::metadata::{capitalize_words, join_genres};
use super::metadata::{find_folder_cover, pseudo_waveform_from_file};
use lofty::tag::Accessor;
use orbis_types::{Track, track_id_for_path};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

struct DsdHeader {
    dsd_rate: u32,
    /// 0 when the container does not say (DST-compressed DFF).
    secs: f64,
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn be64(b: &[u8]) -> u64 {
    u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn read_header(f: &mut File, ext: &str) -> Option<DsdHeader> {
    let file_len = f.metadata().ok()?.len();
    let mut hdr = [0_u8; 96];
    let n = f.read(&mut hdr).ok()?;
    if n < 60 {
        return None;
    }
    if ext == "dsf" && &hdr[0..4] == b"DSD " {
        let rate = u32::from_le_bytes([hdr[56], hdr[57], hdr[58], hdr[59]]);
        let samples = u64::from_le_bytes([hdr[64], hdr[65], hdr[66], hdr[67], hdr[68], hdr[69], hdr[70], hdr[71]]);
        return Some(DsdHeader { dsd_rate: rate, secs: samples as f64 / f64::from(rate.max(1)) });
    }
    if &hdr[0..4] != b"FRM8" {
        return None;
    }
    let (mut rate, mut channels, mut secs, mut pos) = (2_822_400_u32, 2_u32, 0.0, 16_u64);
    while pos + 12 <= file_len {
        let mut ch = [0_u8; 12];
        f.seek(SeekFrom::Start(pos)).ok()?;
        f.read_exact(&mut ch).ok()?;
        let size = be64(&ch[4..12]);
        let body = pos + 12;
        match &ch[0..4] {
            b"PROP" if size >= 4 => {
                let end = body.saturating_add(size).min(file_len);
                let mut sub_pos = body + 4;
                while sub_pos + 12 <= end {
                    let mut sub = [0_u8; 16];
                    f.seek(SeekFrom::Start(sub_pos)).ok()?;
                    let got = f.read(&mut sub).ok()?;
                    match &sub[0..4] {
                        b"FS  " if got >= 16 => rate = be32(&sub[12..16]),
                        b"CHNL" if got >= 14 => channels = u32::from(u16::from_be_bytes([sub[12], sub[13]])),
                        _ => {}
                    }
                    sub_pos = (sub_pos + 12).saturating_add(be64(&sub[4..12]) + (be64(&sub[4..12]) & 1));
                }
            }
            b"DSD " => {
                let bytes = size.min(file_len - body);
                secs = bytes as f64 * 8.0 / (f64::from(rate.max(1)) * f64::from(channels.max(1)));
                break;
            }
            // Compressed audio: the length is not in the byte count.
            b"DST " => break,
            _ => {}
        }
        pos = body.saturating_add(size).saturating_add(size & 1);
    }
    Some(DsdHeader { dsd_rate: rate, secs })
}

pub(super) fn read_dsd_metadata(path: &Path, ext: &str) -> Option<Track> {
    let mut f = File::open(path).ok()?;
    let DsdHeader { dsd_rate, secs } = read_header(&mut f, ext)?;
    let mult = (dsd_rate / 44_100).max(64);
    let dur = secs;
    let mut title = path.file_stem()?.to_string_lossy().to_string();
    let mut artist = String::from("Unknown Artist");
    let mut album = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "DSD Album".into());
    let mut genre = String::from("Audiophile");
    if ext == "dsf"
        && let Ok(Some(tag)) = crate::dsf_id3::read_dsf_id3v2_text(path)
    {
        if let Some(v) = tag.title().filter(|s| !s.trim().is_empty()) {
            title = v.into_owned();
        }
        if let Some(v) = tag.artist().filter(|s| !s.trim().is_empty()) {
            artist = v.into_owned();
        }
        if let Some(v) = tag.album().filter(|s| !s.trim().is_empty()) {
            album = v.into_owned();
        }
        if let Some(gs) = tag.genres() {
            let joined = join_genres(gs);
            if !joined.is_empty() {
                genre = joined;
            }
        }
    }
    capitalize_words(&mut title);
    Some(Track {
        id: track_id_for_path(path),
        title,
        album,
        artist,
        genre,
        duration: dur,
        sample_rate: dsd_rate,
        bit_depth: 1,
        format: format!("DSD{mult}"),
        is_lossy: false,
        is_dsd: true,
        wave: pseudo_waveform_from_file(path),
        cover_path: find_folder_cover(path.parent()),
        audio_path: path.to_path_buf(),
    })
}
