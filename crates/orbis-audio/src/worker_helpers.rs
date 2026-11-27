use crate::decoder::DecodedStream;
use orbis_audio_mac::{HalOutputStream, HalWordFrame, MacAudioHal};
use orbis_dsp::DoPPacker;
use orbis_types::{DspConfig, StreamMode, VolumeMode};
use rtrb::{Producer, RingBuffer};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};

pub const HAL_RING_FRAMES: usize = 16_384;
const MAX_IR_FRAMES: usize = 131_072;

pub type RingFrame = (u32, [f32; 2]);

pub enum AudioCmd {
    Load { path: PathBuf, start_sec: f64, autoplay: bool },
    PreloadNext { path: PathBuf },
    SetPlaying(bool),
    Seek(f64),
    UpdateDsp { cfg: DspConfig, linear_vol: f64, loudness_db: f64, vol_mode: VolumeMode, vol_pct: u8 },
    LoadIr { path: PathBuf },
    ClearIr,
    ConfigureHal { target: String, exclusive: bool, resync_delay_ms: u16 },
    SwapOutput {
        producer: Producer<RingFrame>,
        target: String,
        device_rate: u32,
        has_output: bool,
        exclusive: bool,
        resync_delay_ms: u16,
    },
}

pub struct SharedTelemetry {
    pub playing: Arc<AtomicBool>,
    pub ended: AtomicBool,
    pub gapless_advanced: AtomicBool,
    pub load_failed: AtomicBool,
    pub active_gen: Arc<AtomicU32>,
    pub elapsed_bits: AtomicU64,
    pub headroom_bits: Arc<AtomicU32>,
    pub clipped_samples: AtomicU64,
    pub peak_l_bits: AtomicU32,
    pub peak_r_bits: AtomicU32,
}

impl Default for SharedTelemetry {
    fn default() -> Self {
        Self {
            playing: Arc::new(AtomicBool::new(false)),
            ended: AtomicBool::new(false),
            gapless_advanced: AtomicBool::new(false),
            load_failed: AtomicBool::new(false),
            active_gen: Arc::new(AtomicU32::new(0)),
            elapsed_bits: AtomicU64::new(0.0_f64.to_bits()),
            headroom_bits: Arc::new(AtomicU32::new(120.0_f32.to_bits())),
            clipped_samples: AtomicU64::new(0),
            peak_l_bits: AtomicU32::new(0),
            peak_r_bits: AtomicU32::new(0),
        }
    }
}

pub struct WorkerInit {
    pub device_rate: u32,
    pub init_cfg: DspConfig,
    pub initial_vol: f64,
    pub ring_cap: usize,
    pub has_output: bool,
}

/// Decodes a WAV/FLAC/AIFF impulse response file into stereo `f64` channels for `PartitionedConvolver`.
pub fn load_ir_channels(path: &Path, sample_rate: u32) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut dec = DecodedStream::open(path, sample_rate).ok()?;
    let (mut ir_l, mut ir_r) = (Vec::new(), Vec::new());
    let mut chunk = vec![0.0_f32; 4_096];
    while !dec.ended && ir_l.len() < MAX_IR_FRAMES {
        let frames = dec.fill_stereo(&mut chunk);
        if frames == 0 {
            break;
        }
        for pair in chunk[..frames * 2].as_chunks::<2>().0 {
            ir_l.push(f64::from(pair[0]));
            ir_r.push(f64::from(pair[1]));
        }
    }
    if ir_l.is_empty() { None } else { Some((ir_l, ir_r)) }
}

/// Manages optional direct CoreAudio HAL stream for true Exclusive Integer / DoP v1.1 output.
pub struct DopHalChannel {
    pub _stream: HalOutputStream,
    pub producer: Producer<HalWordFrame>,
    pub packer: DoPPacker,
}

impl DopHalChannel {
    pub fn try_open(
        hal: &MacAudioHal,
        active_gen: Arc<AtomicU32>,
        playing: Arc<AtomicBool>,
        mode: StreamMode,
    ) -> Option<Self> {
        if mode != StreamMode::BitPerfectDoP || !hal.target.exclusive_hog || !hal.target.dop_capable {
            return None;
        }
        let dev_id = hal.target.id.parse::<u32>().ok()?;
        let (producer, consumer) = RingBuffer::<HalWordFrame>::new(HAL_RING_FRAMES);
        let stream = HalOutputStream::open(dev_id, consumer, active_gen, playing, true).ok()?;
        Some(Self { _stream: stream, producer, packer: DoPPacker::new() })
    }

    pub fn push_dop_words(&mut self, stream_gen: u32, words: &[[u32; 2]]) -> usize {
        let mut pushed = 0_usize;
        for &[l, r] in words {
            if self.producer.push((stream_gen, [(l << 8) as i32, (r << 8) as i32])).is_err() {
                break;
            }
            pushed += 1;
        }
        pushed
    }
}
