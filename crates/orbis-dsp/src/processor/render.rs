use super::DspProcessor;
use crate::SlewedSection;
use std::time::Instant;

impl DspProcessor {
    fn is_unity_bypass(&self) -> bool {
        !self.dither_24bit && self.is_core_identity()
    }

    /// Every stage before the clip guard / dither is a settled no-op.
    fn is_core_identity(&self) -> bool {
        !self.crossfeed_enabled
            && self.convolver.is_none()
            && self.speaker.is_settled_identity()
            && (self.cur_gain - 1.0).abs() < 1e-9
            && (self.target_gain - 1.0).abs() < 1e-9
            && self.sections.iter().all(SlewedSection::is_settled_identity)
    }

    #[inline]
    fn process_frame_f64(&mut self, x: [f64; 2]) -> [f64; 2] {
        let y = self.core_frame(x);
        self.finalize_frame(y)
    }

    /// Gain, PEQ, convolution, HeadSpace and speaker alignment; output is not clipped.
    #[inline]
    fn core_frame(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        if !self.cur_gain.is_finite() {
            self.cur_gain = if self.target_gain.is_finite() { self.target_gain } else { 1.0 };
        }
        self.cur_gain += self.slew_alpha * (self.target_gain - self.cur_gain);
        x[0] = if x[0].is_finite() { x[0] * self.cur_gain } else { 0.0 };
        x[1] = if x[1].is_finite() { x[1] * self.cur_gain } else { 0.0 };
        for sec in &mut self.sections {
            sec.slew(self.slew_alpha);
            if sec.bypass {
                continue;
            }
            for ch in 0..2 {
                let y = sec.cur.b0 * x[ch] + sec.z1[ch];
                let z1 = sec.cur.b1 * x[ch] - sec.cur.a1 * y + sec.z2[ch];
                let z2 = sec.cur.b2 * x[ch] - sec.cur.a2 * y;
                if y.is_finite() && z1.is_finite() && z2.is_finite() {
                    (sec.z1[ch], sec.z2[ch], x[ch]) = (z1, z2, y);
                } else {
                    (sec.z1[ch], sec.z2[ch], x[ch]) = (0.0, 0.0, 0.0);
                }
            }
        }
        if let Some(ref mut conv) = self.convolver {
            x = conv.process_frame(x);
        }
        if self.crossfeed_enabled {
            x = self.headspace.process_frame(x);
        }
        if !self.speaker.is_settled_identity() {
            x = self.speaker.process_frame(x);
        }
        x
    }

    /// Clip guard then requantisation: always the last thing that touches a sample.
    #[inline]
    fn finalize_frame(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        for (ch, s) in x.iter_mut().enumerate() {
            if !s.is_finite() {
                *s = 0.0;
            } else if s.abs() > 1.0 {
                self.clipped_samples = self.clipped_samples.saturating_add(1);
                *s = s.clamp(-1.0, 1.0);
            }
            // Requantise last so the DAC receives exact target-word-length samples.
            if self.dither_24bit {
                *s = self.dither.process(*s, ch);
            }
        }
        x
    }

    pub fn process_stereo_f32(&mut self, interleaved: &mut [f32]) {
        if interleaved.len() < 2 {
            return;
        }
        let started = Instant::now();
        let mut peak = [0.0_f32; 2];
        if self.is_unity_bypass() {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                for (ch, slot) in frame.iter_mut().enumerate() {
                    let s = if slot.is_finite() { *slot } else { 0.0 };
                    *slot = if s.abs() > 1.0 {
                        self.clipped_samples = self.clipped_samples.saturating_add(1);
                        s.clamp(-1.0, 1.0)
                    } else {
                        s
                    };
                    peak[ch] = peak[ch].max(slot.abs());
                }
            }
        } else {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                let y = self.process_frame_f64([f64::from(frame[0]), f64::from(frame[1])]);
                (frame[0], frame[1]) = (y[0] as f32, y[1] as f32);
                peak[0] = peak[0].max(frame[0].abs());
                peak[1] = peak[1].max(frame[1].abs());
            }
        }
        self.finish_block(interleaved, peak, started);
    }

    /// Like [`Self::process_stereo_f32`], with `insert` (an external plugin chain) run on the
    /// unclipped signal between the core stages and the clip guard + dither.
    pub fn process_stereo_f32_with(&mut self, interleaved: &mut [f32], insert: &mut dyn FnMut(&mut [f32])) {
        if interleaved.len() < 2 {
            return;
        }
        let started = Instant::now();
        if !self.is_core_identity() {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                let y = self.core_frame([f64::from(frame[0]), f64::from(frame[1])]);
                (frame[0], frame[1]) = (y[0] as f32, y[1] as f32);
            }
        }
        insert(interleaved);
        let mut peak = [0.0_f32; 2];
        for frame in interleaved.as_chunks_mut::<2>().0 {
            let y = self.finalize_frame([f64::from(frame[0]), f64::from(frame[1])]);
            (frame[0], frame[1]) = (y[0] as f32, y[1] as f32);
            peak[0] = peak[0].max(frame[0].abs());
            peak[1] = peak[1].max(frame[1].abs());
        }
        self.finish_block(interleaved, peak, started);
    }

    fn finish_block(&mut self, interleaved: &[f32], peak: [f32; 2], started: Instant) {
        self.peak_lr = peak;
        self.meter.ingest_stereo_f32(interleaved);
        let audio_secs = (interleaved.len() / 2) as f64 / self.sample_rate;
        self.last_headroom_x = (audio_secs / started.elapsed().as_secs_f64().max(1e-7)).clamp(1.0, 999.0) as f32;
    }
}
