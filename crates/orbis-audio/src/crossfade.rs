use crate::decoder::DecodedStream;
use std::f32::consts::FRAC_PI_2;

/// Equal-power smart crossfade state that stays strictly gapless (disabled) for consecutive same-album tracks and DSD.
#[derive(Debug, Default)]
pub struct CrossfadeState {
    pub active: bool,
    pub total_frames: usize,
    pub done_frames: usize,
}

impl CrossfadeState {
    pub fn reset(&mut self) {
        self.active = false;
        self.total_frames = 0;
        self.done_frames = 0;
    }

    pub fn start(&mut self, secs: u8, sample_rate: u32) {
        let frames = (usize::from(secs.min(10)) * sample_rate.max(8_000) as usize).max(1);
        self.active = true;
        self.total_frames = frames;
        self.done_frames = 0;
    }
}

/// Returns true only when crossfade is enabled, tracks belong to different albums, stream is PCM, and remaining time entered the fade window.
pub fn should_start_crossfade(
    crossfade_secs: u8,
    same_album: bool,
    is_dsd: bool,
    remaining_secs: f64,
    has_preloaded: bool,
) -> bool {
    if crossfade_secs == 0 || same_album || is_dsd || !has_preloaded || !remaining_secs.is_finite() {
        return false;
    }
    remaining_secs > 0.15 && remaining_secs <= f64::from(crossfade_secs.min(10))
}

/// Mixes `next` into `cur_interleaved` using an equal-power cosine/sine curve; returns `true` once the crossfade completes.
pub fn mix_crossfade_chunk(
    cur_interleaved: &mut [f32],
    next: &mut DecodedStream,
    next_scratch: &mut Vec<f32>,
    frames: usize,
    cf: &mut CrossfadeState,
) -> bool {
    if !cf.active || frames == 0 {
        return false;
    }
    let samples = frames * 2;
    if next_scratch.len() < samples {
        next_scratch.resize(samples, 0.0);
    }
    let next_frames = next.fill_stereo(&mut next_scratch[..samples]);
    let total = cf.total_frames.max(1) as f32;
    for f in 0..frames {
        let t = ((cf.done_frames + f) as f32 / total).clamp(0.0, 1.0);
        let fade_out = (t * FRAC_PI_2).cos();
        let fade_in = (t * FRAC_PI_2).sin();
        let (nl, nr) = if f < next_frames {
            (next_scratch[f * 2], next_scratch[f * 2 + 1])
        } else {
            (0.0, 0.0)
        };
        cur_interleaved[f * 2] = cur_interleaved[f * 2] * fade_out + nl * fade_in;
        cur_interleaved[f * 2 + 1] = cur_interleaved[f * 2 + 1] * fade_out + nr * fade_in;
    }
    cf.done_frames = cf.done_frames.saturating_add(frames);
    cf.done_frames >= cf.total_frames
}

/// Applies Smart Crossfade when approaching track end across different albums; returns `true` when promoted to `preloaded`.
#[allow(clippy::too_many_arguments)]
pub fn maybe_mix_smart_crossfade(
    active: &mut Option<DecodedStream>,
    preloaded: &mut Option<DecodedStream>,
    same_album: bool,
    crossfade_secs: u8,
    active_duration: &mut f64,
    preloaded_duration: &mut f64,
    device_rate: u32,
    cf: &mut CrossfadeState,
    xfade_scratch: &mut Vec<f32>,
    cur_buf: &mut [f32],
    frames: usize,
) -> bool {
    let Some(cur) = active.as_ref() else { return false };
    if !cf.active {
        let rem = *active_duration - cur.position_secs;
        let same_rate = preloaded.as_ref().is_some_and(|n| !n.is_dsd && n.out_rate == cur.out_rate);
        if same_rate && should_start_crossfade(crossfade_secs, same_album, cur.is_dsd, rem, true) {
            cf.start(crossfade_secs, device_rate);
        }
    }
    if cf.active && let Some(next) = preloaded.as_mut()
        && mix_crossfade_chunk(cur_buf, next, xfade_scratch, frames, cf)
    {
        *active = preloaded.take();
        *active_duration = *preloaded_duration;
        *preloaded_duration = 0.0;
        cf.reset();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{CrossfadeState, should_start_crossfade};

    #[test]
    fn smart_crossfade_stays_gapless_within_same_album_and_dsd() {
        assert!(!should_start_crossfade(0, false, false, 2.0, true));
        assert!(!should_start_crossfade(5, true, false, 2.0, true), "same album must remain gapless");
        assert!(!should_start_crossfade(5, false, true, 2.0, true), "DSD must remain gapless");
        assert!(!should_start_crossfade(5, false, false, 9.0, true), "too early before fade window");
        assert!(should_start_crossfade(5, false, false, 4.5, true), "cross-album track should crossfade");

        let mut st = CrossfadeState::default();
        st.start(3, 48_000);
        assert!(st.active && st.total_frames == 144_000);
        st.reset();
        assert!(!st.active);
    }
}
