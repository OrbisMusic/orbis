use super::WorkerState;
use crate::decoder::DecodedStream;
use crate::worker_helpers::{AudioCmd, DirectHalChannel, SharedTelemetry, load_ir_channels, resolve_dsp_hw_rate};
use orbis_audio_mac::RateLockOutcome;
use orbis_types::StreamMode;
use std::sync::Arc;
use std::sync::atomic::Ordering;

impl WorkerState {
    pub(crate) fn fail_load(&mut self, tel: &SharedTelemetry) {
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

    pub(super) fn apply_cmd(&mut self, cmd: AudioCmd, tel: &SharedTelemetry) {
        match cmd {
            AudioCmd::Load { path, start_sec, duration_secs, autoplay } => {
                self.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
                tel.gapless_advanced.store(false, Ordering::Release);
                self.dsp.reset_stream_state();
                self.au.reset();
                self.preloaded = None;
                self.pending_preload = None;
                self.preloaded_duration = 0.0;
                self.preloaded_same_album = false;
                self.active_duration = if duration_secs.is_finite() { duration_secs.max(0.0) } else { 0.0 };
                self.crossfade.reset();
                self.direct_hal = None;
                self.eof_pending = false;
                tel.clipped_samples.store(0, Ordering::Relaxed);
                tel.peak_l_bits.store(0, Ordering::Relaxed);
                tel.peak_r_bits.store(0, Ordering::Relaxed);
                match DecodedStream::open(&path, self.device_rate) {
                    Ok(mut dec) => {
                        let next_mode = self.resolve_mode(dec.is_dsd, dec.src_rate);
                        let (supported, can_dop) = self.hal.read().map(|h| (h.target.supported_rates.clone(), h.dop_allowed())).unwrap_or_default();
                        let (hw_rate, pcm_to_dop) = resolve_dsp_hw_rate(dec.src_rate, dec.is_dsd, next_mode, &self.dsp_cfg, &supported, can_dop);
                        let hw_mode = if pcm_to_dop { StreamMode::BitPerfectDoP } else { next_mode };
                        // The rate lock polls for up to 5 s, so it runs with the HAL lock released (UI readers stay live).
                        let job = self.hal.write().ok().and_then(|mut hal| hal.begin_stream(self.prev_rate, hw_rate, self.prev_mode, hw_mode));
                        let outcome = job.map(|j| j.run());
                        let mut stream_rate = self.shared_rate;
                        let plan = self.hal.write().ok().and_then(|mut hal| {
                            hal.finish_stream(hw_rate, outcome);
                            DirectHalChannel::plan(&mut hal, next_mode, hw_rate, pcm_to_dop)
                        });
                        // Opening retries a refusing device, so it also runs with the HAL lock released.
                        let opened = plan.map(|(dev_id, is_dop)| {
                            (dev_id, DirectHalChannel::open(dev_id, is_dop, pcm_to_dop, hw_rate, Arc::clone(&tel.active_gen), Arc::clone(&tel.playing)))
                        });
                        if let Ok(mut hal) = self.hal.write() {
                            self.direct_hal = match opened {
                                // The user may have switched device meanwhile; a stream on the old one is dropped.
                                Some((dev_id, res)) if hal.target.id == dev_id.to_string() => res.map_err(|e| hal.direct_error = Some(e.to_string())).ok(),
                                _ => None,
                            };
                            // Only the Direct HAL stream runs at the device rate; the cpal stream keeps the rate it was built at.
                            if self.direct_hal.is_some() {
                                stream_rate = match hal.last_rate_lock {
                                    RateLockOutcome::LockedNative(r) => r,
                                    _ => hal.target.nominal_rate,
                                };
                            }
                        }
                        if stream_rate != self.device_rate {
                            self.set_device_rate(stream_rate, tel);
                            // A decoder left at the old rate would play at the wrong speed: fail the load instead.
                            match DecodedStream::open(&path, stream_rate) {
                                Ok(exact) => dec = exact,
                                Err(_) => return self.fail_load(tel),
                            }
                        }
                        (self.prev_rate, self.prev_mode) = (hw_rate, hw_mode);
                        let safe_start = if start_sec.is_finite() { start_sec.max(0.0) } else { 0.0 };
                        if safe_start > 0.05 {
                            dec.seek(safe_start);
                        }
                        tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                        tel.ended.store(false, Ordering::Relaxed);
                        tel.load_failed.store(false, Ordering::Relaxed);
                        tel.playing.store(autoplay, Ordering::Relaxed);
                        if let Ok(mut hal) = self.hal.write() {
                            hal.set_playback_active(autoplay);
                        }
                        self.active = Some(dec);
                        self.sync_direct_flag(tel);
                    }
                    Err(_) => self.fail_load(tel),
                }
            }
            AudioCmd::PreloadNext { path, duration_secs, same_album, loudness_db } => {
                self.preloaded = None;
                if let Some(active) = self.active.as_mut() {
                    active.hold_tail(false);
                }
                self.preloaded_loudness_db = if loudness_db.is_finite() { loudness_db } else { 0.0 };
                // A fade in flight loses its partner here: leaving it active would snap the old track back to full gain.
                self.crossfade.reset();
                let (tx, rx) = std::sync::mpsc::channel();
                let rate = self.device_rate;
                std::thread::spawn(move || {
                    let _ = tx.send(DecodedStream::open(&path, rate).ok());
                });
                self.pending_preload = Some(rx);
                self.preloaded_duration = if duration_secs.is_finite() { duration_secs.max(0.0) } else { 0.0 };
                self.preloaded_same_album = same_album;
            }
            AudioCmd::ClearPreload => {
                self.preloaded = None;
                if let Some(active) = self.active.as_mut() {
                    active.hold_tail(false);
                }
                self.pending_preload = None;
                self.preloaded_duration = 0.0;
                self.preloaded_same_album = false;
                self.crossfade.reset();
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
                    self.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
                    self.dsp.reset_stream_state();
                    self.au.reset();
                    if let Some(ref mut direct) = self.direct_hal
                        && let Some(ref mut sdm) = direct.sdm
                    {
                        sdm.reset();
                    }
                    // A cancelled fade already read into the next track; rewind it so it starts from its first sample.
                    if self.crossfade.active
                        && let Some(ref mut next) = self.preloaded
                    {
                        next.seek(0.0);
                    }
                    self.crossfade.reset();
                    self.eof_pending = false;
                    dec.seek(sec);
                    tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                    tel.ended.store(false, Ordering::Relaxed);
                }
            }
            AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db, vol_mode, vol_pct } => {
                // A new preamp invalidates the old clip count, so the CLIP badge clears once the fix lands.
                let preamp_changed = self.dsp_cfg.preamp_db != cfg.preamp_db;
                (self.dsp_cfg, self.vol_mode, self.vol_pct, self.linear_vol) = (cfg.clone(), vol_mode, vol_pct, linear_vol);
                if let Some(ref dec) = self.active
                    && dec.is_dsd
                    && self.resolve_mode(true, dec.src_rate) != StreamMode::BitPerfectDoP
                    && self.direct_hal.as_ref().is_some_and(|h| h.is_dop && h.sdm.is_none())
                {
                    self.fall_back_to_shared(tel);
                }
                self.dsp.set_loudness_gain_db(loudness_db);
                self.dsp.update_config(&cfg, linear_vol);
                if preamp_changed {
                    self.dsp.clipped_samples = 0;
                }
            }
            AudioCmd::LoadIr { path } => {
                let rate = self.device_rate;
                if tel.playing.load(Ordering::Relaxed) {
                    // Decoding + resampling the IR (possibly off a NAS) here would starve the output ring.
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let ir = load_ir_channels(&path, rate);
                        let _ = tx.send((path, rate, ir));
                    });
                    self.pending_ir = Some(rx);
                } else if let Some(ir) = load_ir_channels(&path, rate) {
                    self.pending_ir = None;
                    self.apply_ir(path, ir, tel);
                }
            }
            AudioCmd::ClearIr => {
                self.pending_ir = None;
                self.dsp.clear_impulse_response();
                self.ir_path = None;
                tel.convolver_active.store(false, Ordering::Release);
            }
            AudioCmd::ConfigureHal => {
                self.crossfade.reset();
                self.fall_back_to_shared(tel);
            }
            AudioCmd::SetAuChain { entries } => {
                self.au.set_chain(entries, self.device_rate);
                tel.au_active.store(self.au.is_active(), Ordering::Release);
                // Bit-perfect DoP cannot carry processed audio; fall back to the PCM path.
                if self.au.is_active() && self.direct_hal.as_ref().is_some_and(|h| h.is_dop && h.sdm.is_none()) {
                    self.fall_back_to_shared(tel);
                }
            }
            AudioCmd::SwapOutput { .. } => {}
        }
    }
}
