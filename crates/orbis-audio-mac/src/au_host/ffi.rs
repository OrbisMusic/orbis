// Declares and calls AudioToolbox / CoreFoundation functions.
#![allow(unsafe_code)]

use orbis_types::AuPluginId;
use std::ffi::c_void;
use std::ptr::null_mut;

pub(super) type OSStatus = i32;
pub(crate) type AudioUnit = *mut c_void;
pub(super) type AudioComponent = *mut c_void;
pub(super) type CFTypeRef = *const c_void;

pub(super) const AUFX: u32 = u32::from_be_bytes(*b"aufx");
pub(super) const AUMF: u32 = u32::from_be_bytes(*b"aumf");
pub(super) const PROP_CLASS_INFO: u32 = 0;
pub(super) const PROP_STREAM_FORMAT: u32 = 8;
pub(super) const PROP_LATENCY: u32 = 12;
pub(super) const PROP_MAX_FRAMES: u32 = 14;
pub(super) const PROP_RENDER_CALLBACK: u32 = 23;
pub(super) const SCOPE_GLOBAL: u32 = 0;
pub(super) const SCOPE_INPUT: u32 = 1;
pub(super) const SCOPE_OUTPUT: u32 = 2;
pub(super) const LPCM: u32 = u32::from_be_bytes(*b"lpcm");
/// Float | Packed | NonInterleaved.
pub(super) const F32_NONINTERLEAVED: u32 = 1 | 8 | 32;
const CF_UTF8: u32 = 0x0800_0100;
pub(super) const CF_PLIST_BINARY: isize = 200;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct ComponentDesc {
    pub(super) kind: u32,
    pub(super) subtype: u32,
    pub(super) manufacturer: u32,
    pub(super) flags: u32,
    pub(super) flags_mask: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct Asbd {
    pub(super) rate: f64,
    pub(super) format: u32,
    pub(super) flags: u32,
    pub(super) bytes_per_packet: u32,
    pub(super) frames_per_packet: u32,
    pub(super) bytes_per_frame: u32,
    pub(super) channels: u32,
    pub(super) bits: u32,
    pub(super) reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct AudioBuffer {
    pub(super) channels: u32,
    pub(super) bytes: u32,
    pub(super) data: *mut c_void,
}

/// `AudioBufferList` with room for two buffers (one per channel, non-interleaved).
#[repr(C)]
pub(super) struct StereoBufferList {
    pub(super) count: u32,
    pub(super) buffers: [AudioBuffer; 2],
}

#[repr(C)]
#[derive(Default)]
pub(super) struct SmpteTime {
    pub(super) subframes: i16,
    pub(super) divisor: i16,
    pub(super) counter: u32,
    pub(super) kind: u32,
    pub(super) flags: u32,
    pub(super) hours: i16,
    pub(super) minutes: i16,
    pub(super) seconds: i16,
    pub(super) frames: i16,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct AudioTimeStamp {
    pub(super) sample_time: f64,
    pub(super) host_time: u64,
    pub(super) rate_scalar: f64,
    pub(super) word_clock: u64,
    pub(super) smpte: SmpteTime,
    pub(super) flags: u32,
    pub(super) reserved: u32,
}

pub(super) type RenderProc = extern "C" fn(*mut c_void, *mut u32, *const AudioTimeStamp, u32, u32, *mut StereoBufferList) -> OSStatus;

#[repr(C)]
pub(super) struct RenderCallback {
    pub(super) proc_: RenderProc,
    pub(super) ref_con: *mut c_void,
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    pub(super) fn AudioComponentFindNext(after: AudioComponent, desc: *const ComponentDesc) -> AudioComponent;
    pub(super) fn AudioComponentCopyName(c: AudioComponent, out: *mut CFTypeRef) -> OSStatus;
    pub(super) fn AudioComponentGetDescription(c: AudioComponent, out: *mut ComponentDesc) -> OSStatus;
    pub(super) fn AudioComponentInstanceNew(c: AudioComponent, out: *mut AudioUnit) -> OSStatus;
    pub(crate) fn AudioComponentInstanceDispose(u: AudioUnit) -> OSStatus;
    pub(super) fn AudioUnitInitialize(u: AudioUnit) -> OSStatus;
    pub(super) fn AudioUnitUninitialize(u: AudioUnit) -> OSStatus;
    pub(super) fn AudioUnitSetProperty(u: AudioUnit, id: u32, scope: u32, elem: u32, data: *const c_void, size: u32) -> OSStatus;
    pub(super) fn AudioUnitGetProperty(u: AudioUnit, id: u32, scope: u32, elem: u32, data: *mut c_void, size: *mut u32) -> OSStatus;
    pub(super) fn AudioUnitRender(u: AudioUnit, flags: *mut u32, ts: *const AudioTimeStamp, bus: u32, frames: u32, data: *mut StereoBufferList) -> OSStatus;
    pub(super) fn AudioUnitReset(u: AudioUnit, scope: u32, elem: u32) -> OSStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(crate) fn CFRelease(cf: CFTypeRef);
    fn CFStringGetCString(s: *const c_void, buf: *mut u8, buf_size: isize, encoding: u32) -> u8;
    pub(super) fn CFDataCreate(alloc: CFTypeRef, bytes: *const u8, len: isize) -> CFTypeRef;
    pub(super) fn CFDataGetLength(d: CFTypeRef) -> isize;
    pub(super) fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
    pub(super) fn CFPropertyListCreateData(alloc: CFTypeRef, plist: CFTypeRef, format: isize, opts: usize, err: *mut CFTypeRef) -> CFTypeRef;
    pub(super) fn CFPropertyListCreateWithData(alloc: CFTypeRef, data: CFTypeRef, opts: usize, format: *mut isize, err: *mut CFTypeRef) -> CFTypeRef;
}

/// Takes ownership of a CF string (+1) and converts it.
///
/// # Safety
/// `s` must be null or a live CFString the caller owns (+1); it is released here.
pub(super) unsafe fn take_cf_string(s: CFTypeRef) -> String {
    if s.is_null() {
        return String::new();
    }
    let mut buf = [0_u8; 512];
    // SAFETY: `s` is a live CFString; the buffer length is passed.
    let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, CF_UTF8) } != 0;
    // SAFETY: the caller handed over its +1 reference to the non-null `s`; released exactly once.
    unsafe { CFRelease(s) };
    if !ok {
        return String::new();
    }
    std::ffi::CStr::from_bytes_until_nul(&buf).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default()
}

pub(super) fn find_component(id: AuPluginId) -> AudioComponent {
    let desc = ComponentDesc { kind: id.kind, subtype: id.subtype, manufacturer: id.manufacturer, ..Default::default() };
    // SAFETY: plain registry lookup with a valid description.
    unsafe { AudioComponentFindNext(null_mut(), &desc) }
}

/// Component names read `"Maker: Plugin"`; fall back to the manufacturer code.
pub(super) fn split_component_name(full: &str, manufacturer: u32) -> (String, String) {
    match full.split_once(": ") {
        Some((m, n)) => (m.trim().to_string(), n.trim().to_string()),
        None => (AuPluginId::fourcc(manufacturer), full.trim().to_string()),
    }
}
