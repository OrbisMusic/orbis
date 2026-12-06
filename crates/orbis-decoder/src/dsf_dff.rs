use crate::dsd_parse::{parse_dff, parse_dsf};
use crate::error::keep_read_error;
use crate::{Error, Result};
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
    /// Real audio bytes per channel (DSF sample count / 8); bytes beyond are block padding.
    pub ch_bytes_limit: u64,
}

impl DsdMeta {
    pub fn duration_secs(&self) -> f64 {
        let bytes_per_sec_ch = f64::from(self.dsd_rate.max(1)) / 8.0;
        let ch_bytes = (self.data_bytes / u64::from(self.channels.max(1))).min(self.ch_bytes_limit);
        ch_bytes as f64 / bytes_per_sec_ch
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
    /// The decimator's filter tail was emitted after the last byte (once per play-through).
    tail_flushed: bool,
    pub position_secs: f64,
    pub ended: bool,
    /// The first read failure, which ended the stream.
    pub(crate) read_error: Option<String>,
}

/// PCM sample rate produced by `DsdToPcm64` decimation for a given native DSD rate.
pub fn dsd_pcm_output_rate(dsd_rate: u32) -> u32 {
    let decim_bytes = ((dsd_rate / 88_200) / 8).clamp(4, 16);
    (dsd_rate / (decim_bytes * 8)).max(44_100)
}

impl DsdStream {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path).map_err(|source| Error::Open { path: path.to_path_buf(), source })?;
        let mut magic = [0_u8; 4];
        file.read_exact(&mut magic)?;
        file.seek(SeekFrom::Start(0))?;
        let meta = match &magic {
            b"DSD " => parse_dsf(&mut file)?,
            b"FRM8" => parse_dff(&mut file)?,
            _ => return Err(Error::InvalidDsd("unsupported DSD header".into())),
        };
        file.seek(SeekFrom::Start(meta.data_offset))?;
        // 4 bytes (32 DSD bits) per PCM frame: DSD64 (2.8224 MHz) -> 88.2 kHz PCM.
        let decim_bytes = ((meta.dsd_rate / 88_200) / 8).clamp(4, 16) as usize;
        Ok(Self {
            file,
            decimator: DsdToPcm64::new(decim_bytes),
            meta,
            bytes_read: 0,
            packer: DoPPacker::new(),
            pcm_queue: Vec::new(),
            pcm_idx: 0,
            tail_flushed: false,
            position_secs: 0.0,
            ended: false,
            read_error: None,
        })
    }

    pub fn pcm_output_rate(&self) -> u32 {
        dsd_pcm_output_rate(self.meta.dsd_rate)
    }

    pub fn seek(&mut self, seconds: f64) -> bool {
        let safe = if seconds.is_finite() { seconds.clamp(0.0, 86_400.0 * 7.0) } else { 0.0 };
        let ch = u64::from(self.meta.channels.max(1));
        let unit = match self.meta.container {
            DsdContainer::Dsf => (self.meta.block_per_ch.max(1) as u64).saturating_mul(ch).max(1),
            DsdContainer::Dff => ch,
        };
        let bytes_per_ch = (safe * f64::from(self.meta.dsd_rate) / 8.0) as u64;
        let target_byte = (bytes_per_ch.saturating_mul(ch) / unit).saturating_mul(unit);
        let clamped = target_byte.min(self.meta.data_bytes);
        let Some(offset) = self.meta.data_offset.checked_add(clamped) else {
            return false;
        };
        if self.file.seek(SeekFrom::Start(offset)).is_err() {
            return false;
        }
        self.bytes_read = clamped;
        self.packer.reset();
        self.decimator.reset();
        self.pcm_queue.clear();
        self.pcm_idx = 0;
        self.tail_flushed = false;
        self.position_secs = safe;
        self.ended = clamped >= self.meta.data_bytes;
        self.read_error = None;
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
                let Some(frame_bytes) = blk.checked_mul(ch) else {
                    self.ended = true;
                    return None;
                };
                if frame_bytes > 8 * 1_048_576 || remaining < frame_bytes {
                    self.ended = true;
                    return None;
                }
                let ch_done = self.bytes_read / ch as u64;
                let keep = self.meta.ch_bytes_limit.saturating_sub(ch_done).min(blk as u64) as usize;
                if keep == 0 {
                    self.ended = true;
                    return None;
                }
                let mut buf = vec![0_u8; frame_bytes];
                if let Err(e) = self.file.read_exact(&mut buf) {
                    keep_read_error(&mut self.read_error, &e);
                    self.ended = true;
                    return None;
                }
                self.bytes_read += frame_bytes as u64;
                let left = normalize_bits(&buf[..keep], self.meta.lsb_first);
                let right = if ch > 1 { normalize_bits(&buf[blk..blk + keep], self.meta.lsb_first) } else { left.clone() };
                Some((left, right))
            }
            DsdContainer::Dff => {
                let ch = self.meta.channels.max(1) as usize;
                let want = max_per_ch.min(1_048_576).saturating_mul(ch).min(remaining);
                let aligned = (want / ch) * ch;
                if aligned == 0 {
                    self.ended = true;
                    return None;
                }
                let mut buf = vec![0_u8; aligned];
                if let Err(e) = self.file.read_exact(&mut buf) {
                    keep_read_error(&mut self.read_error, &e);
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
                let mut f64_out = Vec::new();
                if let Some((l, r)) = self.read_channel_pair(2048) {
                    self.decimator.decimate_stereo(&l, &r, &mut f64_out);
                } else if self.read_error.is_none() && !self.tail_flushed {
                    // The last audio still sits in the filter: push it out instead of cutting it off.
                    self.tail_flushed = true;
                    self.decimator.flush(&mut f64_out);
                } else {
                    self.position_secs += written as f64 / pcm_rate;
                    return written;
                }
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
