//! Engine-side Audio Unit chain: loads plugins off-thread, keeps them live across edits, and
//! captures their state for persistence.

use crate::au_rack::RackEntry;
use crate::worker_helpers::AudioCmd;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use orbis_audio_mac::{AuInstance, AuRender};
use orbis_types::{AuChainConfig, AuPluginInfo, AuSlotStatus};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Inner {
    chain: AuChainConfig,
    live: Vec<(u64, Arc<AuInstance>)>,
    status: Vec<AuSlotStatus>,
}

#[derive(Clone, Default)]
pub struct AuChainManager {
    inner: Arc<Mutex<Inner>>,
    generation: Arc<AtomicU64>,
}

impl AuChainManager {
    pub fn list_plugins() -> Vec<AuPluginInfo> {
        orbis_audio_mac::list_au_effects()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Applies `chain` on a loader thread and returns at once. The lock is never held while a
    /// plugin loads: an out-of-process AUv3 may wait on the main thread, which may itself be
    /// waiting on `capture`.
    pub fn set_chain(&self, chain: AuChainConfig, rate: u32, tx: Option<Sender<AudioCmd>>) {
        let chain = chain.sanitized();
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        {
            let mut g = self.lock();
            g.chain = chain.clone();
        }
        let me = self.clone();
        let spawned = std::thread::Builder::new().name("orbis-au-load".into()).spawn(move || me.load(chain, rate, generation, tx));
        if spawned.is_err() {
            self.lock().status = Vec::new();
        }
    }

    fn load(&self, chain: AuChainConfig, rate: u32, generation: u64, tx: Option<Sender<AudioCmd>>) {
        let mut old_live = self.lock().live.clone();
        let (mut live, mut status, mut entries) = (Vec::new(), Vec::new(), Vec::new());
        for slot in &chain.slots {
            let mut st = AuSlotStatus { slot_id: slot.slot_id, ..Default::default() };
            if let Some(pos) = old_live.iter().position(|(id, inst)| *id == slot.slot_id && inst.id == slot.plugin) {
                let (_, inst) = old_live.swap_remove(pos);
                st.loaded = true;
                st.latency_ms = inst.latency_secs() * 1e3;
                live.push((slot.slot_id, inst.clone()));
                entries.push(RackEntry::Reuse(inst.clone(), slot.bypass));
                status.push(st);
                continue;
            }
            match AuInstance::new(slot.plugin, &slot.name) {
                Ok(inst) => {
                    if let Some(bytes) = slot.state_b64.as_deref().and_then(|s| B64.decode(s).ok())
                        && let Err(e) = inst.set_state(&bytes)
                    {
                        st.error = Some(e.to_string());
                    }
                    let mut render = AuRender::new(inst.clone());
                    match render.configure(rate) {
                        Ok(()) => {
                            st.loaded = true;
                            st.latency_ms = inst.latency_secs() * 1e3;
                            live.push((slot.slot_id, inst));
                            entries.push(RackEntry::New(render, slot.bypass));
                        }
                        Err(e) => st.error = Some(e.to_string()),
                    }
                }
                Err(e) => st.error = Some(e.to_string()),
            }
            status.push(st);
        }
        let mut g = self.lock();
        if self.generation.load(Ordering::Acquire) != generation {
            return;
        } // a newer edit won
        g.live = live;
        g.status = status;
        // Send while still holding the lock so the worker receives chains in commit order: a stale
        // chain arriving after a newer one would swap out a render whose buffer a plugin still uses.
        if let Some(tx) = tx {
            let _ = tx.send(AudioCmd::SetAuChain { entries: if chain.enabled { entries } else { Vec::new() } });
        }
    }

    /// The chain and slot status; with `with_state`, every live plugin's current parameters are
    /// written into `state_b64`. A slot whose saved state failed to restore keeps its saved
    /// string: the plugin is running on defaults, and saving those would erase the user's preset.
    pub fn capture(&self, with_state: bool) -> (AuChainConfig, Vec<AuSlotStatus>) {
        let g = self.lock();
        let mut chain = g.chain.clone();
        if !with_state {
            return (chain, g.status.clone());
        }
        for slot in &mut chain.slots {
            let restore_failed = g.status.iter().any(|st| st.slot_id == slot.slot_id && st.error.is_some());
            if !restore_failed
                && let Some((_, inst)) = g.live.iter().find(|(id, _)| *id == slot.slot_id)
                && let Some(bytes) = inst.state()
            {
                slot.state_b64 = Some(B64.encode(bytes));
            }
        }
        (chain, g.status.clone())
    }

    pub fn open_editor(&self, slot_id: u64) -> bool {
        let inst = self.lock().live.iter().find(|(id, _)| *id == slot_id).map(|(_, i)| i.clone());
        inst.map(orbis_audio_mac::open_au_editor).is_some()
    }

    /// Names and total latency (ms) of plugins audio passes through, for the ledger.
    pub fn active_summary(&self) -> Option<(Vec<String>, f64)> {
        let g = self.lock();
        if !g.chain.enabled {
            return None;
        }
        let mut names = Vec::new();
        let mut latency = 0.0;
        for slot in g.chain.slots.iter().filter(|s| !s.bypass) {
            if let Some(st) = g.status.iter().find(|st| st.slot_id == slot.slot_id && st.loaded) {
                names.push(slot.name.clone());
                latency += st.latency_ms;
            }
        }
        (!names.is_empty()).then_some((names, latency))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::au_rack::AuRack;
    use orbis_types::{AuPluginId, AuSlotConfig};
    use std::sync::mpsc;
    use std::time::Duration;

    const fn code(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    const LOWPASS: AuPluginId = AuPluginId { kind: code(b"aufx"), subtype: code(b"lpas"), manufacturer: code(b"appl") };

    fn chain(enabled: bool, bypass: bool) -> AuChainConfig {
        AuChainConfig { enabled, slots: vec![AuSlotConfig { slot_id: 1, plugin: LOWPASS, name: "AULowpass".into(), bypass, ..Default::default() }] }
    }

    fn receive(rx: &mpsc::Receiver<AudioCmd>) -> Vec<RackEntry> {
        match rx.recv_timeout(Duration::from_secs(10)).expect("loader reply") {
            AudioCmd::SetAuChain { entries } => entries,
            _ => panic!("unexpected command"),
        }
    }

    fn treble_rms(rack: &mut AuRack) -> f32 {
        let mut acc = 0.0;
        for block in 0..30 {
            let mut buf: Vec<f32> =
                (0..1_024).map(|i| 0.5 * (2.0 * std::f32::consts::PI * 18_000.0 * ((block * 512 + i / 2) as f32) / 48_000.0).sin()).collect();
            rack.process(&mut buf);
            if block >= 15 {
                acc += buf.iter().map(|v| v * v).sum::<f32>() / buf.len() as f32;
            }
        }
        (acc / 15.0).sqrt()
    }

    #[test]
    fn chain_loads_filters_bypasses_reuses_and_captures_state() {
        let mgr = AuChainManager::default();
        let (tx, rx) = mpsc::channel();
        let mut rack = AuRack::default();

        mgr.set_chain(chain(true, false), 48_000, Some(tx.clone()));
        let entries = receive(&rx);
        assert!(matches!(entries.as_slice(), [RackEntry::New(..)]));
        rack.set_chain(entries, 48_000);
        assert!(rack.is_active());
        let filtered = treble_rms(&mut rack);
        assert!(filtered < 0.05, "18 kHz through AULowpass: {filtered}");

        // Editing the chain keeps the live instance instead of reloading it.
        mgr.set_chain(chain(true, true), 48_000, Some(tx));
        let entries = receive(&rx);
        assert!(matches!(entries.as_slice(), [RackEntry::Reuse(_, true)]));
        rack.set_chain(entries, 48_000);
        assert!(!rack.is_active());
        let passed = treble_rms(&mut rack);
        assert!(passed > 0.3, "bypassed chain must pass audio untouched: {passed}");

        let (captured, status) = mgr.capture(true);
        assert!(captured.slots[0].state_b64.as_deref().is_some_and(|s| !s.is_empty()));
        assert!(status[0].loaded && status[0].error.is_none());
        assert_eq!(mgr.active_summary(), None, "a bypassed chain contributes nothing to the ledger");
    }

    #[test]
    fn a_preset_that_fails_to_restore_is_never_overwritten_by_defaults() {
        let mgr = AuChainManager::default();
        let (tx, rx) = mpsc::channel();
        let mut c = chain(true, false);
        let saved = B64.encode(b"preset from an older plugin version");
        c.slots[0].state_b64 = Some(saved.clone());
        mgr.set_chain(c, 48_000, Some(tx));
        assert_eq!(receive(&rx).len(), 1, "the plugin still runs, on defaults");
        let (captured, status) = mgr.capture(true);
        assert!(status[0].loaded && status[0].error.is_some());
        assert_eq!(captured.slots[0].state_b64.as_deref(), Some(saved.as_str()));
    }

    #[test]
    fn missing_plugin_reports_an_error_instead_of_failing_the_chain() {
        let mgr = AuChainManager::default();
        let (tx, rx) = mpsc::channel();
        let mut bogus = chain(true, false);
        bogus.slots[0].plugin.subtype = code(b"zzzz");
        mgr.set_chain(bogus, 48_000, Some(tx));
        assert!(receive(&rx).is_empty());
        let (_, status) = mgr.capture(false);
        assert!(!status[0].loaded && status[0].error.is_some());
    }
}
