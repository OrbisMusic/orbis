//! Typed errors through the public API. Only queries CoreAudio and Apple's built-in Audio Units;
//! no device is opened (the HAL stream targets an object id that does not exist).
#![cfg(target_os = "macos")]

use orbis_audio_mac::{AuInstance, Error, HalOutputStream, HalWordFrame};
use orbis_types::AuPluginId;
use rtrb::RingBuffer;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32};

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
const LOWPASS: AuPluginId = AuPluginId { kind: code(b"aufx"), subtype: code(b"lpas"), manufacturer: code(b"appl") };

#[test]
fn unknown_plugin_is_not_installed() {
    let bogus = AuPluginId { kind: code(b"aufx"), subtype: code(b"zzzz"), manufacturer: code(b"zzzz") };
    let err = AuInstance::new(bogus, "nope").err().expect("must fail");
    assert!(matches!(err, Error::PluginNotInstalled), "{err}");
    assert_eq!(err.to_string(), "plugin is not installed");
}

#[test]
fn garbage_plugin_state_is_not_a_property_list() {
    let inst = AuInstance::new(LOWPASS, "AULowpass").expect("instantiate");
    let err = inst.set_state(b"not a plist").err().expect("must fail");
    assert!(matches!(err, Error::StateNotPropertyList), "{err}");
}

#[test]
fn hal_stream_on_a_missing_device_cannot_read_its_format() {
    let (_prod, consumer) = RingBuffer::<HalWordFrame>::new(16);
    let res = HalOutputStream::open(0x7FFF_FFF0, consumer, Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)), false);
    let err = res.err().expect("must fail");
    assert!(matches!(err, Error::StreamFormatUnreadable), "{err}");
}
