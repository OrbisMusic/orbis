//! Audio Unit effect hosting (AUv2, and AUv3 through the system v2 bridge): scan, instantiate,
//! stereo f32 render, `ClassInfo` state, latency. Editor windows live in `au_editor`.
//!
//! Threading: an [`AuInstance`] only owns the plugin handle and is shared (`Arc`) between the
//! engine, the render worker and the editor. Render buffers belong to [`AuRender`], which only the
//! worker thread owns, so the render callback never races anything.

/// Largest block handed to a plugin in one render call.
pub const AU_MAX_FRAMES: usize = 4_096;

#[cfg(target_os = "macos")]
mod ffi;
#[cfg(target_os = "macos")]
mod instance;
#[cfg(target_os = "macos")]
mod render;

#[cfg(target_os = "macos")]
pub(crate) use ffi::{AudioComponentInstanceDispose, AudioUnit, CFRelease};
#[cfg(target_os = "macos")]
pub use instance::{AuInstance, list_effects};
#[cfg(target_os = "macos")]
pub use render::AuRender;

#[cfg(not(target_os = "macos"))]
pub use stub::*;

#[cfg(not(target_os = "macos"))]
mod stub {
    use orbis_types::{AuPluginId, AuPluginInfo};
    use std::sync::Arc;

    pub fn list_effects() -> Vec<AuPluginInfo> {
        Vec::new()
    }

    pub struct AuInstance {
        pub id: AuPluginId,
        pub name: String,
    }
    impl AuInstance {
        pub fn new(_id: AuPluginId, _name: &str) -> Result<Arc<Self>, String> {
            Err("Audio Units need macOS".into())
        }
        pub fn latency_secs(&self) -> f64 {
            0.0
        }
        pub fn state(&self) -> Option<Vec<u8>> {
            None
        }
        pub fn set_state(&self, _b: &[u8]) -> Result<(), String> {
            Err("Audio Units need macOS".into())
        }
    }

    pub struct AuRender {
        pub inst: Arc<AuInstance>,
    }
    impl AuRender {
        pub fn new(inst: Arc<AuInstance>) -> Self {
            Self { inst }
        }
        pub fn rate(&self) -> u32 {
            0
        }
        pub fn configure(&mut self, _rate: u32) -> Result<(), String> {
            Err("Audio Units need macOS".into())
        }
        pub fn render(&mut self, _l: &mut [f32], _r: &mut [f32]) -> bool {
            true
        }
        pub fn reset(&mut self) {}
    }
}
