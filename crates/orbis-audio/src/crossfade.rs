use crate::decoder::DecodedStream;
use std::f32::consts::FRAC_PI_2;

/// Smart crossfade state that stays strictly gapless (disabled) for consecutive same-album tracks and DSD.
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

    pub fn start(&mut self, secs: f64, sample_rate: u32) {
        let frames = ((secs.clamp(0.0, 10.0) * f64::from(sample_rate.max(8_000))) as usize).max(1);
        self.active = true;
        self.total_frames = frames;
        self.done_frames = 0;
    }
}

/// Returns true only when crossfade is enabled, tracks belong to different albums, stream is PCM, and remaining time entered the fade window.
pub fn should_start_crossfade(crossfade_secs: u8, same_album: bool, is_dsd: bool, remaining_secs: f64, has_preloaded: bool) -> bool {
    if crossfade_secs == 0 || same_album || is_dsd || !has_preloaded || !remaining_secs.is_finite() {
        return false;
    }
    remaining_secs > 0.15 && remaining_secs <= f64::from(crossfade_secs.min(10))
}

/// Cosine/sine fade gains normalised so they sum to 1: two full-scale (correlated) tracks never overshoot
/// 0 dBFS, which the raw equal-power curve does by +3 dB mid-fade. Uncorrelated material dips ~3 dB instead.
fn fade_gains(t: f32) -> (f32, f32) {
    let (out, inn) = ((t * FRAC_PI_2).cos(), (t * FRAC_PI_2).sin());
    let norm = out + inn;
    (out / norm, inn / norm)
}

/// Mixes `next` into `cur_interleaved` along [`fade_gains`]; returns `true` once the crossfade completes.
pub fn mix_crossfade_chunk(cur_interleaved: &mut [f32], next: &mut DecodedStream, next_scratch: &mut Vec<f32>, frames: usize, cf: &mut CrossfadeState) -> bool {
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
        let (fade_out, fade_in) = fade_gains(t);
        let (nl, nr) = if f < next_frames { (next_scratch[f * 2], next_scratch[f * 2 + 1]) } else { (0.0, 0.0) };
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
        // Same source rate too: the next track opened at the device rate, so a different one would be resampled for the whole fade.
        let same_rate = preloaded.as_ref().is_some_and(|n| !n.is_dsd && n.out_rate == cur.out_rate && n.src_rate == cur.src_rate);
        if same_rate && should_start_crossfade(crossfade_secs, same_album, cur.is_dsd, rem, true) {
            // Fade over what is left (a seek into the window leaves less than the setting), so both
            // tracks reach their end gain together instead of cutting the old one and jumping the new one.
            cf.start(rem.min(f64::from(crossfade_secs)), device_rate);
        }
    }
    if cf.active
        && let Some(next) = preloaded.as_mut()
        && mix_crossfade_chunk(cur_buf, next, xfade_scratch, frames, cf)
    {
        return finish_crossfade(active, preloaded, active_duration, preloaded_duration, cf);
    }
    false
}

/// Promotes the already-mixing next track (it renders at device rate, so no rate check) when a crossfade is in flight.
/// Called at end of the current track too, since the fade window usually outlasts the remaining audio.
pub fn finish_crossfade(
    active: &mut Option<DecodedStream>,
    preloaded: &mut Option<DecodedStream>,
    active_duration: &mut f64,
    preloaded_duration: &mut f64,
    cf: &mut CrossfadeState,
) -> bool {
    if !cf.active || preloaded.is_none() {
        return false;
    }
    *active = preloaded.take();
    *active_duration = *preloaded_duration;
    *preloaded_duration = 0.0;
    cf.reset();
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{CrossfadeState, fade_gains, finish_crossfade, should_start_crossfade};
    use crate::decoder::DecodedStream;

    #[test]
    fn crossfade_in_flight_promotes_next_track_at_end_of_current() {
        let wav = std::env::temp_dir().join(format!("orbis-xfade-{}.wav", std::process::id()));
        let frames = 4_800_u32;
        let mut b = Vec::new();
        for chunk in [
            &b"RIFF"[..],
            &(36 + frames * 4).to_le_bytes(),
            b"WAVEfmt ",
            &16_u32.to_le_bytes(),
            &1_u16.to_le_bytes(),
            &2_u16.to_le_bytes(),
            &44_100_u32.to_le_bytes(),
            &(44_100_u32 * 4).to_le_bytes(),
            &4_u16.to_le_bytes(),
            &16_u16.to_le_bytes(),
            b"data",
            &(frames * 4).to_le_bytes(),
        ] {
            b.extend_from_slice(chunk);
        }
        b.resize(b.len() + (frames * 4) as usize, 0);
        std::fs::write(&wav, b).unwrap();
        // Next track has a different source rate than the device; it is already resampled to 48 kHz.
        let mut active = Some(DecodedStream::open(&wav, 48_000).unwrap());
        let mut next = DecodedStream::open(&wav, 48_000).unwrap();
        next.fill_stereo(&mut [0.0; 512]);
        let next_pos = next.position_secs;
        let mut preloaded = Some(next);
        let (mut dur, mut next_dur) = (10.0, 7.0);
        let mut cf = CrossfadeState::default();
        assert!(!finish_crossfade(&mut active, &mut preloaded, &mut dur, &mut next_dur, &mut cf), "no fade, no promotion");
        cf.start(5.0, 48_000);
        assert!(finish_crossfade(&mut active, &mut preloaded, &mut dur, &mut next_dur, &mut cf));
        assert!(preloaded.is_none() && !cf.active && dur == 7.0);
        assert_eq!(active.unwrap().position_secs, next_pos, "next track continues where the fade left it");
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn crossfade_gains_never_overshoot_full_scale() {
        assert_eq!(fade_gains(0.0), (1.0, 0.0));
        let (o, i) = fade_gains(1.0);
        assert!(o.abs() < 1e-6 && (i - 1.0).abs() < 1e-6);
        for k in 0..=1_000 {
            let (o, i) = fade_gains(k as f32 / 1_000.0);
            assert!(o + i <= 1.0 + 1e-6, "full-scale sum overshoots at t={k}");
        }
    }

    #[test]
    fn smart_crossfade_stays_gapless_within_same_album_and_dsd() {
        assert!(!should_start_crossfade(0, false, false, 2.0, true));
        assert!(!should_start_crossfade(5, true, false, 2.0, true), "same album must remain gapless");
        assert!(!should_start_crossfade(5, false, true, 2.0, true), "DSD must remain gapless");
        assert!(!should_start_crossfade(5, false, false, 9.0, true), "too early before fade window");
        assert!(should_start_crossfade(5, false, false, 4.5, true), "cross-album track should crossfade");

        let mut st = CrossfadeState::default();
        st.start(3.0, 48_000);
        assert!(st.active && st.total_frames == 144_000);
        st.reset();
        assert!(!st.active);
    }
}
