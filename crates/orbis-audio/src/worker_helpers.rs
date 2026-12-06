mod direct_hal;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use crate::decoder::DecodedStream;
pub use crate::rate_plan::{can_gapless_swap, resolve_dsp_hw_rate};
pub use direct_hal::{DirectHalChannel, DirectPump, DirectPumpCtx, process_block, pump_direct_hal, update_telemetry};
use orbis_audio_mac::MacAudioHal;
use orbis_types::{DspConfig, VolumeMode};
use rtrb::Producer;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::{Arc, Mutex, RwLock};

/// Rings hold ~400 ms at the stream rate (a fixed frame count is only 46 ms at 352.8 kHz),
/// covering worker stalls from NAS reads and IR loads.
pub fn ring_frames_for(rate: u32) -> usize {
    (rate as usize * 2 / 5).max(16_384)
}
const MAX_IR_FRAMES: usize = 131_072;

pub type RingFrame = (u32, [f32; 2]);

pub enum AudioCmd {
    Load { path: PathBuf, start_sec: f64, duration_secs: f64, autoplay: bool },
    PreloadNext { path: PathBuf, duration_secs: f64, same_album: bool, loudness_db: f64 },
    ClearPreload,
    SetPlaying(bool),
    Seek(f64),
    UpdateDsp { cfg: DspConfig, linear_vol: f64, loudness_db: f64, vol_mode: VolumeMode, vol_pct: u8 },
    LoadIr { path: PathBuf },
    ClearIr,
    ConfigureHal,
    SwapOutput { producer: Producer<RingFrame>, device_rate: u32, has_output: bool },
    SetAuChain { entries: Vec<crate::au_rack::RackEntry> },
}

pub struct SharedTelemetry {
    pub playing: Arc<AtomicBool>,
    pub ended: AtomicBool,
    pub gapless_advanced: AtomicBool,
    pub load_failed: AtomicBool,
    pub hal_direct_active: AtomicBool,
    pub sdm_active: AtomicBool,
    pub hal_changed: AtomicBool,
    pub device_rate: AtomicU32,
    pub active_gen: Arc<AtomicU32>,
    pub elapsed_bits: AtomicU64,
    pub headroom_bits: Arc<AtomicU32>,
    pub clipped_samples: AtomicU64,
    pub peak_l_bits: AtomicU32,
    pub peak_r_bits: AtomicU32,
    pub convolver_active: AtomicBool,
    pub au_active: AtomicBool,
    /// `(file, error)` of the track that just ended because it could not be read to its end; set by the worker, never
    /// by the output callback.
    pub read_failed: Mutex<Option<(PathBuf, String)>>,
}

impl Default for SharedTelemetry {
    fn default() -> Self {
        Self {
            playing: Arc::new(AtomicBool::new(false)),
            ended: AtomicBool::new(false),
            gapless_advanced: AtomicBool::new(false),
            load_failed: AtomicBool::new(false),
            hal_direct_active: AtomicBool::new(false),
            sdm_active: AtomicBool::new(false),
            hal_changed: AtomicBool::new(false),
            device_rate: AtomicU32::new(48_000),
            active_gen: Arc::new(AtomicU32::new(0)),
            elapsed_bits: AtomicU64::new(0.0_f64.to_bits()),
            headroom_bits: Arc::new(AtomicU32::new(120.0_f32.to_bits())),
            clipped_samples: AtomicU64::new(0),
            peak_l_bits: AtomicU32::new(0),
            peak_r_bits: AtomicU32::new(0),
            convolver_active: AtomicBool::new(false),
            au_active: AtomicBool::new(false),
            read_failed: Mutex::new(None),
        }
    }
}

/// Reports why `dec`, now over, stopped early, if a read failed; called once where the worker sees the track end.
/// shortcut: a track that fails inside its final crossfade window is promoted away unreported; report there too if users hit it.
pub fn report_read_error(dec: &mut DecodedStream, tel: &SharedTelemetry) {
    if let Some(error) = dec.take_read_error()
        && let Ok(mut slot) = tel.read_failed.lock()
    {
        *slot = Some((dec.path.clone(), error));
    }
}

pub struct WorkerInit {
    pub device_rate: u32,
    pub init_cfg: DspConfig,
    pub initial_vol: f64,
    pub has_output: bool,
    pub hal: Arc<RwLock<MacAudioHal>>,
}

/// Decodes a WAV/FLAC/AIFF impulse response file into stereo `f64` channels for `PartitionedConvolver`.
pub fn load_ir_channels(path: &Path, sample_rate: u32) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut dec = DecodedStream::open(path, sample_rate).ok()?;
    let (mut ir_l, mut ir_r, mut chunk) = (Vec::new(), Vec::new(), vec![0.0_f32; 4_096]);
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
    // The resampler keeps DC gain 1 per output sample, so the tap sum grows by out/src; undo that.
    let k = f64::from(dec.src_rate) / f64::from(dec.out_rate);
    // A NaN/Inf tap would turn the convolver's state to NaN for good (silence until the next load): zero it.
    ir_l.iter_mut().chain(ir_r.iter_mut()).for_each(|s| *s = if s.is_finite() { *s * k } else { 0.0 });
    (!ir_l.is_empty()).then_some((ir_l, ir_r))
}
