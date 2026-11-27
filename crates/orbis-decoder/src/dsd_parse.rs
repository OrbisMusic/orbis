use crate::dsf_dff::{DsdContainer, DsdMeta};
use anyhow::{Result, bail};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

pub(crate) fn parse_dsf(f: &mut File) -> Result<DsdMeta> {
    let mut hdr = [0_u8; 28];
    f.read_exact(&mut hdr)?;
    if &hdr[0..4] != b"DSD " { bail!("invalid DSF magic"); }
    let mut fmt = [0_u8; 52];
    f.read_exact(&mut fmt)?;
    if &fmt[0..4] != b"fmt " { bail!("missing DSF fmt chunk"); }
    let channels = u32::from_le_bytes(fmt[24..28].try_into()?);
    let dsd_rate = u32::from_le_bytes(fmt[28..32].try_into()?);
    let bits_per_sample = u32::from_le_bytes(fmt[32..36].try_into()?);
    let block_per_ch = u32::from_le_bytes(fmt[44..48].try_into()?) as usize;
    let mut data_hdr = [0_u8; 12];
    f.read_exact(&mut data_hdr)?;
    if &data_hdr[0..4] != b"data" { bail!("missing DSF data chunk"); }
    let chunk_size = u64::from_le_bytes(data_hdr[4..12].try_into()?);
    let data_offset = f.stream_position()?;
    Ok(DsdMeta {
        container: DsdContainer::Dsf,
        dsd_rate: dsd_rate.max(2_822_400),
        channels: channels.max(1),
        lsb_first: bits_per_sample == 1,
        block_per_ch: block_per_ch.max(4096),
        data_offset,
        data_bytes: chunk_size.saturating_sub(12),
    })
}

pub(crate) fn parse_dff(f: &mut File) -> Result<DsdMeta> {
    let mut top = [0_u8; 16];
    f.read_exact(&mut top)?;
    if &top[0..4] != b"FRM8" || &top[12..16] != b"DSD " { bail!("invalid DFF header"); }
    let (mut dsd_rate, mut channels, mut data_offset, mut data_bytes) = (2_822_400_u32, 2_u32, 0_u64, 0_u64);
    let file_len = f.metadata()?.len();
    while f.stream_position()? + 12 <= file_len {
        let mut ch_hdr = [0_u8; 12];
        f.read_exact(&mut ch_hdr)?;
        let id = &ch_hdr[0..4];
        let size = u64::from_be_bytes(ch_hdr[4..12].try_into()?);
        let pos = f.stream_position()?;
        if id == b"PROP" && size >= 4 {
            let prop_end = (pos + size).min(file_len);
            let mut kind = [0_u8; 4];
            f.read_exact(&mut kind)?;
            while f.stream_position()? + 12 <= prop_end {
                let mut sub = [0_u8; 12];
                f.read_exact(&mut sub)?;
                let sub_sz = u64::from_be_bytes(sub[4..12].try_into()?);
                let sub_pos = f.stream_position()?;
                if &sub[0..4] == b"FS  " && sub_sz >= 4 {
                    let mut b = [0_u8; 4];
                    f.read_exact(&mut b)?;
                    dsd_rate = u32::from_be_bytes(b);
                } else if &sub[0..4] == b"CHNL" && sub_sz >= 2 {
                    let mut b = [0_u8; 2];
                    f.read_exact(&mut b)?;
                    channels = u32::from(u16::from_be_bytes(b));
                }
                f.seek(SeekFrom::Start(sub_pos + sub_sz))?;
            }
        } else if id == b"DSD " {
            data_offset = pos;
            data_bytes = size;
            break;
        }
        f.seek(SeekFrom::Start(pos + size))?;
    }
    if data_bytes == 0 { bail!("missing DFF DSD audio chunk"); }
    Ok(DsdMeta {
        container: DsdContainer::Dff,
        dsd_rate: dsd_rate.max(2_822_400),
        channels: channels.max(1),
        lsb_first: false,
        block_per_ch: 4096,
        data_offset,
        data_bytes,
    })
}
