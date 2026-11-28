use orbis_dsp::DoPPacker;
use orbis_types::StreamMode;

/// Sample-accurate Drain Barrier + Per-DAC `resync_delay_ms` (`0..2000ms`).
/// Emits valid PCM `0.0` or DoP `0x69` zero-modulation frames across rate/format changes
/// so USB/I2S DAC PLLs lock cleanly without clipping Track 2's opening transient.
#[derive(Debug, Clone)]
pub struct DrainBarrier {
    pub resync_delay_ms: u16,
    pending_silence_frames: usize,
    pending_mode: StreamMode,
}

impl Default for DrainBarrier {
    fn default() -> Self {
        Self::new(50)
    }
}

impl DrainBarrier {
    pub fn new(resync_delay_ms: u16) -> Self {
        Self {
            resync_delay_ms: resync_delay_ms.min(2_000),
            pending_silence_frames: 0,
            pending_mode: StreamMode::BitPerfectPcm,
        }
    }

    pub fn set_resync_delay_ms(&mut self, ms: u16) {
        self.resync_delay_ms = ms.min(2_000);
    }

    /// Triggers a barrier when sample rate or PCM<->DoP mode changes; returns frames of silence scheduled.
    pub fn trigger_if_needed(
        &mut self,
        prev_rate: u32,
        next_rate: u32,
        prev_mode: StreamMode,
        next_mode: StreamMode,
    ) -> usize {
        if prev_rate == next_rate && prev_mode == next_mode {
            return 0;
        }
        let safe_rate = next_rate.clamp(8_000, 768_000);
        let max_frames = 768_000_usize * 2;
        let frames = (((u64::from(safe_rate) * u64::from(self.resync_delay_ms)) / 1_000) as usize)
            .min(max_frames);
        self.pending_silence_frames = frames;
        self.pending_mode = next_mode;
        frames
    }

    pub fn remaining_frames(&self) -> usize {
        self.pending_silence_frames
    }

    /// Consumes up to `max_frames` of PCM `0.0` silence frames.
    pub fn emit_pcm_silence(&mut self, out: &mut [[f32; 2]]) -> usize {
        let take = self.pending_silence_frames.min(out.len());
        for frame in &mut out[..take] {
            *frame = [0.0, 0.0];
        }
        self.pending_silence_frames -= take;
        take
    }

    /// Consumes up to `max_frames` of hardware-safe DoP v1.1 `0x69` silence words.
    pub fn emit_dop_silence(
        &mut self,
        packer: &mut DoPPacker,
        max_frames: usize,
        out: &mut Vec<[u32; 2]>,
    ) -> usize {
        let take = self.pending_silence_frames.min(max_frames);
        packer.emit_silence(take, out);
        self.pending_silence_frames -= take;
        take
    }
}
