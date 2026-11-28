use orbis_dsp::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE};
use rtrb::Consumer;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// One lock-free stereo frame for CoreAudio HAL Integer/DoP IOProc (`(generation, [L, R])`).
/// For `BitPerfectDoP`, words hold raw 24-bit DoP v1.1 values (`0x05`/`0xFA` MSB) shifted into 32-bit MSB.
pub type HalWordFrame = (u32, [i32; 2]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HalFormatKind {
    Int32,
    Int24Packed,
    Float32,
}

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
pub use mac::HalOutputStream;

#[cfg(not(target_os = "macos"))]
pub struct HalOutputStream {
    pub format_kind: HalFormatKind,
}

#[cfg(not(target_os = "macos"))]
impl HalOutputStream {
    pub fn open(
        _device_id: u32,
        _consumer: Consumer<HalWordFrame>,
        _active_gen: Arc<AtomicU32>,
        _playing: Arc<AtomicBool>,
        _dop_mode: bool,
    ) -> Result<Self, String> {
        Err("CoreAudio HAL stream is only available on macOS".into())
    }
}
