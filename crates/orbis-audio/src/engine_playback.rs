use crate::AudioEngine;
use crate::au_chain::AuChainManager;
use crate::ledger::build_fidelity_ledger;
use crate::worker::AudioCmd;
use orbis_audio_mac::{NowPlayingMetadata, update_now_playing};
use orbis_dsp::MeterTap;
use orbis_types::{DspConfig, FidelityLedger, MeterTapSnapshot, Track, VolumeMode};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

impl AudioEngine {
    pub fn load(&self, path: PathBuf, start_sec: f64, duration_secs: f64, autoplay: bool) {
        self.telemetry.load_failed.store(false, Ordering::Relaxed);
        self.telemetry.ended.store(false, Ordering::Relaxed);
        // A swap that happened just before this load is stale: the poll must not move the slot for it.
        self.telemetry.gapless_advanced.store(false, Ordering::Release);
        self.send_cmd(AudioCmd::Load { path, start_sec, duration_secs, autoplay });
    }
    /// `loudness_db` is the normalisation gain the next track takes over at the swap (the one `update_dsp_full` sets for the playing track).
    pub fn preload_next(&self, path: PathBuf, duration_secs: f64, same_album: bool, loudness_db: f64) {
        self.send_cmd(AudioCmd::PreloadNext { path, duration_secs, same_album, loudness_db });
    }
    pub fn clear_preload(&self) {
        self.send_cmd(AudioCmd::ClearPreload);
    }
    pub fn load_ir(&self, path: PathBuf) {
        self.send_cmd(AudioCmd::LoadIr { path });
    }
    pub fn clear_ir(&self) {
        self.send_cmd(AudioCmd::ClearIr);
    }
    pub fn list_au_plugins(&self) -> Vec<orbis_types::AuPluginInfo> {
        AuChainManager::list_plugins()
    }
    pub fn set_au_chain(&self, chain: orbis_types::AuChainConfig) {
        self.au.set_chain(chain, self.live_device_rate(), self.tx.clone());
    }
    pub fn capture_au_chain(&self, with_state: bool) -> (orbis_types::AuChainConfig, Vec<orbis_types::AuSlotStatus>) {
        self.au.capture(with_state)
    }
    pub fn open_au_editor(&self, slot_id: u64) -> bool {
        self.au.open_editor(slot_id)
    }
    pub fn set_playing(&self, playing: bool) {
        if !playing {
            self.telemetry.playing.store(false, Ordering::Relaxed);
        }
        self.send_cmd(AudioCmd::SetPlaying(playing));
    }
    pub fn seek(&self, seconds: f64) {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        self.telemetry.elapsed_bits.store(safe.to_bits(), Ordering::Relaxed);
        self.send_cmd(AudioCmd::Seek(safe));
    }
    pub fn update_dsp(&self, cfg: DspConfig, linear_vol: f64) {
        let vol_pct = (linear_vol.clamp(0.0, 1.0) * 100.0).round() as u8;
        self.send_cmd(AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db: 0.0, vol_mode: VolumeMode::Dsp64Bit, vol_pct });
    }
    pub fn update_dsp_full(&self, cfg: DspConfig, linear_vol: f64, loudness_db: f64, vol_mode: VolumeMode, vol_pct: u8) {
        self.send_cmd(AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db, vol_mode, vol_pct });
    }
    pub fn update_now_playing(&self, track: &Track, elapsed: f64, playing: bool) {
        update_now_playing(&NowPlayingMetadata {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration_secs: track.duration,
            elapsed_secs: elapsed,
            playing,
        });
    }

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
        self.telemetry.gapless_advanced.swap(false, Ordering::AcqRel)
    }
    pub fn take_load_failed(&self) -> bool {
        self.telemetry.load_failed.swap(false, Ordering::Relaxed)
    }
    /// `(file, error)` of the track that just ended because it could not be read to its end, once.
    pub fn take_read_failed(&self) -> Option<(PathBuf, String)> {
        self.telemetry.read_failed.lock().ok().and_then(|mut slot| slot.take())
    }
    pub fn elapsed(&self) -> f64 {
        f64::from_bits(self.telemetry.elapsed_bits.load(Ordering::Relaxed))
    }
    pub fn headroom_x(&self) -> f32 {
        f32::from_bits(self.telemetry.headroom_bits.load(Ordering::Relaxed))
    }
    pub fn peaks(&self) -> [f32; 2] {
        [f32::from_bits(self.telemetry.peak_l_bits.load(Ordering::Relaxed)), f32::from_bits(self.telemetry.peak_r_bits.load(Ordering::Relaxed))]
    }

    pub fn build_ledger(&self, track: &Track, dsp: &DspConfig, vol_mode: VolumeMode, vol: u8) -> FidelityLedger {
        let guard = self.hal_state.read().ok();
        let direct = self.telemetry.hal_direct_active.load(Ordering::Acquire);
        let sdm = self.telemetry.sdm_active.load(Ordering::Acquire);
        let au_live = self.telemetry.au_active.load(Ordering::Acquire);
        let conv = self.telemetry.convolver_active.load(Ordering::Acquire) || au_live;
        let mut ledger = build_fidelity_ledger(
            guard.as_deref(),
            direct,
            sdm,
            conv,
            &self.device_name,
            self.live_device_rate(),
            self.headroom_x(),
            self.telemetry.clipped_samples.load(Ordering::Relaxed),
            track,
            dsp,
            vol_mode,
            vol,
        );
        if au_live && let Some((names, latency_ms)) = self.au.active_summary() {
            let at = ledger.stages.iter().position(|s| s.title.starts_with("64-Bit Matrix DSP")).map_or(ledger.stages.len(), |i| i + 1);
            ledger.stages.insert(
                at,
                orbis_types::ChainStage {
                    icon: "audio-lines".into(),
                    title: "Audio Unit Chain".into(),
                    detail: format!("{} · {:.1} ms latency · 32-bit float", names.join(" → "), latency_ms),
                    tier: orbis_types::IntegrityTier::StudioDsp64,
                },
            );
        }
        ledger
    }
}
