//! Worker-side Audio Unit rack: renders the chain in place, block by block.

use orbis_audio_mac::{AU_MAX_FRAMES, AuInstance, AuRender};
use std::sync::Arc;

/// One chain position as the engine hands it to the worker.
pub enum RackEntry {
    /// Freshly loaded and already configured at the engine's rate.
    New(AuRender, bool),
    /// Already live in the worker: keep its configured render state.
    Reuse(Arc<AuInstance>, bool),
}

struct Slot {
    render: AuRender,
    bypass: bool,
    ok: bool,
}

pub struct AuRack {
    slots: Vec<Slot>,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Default for AuRack {
    fn default() -> Self {
        Self { slots: Vec::new(), l: vec![0.0; AU_MAX_FRAMES], r: vec![0.0; AU_MAX_FRAMES] }
    }
}

impl AuRack {
    /// True when audio actually passes through a plugin.
    pub fn is_active(&self) -> bool {
        self.slots.iter().any(|s| s.ok && !s.bypass)
    }

    /// Swaps in a new chain. Reused instances keep their render state; anything not running at
    /// `rate` is reconfigured. Dropped slots release their instance here.
    pub fn set_chain(&mut self, entries: Vec<RackEntry>, rate: u32) {
        let mut old = std::mem::take(&mut self.slots);
        for entry in entries {
            let (render, bypass) = match entry {
                RackEntry::New(render, bypass) => (render, bypass),
                RackEntry::Reuse(inst, bypass) => match old.iter().position(|s| Arc::ptr_eq(&s.render.inst, &inst)) {
                    Some(i) => (old.swap_remove(i).render, bypass),
                    None => (AuRender::new(inst), bypass),
                },
            };
            let mut slot = Slot { render, bypass, ok: true };
            if slot.render.rate() != rate {
                slot.ok = slot.render.configure(rate).is_ok();
            }
            self.slots.push(slot);
        }
    }

    pub fn set_rate(&mut self, rate: u32) {
        for s in &mut self.slots {
            if s.render.rate() != rate {
                s.ok = s.render.configure(rate).is_ok();
            }
        }
    }

    pub fn reset(&mut self) {
        for s in &mut self.slots {
            s.render.reset();
        }
    }

    /// Runs the chain over interleaved stereo in place.
    pub fn process(&mut self, interleaved: &mut [f32]) {
        if !self.is_active() {
            return;
        }
        for chunk in interleaved.chunks_mut(AU_MAX_FRAMES * 2) {
            let n = chunk.len() / 2;
            for (i, f) in chunk.as_chunks::<2>().0.iter().enumerate() {
                (self.l[i], self.r[i]) = (f[0], f[1]);
            }
            for s in self.slots.iter_mut().filter(|s| s.ok && !s.bypass) {
                s.render.render(&mut self.l[..n], &mut self.r[..n]);
            }
            for (i, f) in chunk.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                (f[0], f[1]) = (self.l[i], self.r[i]);
            }
        }
    }
}
