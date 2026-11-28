use super::*;

impl AudioEngine {
    pub fn meter_tap(&self) -> Arc<MeterTap> {
        Arc::clone(&self.meter_tap)
    }
    pub fn meter_snapshot(&self) -> MeterTapSnapshot {
        self.meter_tap.snapshot()
    }
    pub fn headroom_atomic(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.telemetry.headroom_bits)
    }
    pub fn is_playing(&self) -> bool {
        self.telemetry.playing.load(Ordering::Relaxed)
    }
    pub fn take_ended(&self) -> bool {
        self.telemetry.ended.swap(false, Ordering::Relaxed)
    }
    pub fn take_gapless_advanced(&self) -> bool {
        self.telemetry
            .gapless_advanced
            .swap(false, Ordering::AcqRel)
    }
    pub fn take_load_failed(&self) -> bool {
        self.telemetry.load_failed.swap(false, Ordering::Relaxed)
    }
    pub fn elapsed(&self) -> f64 {
        f64::from_bits(self.telemetry.elapsed_bits.load(Ordering::Relaxed))
    }
    pub fn headroom_x(&self) -> f32 {
        f32::from_bits(self.telemetry.headroom_bits.load(Ordering::Relaxed))
    }
    pub fn peaks(&self) -> [f32; 2] {
        [
            f32::from_bits(self.telemetry.peak_l_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.telemetry.peak_r_bits.load(Ordering::Relaxed)),
        ]
    }

    pub fn build_ledger(
        &self,
        track: &Track,
        dsp: &DspConfig,
        vol_mode: VolumeMode,
        vol: u8,
    ) -> FidelityLedger {
        let guard = self.hal_state.read().ok();
        build_fidelity_ledger(
            guard.as_deref(),
            &self.device_name,
            self.live_device_rate(),
            self.headroom_x(),
            self.telemetry.clipped_samples.load(Ordering::Relaxed),
            track,
            dsp,
            vol_mode,
            vol,
        )
    }
}
