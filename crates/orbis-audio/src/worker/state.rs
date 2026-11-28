use super::*;

impl WorkerState {
    pub(super) fn resolve_mode(&self, is_dsd: bool) -> StreamMode {
        self.dsp_cfg
            .resolve_stream_mode(is_dsd, self.vol_mode, self.vol_pct)
    }

    pub(super) fn sync_direct_flag(&self, tel: &SharedTelemetry) {
        tel.hal_direct_active
            .store(self.direct_hal.is_some(), Ordering::Release);
        tel.hal_changed.store(true, Ordering::Release);
    }

    pub(super) fn apply_cmd(&mut self, cmd: AudioCmd, tel: &SharedTelemetry) {
        match cmd {
            AudioCmd::Load {
                path,
                start_sec,
                autoplay,
            } => {
                self.stream_gen = tel
                    .active_gen
                    .fetch_add(1, Ordering::AcqRel)
                    .wrapping_add(1);
                self.dsp.reset_stream_state();
                self.preloaded = None;
                // Drop any previous direct CoreAudio IOProc before switching hardware sample rate.
                self.direct_hal = None;
                tel.hal_direct_active.store(false, Ordering::Release);
                self.eof_pending = false;
                tel.clipped_samples.store(0, Ordering::Relaxed);
                tel.peak_l_bits.store(0, Ordering::Relaxed);
                tel.peak_r_bits.store(0, Ordering::Relaxed);
                match DecodedStream::open(&path, self.device_rate) {
                    Ok(mut dec) => {
                        let next_mode = self.resolve_mode(dec.is_dsd);
                        let hw_rate = target_hw_rate(dec.src_rate, dec.is_dsd, next_mode);
                        let mut locked_rate = self.device_rate;
                        if let Ok(mut hal) = self.hal.write() {
                            let _ = hal.prepare_stream(
                                self.prev_rate,
                                hw_rate,
                                self.prev_mode,
                                next_mode,
                            );
                            if let RateLockOutcome::LockedNative(r) = hal.last_rate_lock {
                                locked_rate = r;
                            }
                            self.direct_hal = DirectHalChannel::try_open(
                                &hal,
                                Arc::clone(&tel.active_gen),
                                Arc::clone(&tel.playing),
                                next_mode,
                                hw_rate,
                            );
                        }
                        if locked_rate != self.device_rate {
                            self.device_rate = locked_rate;
                            tel.device_rate.store(locked_rate, Ordering::Release);
                            self.dsp.set_sample_rate(locked_rate);
                            // Re-open stream at the locked DAC rate so `src_rate == device_rate` (zero resampling).
                            if let Ok(exact) = DecodedStream::open(&path, locked_rate) {
                                dec = exact;
                            }
                        }
                        (self.prev_rate, self.prev_mode) = (hw_rate, next_mode);
                        let safe_start = if start_sec.is_finite() {
                            start_sec.max(0.0)
                        } else {
                            0.0
                        };
                        if safe_start > 0.05 {
                            dec.seek(safe_start);
                        }
                        tel.elapsed_bits
                            .store(dec.position_secs.to_bits(), Ordering::Relaxed);
                        tel.ended.store(false, Ordering::Relaxed);
                        tel.load_failed.store(false, Ordering::Relaxed);
                        tel.playing.store(autoplay, Ordering::Relaxed);
                        if let Ok(mut hal) = self.hal.write() {
                            hal.set_playback_active(autoplay);
                        }
                        self.active = Some(dec);
                        self.sync_direct_flag(tel);
                    }
                    Err(_) => {
                        self.active = None;
                        if let Ok(mut hal) = self.hal.write() {
                            hal.set_playback_active(false);
                        }
                        tel.elapsed_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
                        tel.ended.store(false, Ordering::Relaxed);
                        tel.playing.store(false, Ordering::Relaxed);
                        tel.load_failed.store(true, Ordering::Relaxed);
                        self.sync_direct_flag(tel);
                    }
                }
            }
            AudioCmd::PreloadNext { path } => {
                self.preloaded = DecodedStream::open(&path, self.device_rate).ok()
            }
            AudioCmd::SetPlaying(play) => {
                let eff = play && self.active.is_some();
                tel.playing.store(eff, Ordering::Relaxed);
                if let Ok(mut hal) = self.hal.write() {
                    hal.set_playback_active(eff);
                }
            }
            AudioCmd::Seek(sec) => {
                if let Some(ref mut dec) = self.active {
                    self.stream_gen = tel
                        .active_gen
                        .fetch_add(1, Ordering::AcqRel)
                        .wrapping_add(1);
                    self.dsp.reset_stream_state();
                    self.eof_pending = false;
                    dec.seek(sec);
                    tel.elapsed_bits
                        .store(dec.position_secs.to_bits(), Ordering::Relaxed);
                    tel.ended.store(false, Ordering::Relaxed);
                }
            }
            AudioCmd::UpdateDsp {
                cfg,
                linear_vol,
                loudness_db,
                vol_mode,
                vol_pct,
            } => {
                (self.dsp_cfg, self.vol_mode, self.vol_pct) = (cfg.clone(), vol_mode, vol_pct);
                if let Some(ref dec) = self.active
                    && dec.is_dsd
                    && self.resolve_mode(true) != StreamMode::BitPerfectDoP
                    && self.direct_hal.as_ref().is_some_and(|h| h.is_dop)
                {
                    // Hardware safety interlock: drop raw DoP immediately when DSP/software volume activates.
                    self.direct_hal = None;
                    self.sync_direct_flag(tel);
                }
                self.dsp.set_loudness_gain_db(loudness_db);
                self.dsp.update_config(&cfg, linear_vol);
            }
            AudioCmd::LoadIr { path } => {
                if let Some((l, r)) = load_ir_channels(&path, self.device_rate) {
                    self.dsp.load_impulse_response(&l, &r);
                }
            }
            AudioCmd::ClearIr => self.dsp.clear_impulse_response(),
            AudioCmd::ConfigureHal { device_rate } => {
                // Close any existing direct IOProc; the following `Load` opens the new one cleanly once.
                self.direct_hal = None;
                if self.device_rate != device_rate {
                    self.device_rate = device_rate;
                    tel.device_rate.store(device_rate, Ordering::Release);
                    self.dsp.set_sample_rate(device_rate);
                }
                self.sync_direct_flag(tel);
            }
            AudioCmd::SwapOutput { .. } => {}
        }
    }

    pub(super) fn try_gapless_swap(&mut self, tel: &SharedTelemetry) -> bool {
        let (Some(cur), Some(next)) = (&self.active, &self.preloaded) else {
            return false;
        };
        if cur.src_rate != next.src_rate || self.prev_mode != self.resolve_mode(next.is_dsd) {
            return false;
        }
        self.active = self.preloaded.take();
        tel.elapsed_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        tel.gapless_advanced.store(true, Ordering::Release);
        true
    }
}
