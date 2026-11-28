use super::*;

impl DspProcessor {
    fn poll_lockfree_params(&mut self) {
        let ep = self.param_epoch.load(Ordering::Acquire);
        if ep != self.seen_epoch {
            self.seen_epoch = ep;
            let snap = self.shared_params.load();
            self.loudness_gain_db = if snap.loudness_gain_db.is_finite() {
                snap.loudness_gain_db.clamp(-24.0, 12.0)
            } else {
                0.0
            };
            self.update_config(&snap.cfg, snap.linear_volume);
        }
    }

    fn is_unity_bypass(&self) -> bool {
        !self.crossfeed_enabled
            && !self.dither_24bit
            && self.convolver.is_none()
            && (self.cur_gain - 1.0).abs() < 1e-9
            && (self.target_gain - 1.0).abs() < 1e-9
            && self.sections.iter().all(SlewedSection::is_settled_identity)
    }

    #[inline]
    fn process_frame_f64(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        if !self.cur_gain.is_finite() {
            self.cur_gain = if self.target_gain.is_finite() {
                self.target_gain
            } else {
                1.0
            };
        }
        self.cur_gain += self.slew_alpha * (self.target_gain - self.cur_gain);
        x[0] = if x[0].is_finite() {
            x[0] * self.cur_gain
        } else {
            0.0
        };
        x[1] = if x[1].is_finite() {
            x[1] * self.cur_gain
        } else {
            0.0
        };
        for sec in &mut self.sections {
            if sec.is_settled_identity() {
                continue;
            }
            sec.cur.slew_towards(&sec.target, self.slew_alpha);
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
            x = self.bs2b.process_frame(x);
        }
        for ch in 0..2 {
            if self.dither_24bit {
                x[ch] += self.dither.next_sample();
            }
            if !x[ch].is_finite() {
                x[ch] = 0.0;
            } else if x[ch].abs() > 1.0 {
                self.clipped_samples = self.clipped_samples.saturating_add(1);
                x[ch] = x[ch].clamp(-1.0, 1.0);
            }
        }
        x
    }

    pub fn process_f64(&mut self, interleaved: &mut [f64]) {
        self.poll_lockfree_params();
        if interleaved.len() < 2 {
            return;
        }
        let started = Instant::now();
        let mut peak = [0.0_f32; 2];
        for frame in interleaved.as_chunks_mut::<2>().0 {
            let y = if self.is_unity_bypass() {
                *frame
            } else {
                self.process_frame_f64(*frame)
            };
            *frame = y;
            peak[0] = peak[0].max(y[0].abs() as f32);
            peak[1] = peak[1].max(y[1].abs() as f32);
        }
        self.peak_lr = peak;
        let audio_secs = (interleaved.len() / 2) as f64 / self.sample_rate;
        self.last_headroom_x =
            (audio_secs / started.elapsed().as_secs_f64().max(1e-7)).clamp(1.0, 999.0) as f32;
    }

    pub fn process_stereo_f32(&mut self, interleaved: &mut [f32]) {
        self.poll_lockfree_params();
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
        self.peak_lr = peak;
        self.meter.ingest_stereo_f32(interleaved);
        let audio_secs = (interleaved.len() / 2) as f64 / self.sample_rate;
        self.last_headroom_x =
            (audio_secs / started.elapsed().as_secs_f64().max(1e-7)).clamp(1.0, 999.0) as f32;
    }
}
