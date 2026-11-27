use anyhow::{Context, Result, bail};
use orbis_dsp::{DoPPacker, DsdToPcm64};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DsdContainer {
    Dsf,
    Dff,
}

#[derive(Debug, Clone)]
pub struct DsdMeta {
    pub container: DsdContainer,
    pub dsd_rate: u32,
    pub channels: u32,
    pub lsb_first: bool,
    pub block_per_ch: usize,
    pub data_offset: u64,
    pub data_bytes: u64,
}

impl DsdMeta {
    pub fn duration_secs(&self) -> f64 {
        let bytes_per_sec_ch = f64::from(self.dsd_rate.max(1)) / 8.0;
        let ch_bytes = self.data_bytes as f64 / f64::from(self.channels.max(1));
        ch_bytes / bytes_per_sec_ch
    }

    pub fn dop_pcm_rate(&self) -> u32 {
        (self.dsd_rate / 16).max(88_200)
    }
}

pub struct DsdStream {
    file: File,
    pub meta: DsdMeta,
    bytes_read: u64,
    packer: DoPPacker,
    decimator: DsdToPcm64,
    pcm_queue: Vec<[f32; 2]>,
    pcm_idx: usize,
    pub position_secs: f64,
    pub ended: bool,
}

impl DsdStream {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path).with_context(|| format!("open DSD {}", path.display()))?;
        let mut magic = [0_u8; 4];
        file.read_exact(&mut magic)?;
        file.seek(SeekFrom::Start(0))?;
        let meta = match &magic {
            b"DSD " => parse_dsf(&mut file)?,
            b"FRM8" => parse_dff(&mut file)?,
            _ => bail!("unsupported DSD header"),
        };
        file.seek(SeekFrom::Start(meta.data_offset))?;
        // 4 bytes (32 DSD bits) per PCM frame: DSD64 (2.8224 MHz) -> 88.2 kHz PCM.
        let decim_bytes = ((meta.dsd_rate / 88_200) / 8).clamp(4, 16) as usize;
        Ok(Self {
            file,
            decimator: DsdToPcm64::new(meta.lsb_first, decim_bytes),
            meta,
            bytes_read: 0,
            packer: DoPPacker::new(),
            pcm_queue: Vec::new(),
            pcm_idx: 0,
            position_secs: 0.0,
            ended: false,
        })
    }

    pub fn pcm_output_rate(&self) -> u32 {
        let decim_bytes = ((self.meta.dsd_rate / 88_200) / 8).clamp(4, 16);
        (self.meta.dsd_rate / (decim_bytes * 8)).max(44_100)
    }

    pub fn seek(&mut self, seconds: f64) -> bool {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        let ch = u64::from(self.meta.channels.max(1));
        let unit = match self.meta.container {
            DsdContainer::Dsf => (self.meta.block_per_ch.max(1) as u64) * ch,
            DsdContainer::Dff => ch,
        };
        let target_byte = ((safe * f64::from(self.meta.dsd_rate) / 8.0) as u64 * ch / unit) * unit;
        let clamped = target_byte.min(self.meta.data_bytes);
        if self.file.seek(SeekFrom::Start(self.meta.data_offset + clamped)).is_err() {
            return false;
        }
        self.bytes_read = clamped;
        self.packer.reset();
        self.decimator.reset();
        self.pcm_queue.clear();
        self.pcm_idx = 0;
        self.position_secs = safe;
        self.ended = clamped >= self.meta.data_bytes;
        true
    }

    fn read_channel_pair(&mut self, max_per_ch: usize) -> Option<(Vec<u8>, Vec<u8>)> {
        if self.bytes_read >= self.meta.data_bytes {
            self.ended = true;
            return None;
        }
        let remaining = (self.meta.data_bytes - self.bytes_read) as usize;
        match self.meta.container {
            DsdContainer::Dsf => {
                let blk = self.meta.block_per_ch.max(1);
                let ch = self.meta.channels.max(1) as usize;
                let frame_bytes = blk * ch;
                if remaining < frame_bytes {
                    self.ended = true;
                    return None;
                }
                let mut buf = vec![0_u8; frame_bytes];
                if self.file.read_exact(&mut buf).is_err() {
                    self.ended = true;
                    return None;
                }
                self.bytes_read += frame_bytes as u64;
                let left = normalize_bits(&buf[..blk], self.meta.lsb_first);
                let right = if ch > 1 {
                    normalize_bits(&buf[blk..blk * 2], self.meta.lsb_first)
                } else {
                    left.clone()
                };
                Some((left, right))
            }
            DsdContainer::Dff => {
                let ch = self.meta.channels.max(1) as usize;
                let want = (max_per_ch * ch).min(remaining);
                let aligned = (want / ch) * ch;
                if aligned == 0 {
                    self.ended = true;
                    return None;
                }
                let mut buf = vec![0_u8; aligned];
                if self.file.read_exact(&mut buf).is_err() {
                    self.ended = true;
                    return None;
                }
                self.bytes_read += aligned as u64;
                let mut left = Vec::with_capacity(aligned / ch);
                let mut right = Vec::with_capacity(aligned / ch);
                for chunk in buf.chunks_exact(ch) {
                    left.push(chunk[0]);
                    right.push(*chunk.get(1).unwrap_or(&chunk[0]));
                }
                Some((left, right))
            }
        }
    }

    /// Reads native DoP v1.1 24-bit words (`0x05`/`0xFA` MSB) without touching DSD payload bits.
    pub fn fill_dop(&mut self, out: &mut Vec<[u32; 2]>, max_bytes_per_ch: usize) -> usize {
        let start = out.len();
        if let Some((l, r)) = self.read_channel_pair(max_bytes_per_ch.max(64)) {
            self.packer.pack_bytes(&l, &r, out);
            let added = out.len() - start;
            self.position_secs += (added as f64 * 16.0) / f64::from(self.meta.dsd_rate.max(1));
            added
        } else {
            0
        }
    }

    /// Auto-decimates DSD to 64-bit PCM -> f32 when DSP or software volume is active.
    pub fn fill_pcm_f32(&mut self, out: &mut [f32]) -> usize {
        let mut written = 0_usize;
        let pcm_rate = f64::from(self.pcm_output_rate());
        for pair in out.as_chunks_mut::<2>().0 {
            while self.pcm_idx >= self.pcm_queue.len() {
                let Some((l, r)) = self.read_channel_pair(2048) else {
                    self.position_secs += written as f64 / pcm_rate;
                    return written;
                };
                let mut f64_out = Vec::new();
                self.decimator.decimate_stereo(&l, &r, &mut f64_out);
                self.pcm_queue.clear();
                self.pcm_queue.extend(f64_out.into_iter().map(|[a, b]| [a as f32, b as f32]));
                self.pcm_idx = 0;
            }
            *pair = self.pcm_queue[self.pcm_idx];
            self.pcm_idx += 1;
            written += 1;
        }
        self.position_secs += written as f64 / pcm_rate;
        written
    }
}

fn normalize_bits(bytes: &[u8], lsb_first: bool) -> Vec<u8> {
    if lsb_first { bytes.iter().map(|b| b.reverse_bits()).collect() } else { bytes.to_vec() }
}

fn parse_dsf(f: &mut File) -> Result<DsdMeta> {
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

fn parse_dff(f: &mut File) -> Result<DsdMeta> {
    let mut top = [0_u8; 16];
    f.read_exact(&mut top)?;
    if &top[0..4] != b"FRM8" || &top[12..16] != b"DSD " { bail!("invalid DFF header"); }
    let mut dsd_rate = 2_822_400_u32;
    let mut channels = 2_u32;
    let mut data_offset = 0_u64;
    let mut data_bytes = 0_u64;
    let file_len = f.metadata()?.len();
    while f.stream_position()? + 12 <= file_len {
        let mut ch_hdr = [0_u8; 12];
        f.read_exact(&mut ch_hdr)?;
        let id = &ch_hdr[0..4];
        let size = u64::from_be_bytes(ch_hdr[4..12].try_into()?);
        let pos = f.stream_position()?;
        if id == b"PROP" && size >= 4 {
            let mut prop_end = pos + size;
            prop_end = prop_end.min(file_len);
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
