use serde::{Deserialize, Serialize};

/// Most slots a chain may hold; each plugin costs a render call per block.
pub const MAX_AU_SLOTS: usize = 8;

/// An Audio Unit's identity: the `AudioComponentDescription` type / subtype / manufacturer four-char codes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub struct AuPluginId {
    pub kind: u32,
    pub subtype: u32,
    pub manufacturer: u32,
}

impl AuPluginId {
    /// `aufx`-style rendering of a four-char code, for logs and the ledger.
    pub fn fourcc(code: u32) -> String {
        code.to_be_bytes().iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '?' }).collect()
    }
}

/// An installed effect plugin as the component registry reports it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuPluginInfo {
    pub id: AuPluginId,
    pub name: String,
    pub manufacturer: String,
}

/// One position in the chain. `slot_id` stays stable across edits so a live instance (and its
/// unsaved parameter state) survives reordering, bypassing and neighbours being added or removed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AuSlotConfig {
    pub slot_id: u64,
    pub plugin: AuPluginId,
    pub name: String,
    pub manufacturer: String,
    pub bypass: bool,
    /// Plugin `ClassInfo` (binary plist), base64; restores every parameter on load.
    pub state_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AuChainConfig {
    /// Master switch: off renders nothing through the chain but keeps instances and settings.
    pub enabled: bool,
    pub slots: Vec<AuSlotConfig>,
}

impl AuChainConfig {
    /// True when audio actually passes through at least one plugin.
    pub fn is_active(&self) -> bool {
        self.enabled && self.slots.iter().any(|s| !s.bypass)
    }

    pub fn sanitized(mut self) -> Self {
        let mut seen = Vec::with_capacity(self.slots.len().min(MAX_AU_SLOTS));
        self.slots.retain(|s| {
            if s.slot_id == 0 {
                return true;
            }
            if seen.contains(&s.slot_id) {
                false
            } else {
                seen.push(s.slot_id);
                true
            }
        });
        self.slots.truncate(MAX_AU_SLOTS);
        for s in &mut self.slots {
            s.name = s.name.chars().take(128).collect();
            s.manufacturer = s.manufacturer.chars().take(128).collect();
        }
        self
    }

    /// A slot id unused by this chain.
    pub fn fresh_slot_id(&self) -> u64 {
        let mut id = self.slots.iter().map(|s| s.slot_id).max().unwrap_or(0).wrapping_add(1).max(1);
        while self.slots.iter().any(|s| s.slot_id == id) {
            id = id.wrapping_add(1).max(1);
        }
        id
    }
}

/// Live load state of one slot, reported back by the engine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AuSlotStatus {
    pub slot_id: u64,
    pub loaded: bool,
    pub error: Option<String>,
    pub latency_ms: f64,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn fourcc_and_fresh_ids() {
        assert_eq!(AuPluginId::fourcc(0x6175_6678), "aufx");
        let chain = AuChainConfig { enabled: true, slots: vec![AuSlotConfig { slot_id: 7, ..Default::default() }] };
        assert_eq!(chain.fresh_slot_id(), 8);
        assert!(chain.is_active());
        assert!(!AuChainConfig { enabled: false, ..chain.clone() }.is_active());
    }

    #[test]
    fn chain_is_capped_and_legacy_json_loads() {
        let many = AuChainConfig { enabled: true, slots: vec![AuSlotConfig::default(); 20] }.sanitized();
        assert_eq!(many.slots.len(), MAX_AU_SLOTS);
        let c: AuChainConfig = serde_json::from_str(r#"{"slots":[{"slot_id":3}]}"#).unwrap();
        assert!(!c.enabled && c.slots[0].state_b64.is_none());
    }
}
