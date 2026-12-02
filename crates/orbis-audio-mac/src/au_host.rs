//! Audio Unit effect hosting (AUv2, and AUv3 through the system v2 bridge): scan, instantiate,
//! stereo f32 render, `ClassInfo` state, latency. Editor windows live in `au_editor`.
//!
//! Threading: an [`AuInstance`] only owns the plugin handle and is shared (`Arc`) between the
//! engine, the render worker and the editor. Render buffers belong to [`AuRender`], which only the
//! worker thread owns, so the render callback never races anything.

#[cfg(target_os = "macos")]
pub use imp::*;
#[cfg(not(target_os = "macos"))]
pub use stub::*;

/// Largest block handed to a plugin in one render call.
pub const AU_MAX_FRAMES: usize = 4_096;

#[cfg(target_os = "macos")]
mod imp {
    use super::AU_MAX_FRAMES;
    use orbis_types::{AuPluginId, AuPluginInfo};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::Arc;

    type OSStatus = i32;
    pub(crate) type AudioUnit = *mut c_void;
    type AudioComponent = *mut c_void;
    type CFTypeRef = *const c_void;

    const AUFX: u32 = u32::from_be_bytes(*b"aufx");
    const AUMF: u32 = u32::from_be_bytes(*b"aumf");
    const PROP_CLASS_INFO: u32 = 0;
    const PROP_STREAM_FORMAT: u32 = 8;
    const PROP_LATENCY: u32 = 12;
    const PROP_MAX_FRAMES: u32 = 14;
    const PROP_RENDER_CALLBACK: u32 = 23;
    const SCOPE_GLOBAL: u32 = 0;
    const SCOPE_INPUT: u32 = 1;
    const SCOPE_OUTPUT: u32 = 2;
    const LPCM: u32 = u32::from_be_bytes(*b"lpcm");
    /// Float | Packed | NonInterleaved.
    const F32_NONINTERLEAVED: u32 = 1 | 8 | 32;
    const CF_UTF8: u32 = 0x0800_0100;
    const CF_PLIST_BINARY: isize = 200;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct ComponentDesc {
        kind: u32,
        subtype: u32,
        manufacturer: u32,
        flags: u32,
        flags_mask: u32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Asbd {
        rate: f64,
        format: u32,
        flags: u32,
        bytes_per_packet: u32,
        frames_per_packet: u32,
        bytes_per_frame: u32,
        channels: u32,
        bits: u32,
        reserved: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioBuffer {
        channels: u32,
        bytes: u32,
        data: *mut c_void,
    }

    /// `AudioBufferList` with room for two buffers (one per channel, non-interleaved).
    #[repr(C)]
    struct StereoBufferList {
        count: u32,
        buffers: [AudioBuffer; 2],
    }

    #[repr(C)]
    #[derive(Default)]
    struct SmpteTime {
        subframes: i16,
        divisor: i16,
        counter: u32,
        kind: u32,
        flags: u32,
        hours: i16,
        minutes: i16,
        seconds: i16,
        frames: i16,
    }

    #[repr(C)]
    #[derive(Default)]
    struct AudioTimeStamp {
        sample_time: f64,
        host_time: u64,
        rate_scalar: f64,
        word_clock: u64,
        smpte: SmpteTime,
        flags: u32,
        reserved: u32,
    }

    type RenderProc = extern "C" fn(*mut c_void, *mut u32, *const AudioTimeStamp, u32, u32, *mut StereoBufferList) -> OSStatus;

    #[repr(C)]
    struct RenderCallback {
        proc_: RenderProc,
        ref_con: *mut c_void,
    }

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn AudioComponentFindNext(after: AudioComponent, desc: *const ComponentDesc) -> AudioComponent;
        fn AudioComponentCopyName(c: AudioComponent, out: *mut CFTypeRef) -> OSStatus;
        fn AudioComponentGetDescription(c: AudioComponent, out: *mut ComponentDesc) -> OSStatus;
        fn AudioComponentInstanceNew(c: AudioComponent, out: *mut AudioUnit) -> OSStatus;
        pub(crate) fn AudioComponentInstanceDispose(u: AudioUnit) -> OSStatus;
        fn AudioUnitInitialize(u: AudioUnit) -> OSStatus;
        fn AudioUnitUninitialize(u: AudioUnit) -> OSStatus;
        fn AudioUnitSetProperty(u: AudioUnit, id: u32, scope: u32, elem: u32, data: *const c_void, size: u32) -> OSStatus;
        fn AudioUnitGetProperty(u: AudioUnit, id: u32, scope: u32, elem: u32, data: *mut c_void, size: *mut u32) -> OSStatus;
        fn AudioUnitRender(u: AudioUnit, flags: *mut u32, ts: *const AudioTimeStamp, bus: u32, frames: u32, data: *mut StereoBufferList) -> OSStatus;
        fn AudioUnitReset(u: AudioUnit, scope: u32, elem: u32) -> OSStatus;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        pub(crate) fn CFRelease(cf: CFTypeRef);
        fn CFStringGetCString(s: *const c_void, buf: *mut u8, buf_size: isize, encoding: u32) -> u8;
        fn CFDataCreate(alloc: CFTypeRef, bytes: *const u8, len: isize) -> CFTypeRef;
        fn CFDataGetLength(d: CFTypeRef) -> isize;
        fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
        fn CFPropertyListCreateData(alloc: CFTypeRef, plist: CFTypeRef, format: isize, opts: usize, err: *mut CFTypeRef) -> CFTypeRef;
        fn CFPropertyListCreateWithData(alloc: CFTypeRef, data: CFTypeRef, opts: usize, format: *mut isize, err: *mut CFTypeRef) -> CFTypeRef;
    }

    /// Takes ownership of a CF string (+1) and converts it.
    unsafe fn take_cf_string(s: CFTypeRef) -> String {
        if s.is_null() {
            return String::new();
        }
        let mut buf = [0_u8; 512];
        // SAFETY: `s` is a live CFString; the buffer length is passed.
        let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, CF_UTF8) } != 0;
        unsafe { CFRelease(s) };
        if !ok {
            return String::new();
        }
        std::ffi::CStr::from_bytes_until_nul(&buf).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn find_component(id: AuPluginId) -> AudioComponent {
        let desc = ComponentDesc { kind: id.kind, subtype: id.subtype, manufacturer: id.manufacturer, ..Default::default() };
        // SAFETY: plain registry lookup with a valid description.
        unsafe { AudioComponentFindNext(null_mut(), &desc) }
    }

    /// Every installed effect (`aufx`) and music effect (`aumf`), sorted by maker then name.
    pub fn list_effects() -> Vec<AuPluginInfo> {
        let mut out = Vec::new();
        for kind in [AUFX, AUMF] {
            let desc = ComponentDesc { kind, ..Default::default() };
            let mut comp: AudioComponent = null_mut();
            loop {
                // SAFETY: iterating the component registry; every out-pointer is a valid local.
                unsafe {
                    comp = AudioComponentFindNext(comp, &desc);
                    if comp.is_null() {
                        break;
                    }
                    let mut d = ComponentDesc::default();
                    if AudioComponentGetDescription(comp, &mut d) != 0 {
                        continue;
                    }
                    let mut name_ref: CFTypeRef = null();
                    let full = if AudioComponentCopyName(comp, &mut name_ref) == 0 { take_cf_string(name_ref) } else { String::new() };
                    let (manufacturer, name) = split_component_name(&full, d.manufacturer);
                    out.push(AuPluginInfo { id: AuPluginId { kind: d.kind, subtype: d.subtype, manufacturer: d.manufacturer }, name, manufacturer });
                }
            }
        }
        out.sort_by_cached_key(|p| (p.manufacturer.to_lowercase(), p.name.to_lowercase()));
        out.dedup_by(|a, b| a.id == b.id);
        out
    }

    /// Component names read `"Maker: Plugin"`; fall back to the manufacturer code.
    pub(crate) fn split_component_name(full: &str, manufacturer: u32) -> (String, String) {
        match full.split_once(": ") {
            Some((m, n)) => (m.trim().to_string(), n.trim().to_string()),
            None => (AuPluginId::fourcc(manufacturer), full.trim().to_string()),
        }
    }

    /// A live plugin. Property calls are thread-safe per the AU contract; render state is not here.
    pub struct AuInstance {
        pub(crate) unit: AudioUnit,
        pub id: AuPluginId,
        pub name: String,
    }

    // SAFETY: the handle is only used through AudioUnit property/render calls, which the AU API
    // allows from any thread; render buffers live in the worker-owned `AuRender`.
    unsafe impl Send for AuInstance {}
    unsafe impl Sync for AuInstance {}

    impl AuInstance {
        /// Instantiates synchronously. Call off the main thread: an out-of-process AUv3 may need
        /// the main run loop to finish loading.
        pub fn new(id: AuPluginId, name: &str) -> Result<Arc<Self>, String> {
            let comp = find_component(id);
            if comp.is_null() {
                return Err("plugin is not installed".into());
            }
            let mut unit: AudioUnit = null_mut();
            // SAFETY: `comp` came from the registry; `unit` is a valid out-pointer.
            let st = unsafe { AudioComponentInstanceNew(comp, &mut unit) };
            if st != 0 || unit.is_null() {
                return Err(format!("could not load plugin (OSStatus {st})"));
            }
            Ok(Arc::new(Self { unit, id, name: name.to_string() }))
        }

        /// Plugin latency in seconds (0 when it does not report one).
        pub fn latency_secs(&self) -> f64 {
            let mut v = 0.0_f64;
            let mut size = size_of::<f64>() as u32;
            // SAFETY: f64-sized out-buffer for kAudioUnitProperty_Latency.
            let st = unsafe { AudioUnitGetProperty(self.unit, PROP_LATENCY, SCOPE_GLOBAL, 0, (&raw mut v).cast(), &mut size) };
            if st == 0 && v.is_finite() { v.max(0.0) } else { 0.0 }
        }

        /// Full parameter state (`ClassInfo` as a binary plist).
        pub fn state(&self) -> Option<Vec<u8>> {
            let mut plist: CFTypeRef = null();
            let mut size = size_of::<CFTypeRef>() as u32;
            // SAFETY: ClassInfo returns a +1 CFPropertyList we release below.
            unsafe {
                if AudioUnitGetProperty(self.unit, PROP_CLASS_INFO, SCOPE_GLOBAL, 0, (&raw mut plist).cast(), &mut size) != 0 || plist.is_null() {
                    return None;
                }
                let data = CFPropertyListCreateData(null(), plist, CF_PLIST_BINARY, 0, null_mut());
                CFRelease(plist);
                if data.is_null() {
                    return None;
                }
                let bytes = std::slice::from_raw_parts(CFDataGetBytePtr(data), CFDataGetLength(data).max(0) as usize).to_vec();
                CFRelease(data);
                Some(bytes)
            }
        }

        pub fn set_state(&self, bytes: &[u8]) -> Result<(), String> {
            // SAFETY: CFData/CFPropertyList are created and released here; ClassInfo copies the plist.
            unsafe {
                let data = CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize);
                if data.is_null() {
                    return Err("out of memory".into());
                }
                let plist = CFPropertyListCreateWithData(null(), data, 0, null_mut(), null_mut());
                CFRelease(data);
                if plist.is_null() {
                    return Err("saved state is not a property list".into());
                }
                let st = AudioUnitSetProperty(self.unit, PROP_CLASS_INFO, SCOPE_GLOBAL, 0, (&raw const plist).cast(), size_of::<CFTypeRef>() as u32);
                CFRelease(plist);
                if st == 0 { Ok(()) } else { Err(format!("plugin rejected saved state (OSStatus {st})")) }
            }
        }
    }

    impl Drop for AuInstance {
        fn drop(&mut self) {
            crate::au_editor::dispose_unit(self.unit);
        }
    }

    /// Worker-side render state for one instance. Owns the input buffers the render callback reads.
    pub struct AuRender {
        pub inst: Arc<AuInstance>,
        io: Box<RenderIo>,
        rate: u32,
        sample_time: f64,
    }

    struct RenderIo {
        input: [Vec<f32>; 2],
        frames: usize,
    }

    extern "C" fn render_input(
        ref_con: *mut c_void,
        _flags: *mut u32,
        _ts: *const AudioTimeStamp,
        _bus: u32,
        frames: u32,
        data: *mut StereoBufferList,
    ) -> OSStatus {
        // SAFETY: `ref_con` is the worker-owned `RenderIo` set in `configure`; the AU calls this
        // synchronously from inside `AudioUnitRender` on that same worker thread.
        let (io, list) = unsafe { (&mut *ref_con.cast::<RenderIo>(), &mut *data) };
        let n = (frames as usize).min(io.frames);
        for (ch, buf) in list.buffers.iter_mut().take(list.count.min(2) as usize).enumerate() {
            if buf.data.is_null() {
                buf.data = io.input[ch].as_mut_ptr().cast();
            } else {
                // SAFETY: the AU supplied a buffer of at least `frames` f32 samples.
                unsafe { std::ptr::copy_nonoverlapping(io.input[ch].as_ptr(), buf.data.cast::<f32>(), n) };
            }
            buf.bytes = (n * 4) as u32;
        }
        0
    }

    impl AuRender {
        pub fn new(inst: Arc<AuInstance>) -> Self {
            Self { inst, io: Box::new(RenderIo { input: [vec![0.0; AU_MAX_FRAMES], vec![0.0; AU_MAX_FRAMES]], frames: 0 }), rate: 0, sample_time: 0.0 }
        }

        pub fn rate(&self) -> u32 {
            self.rate
        }

        /// (Re)initialises the plugin for stereo f32 at `rate`. Errors name the failing step.
        pub fn configure(&mut self, rate: u32) -> Result<(), String> {
            let u = self.inst.unit;
            let asbd = Asbd {
                rate: f64::from(rate),
                format: LPCM,
                flags: F32_NONINTERLEAVED,
                bytes_per_packet: 4,
                frames_per_packet: 1,
                bytes_per_frame: 4,
                channels: 2,
                bits: 32,
                reserved: 0,
            };
            let max = AU_MAX_FRAMES as u32;
            let cb = RenderCallback { proc_: render_input, ref_con: (&raw mut *self.io).cast() };
            // SAFETY: every property payload points at a correctly sized local that outlives the call.
            unsafe {
                let _ = AudioUnitUninitialize(u);
                let _ = AudioUnitSetProperty(u, PROP_MAX_FRAMES, SCOPE_GLOBAL, 0, (&raw const max).cast(), 4);
                for scope in [SCOPE_INPUT, SCOPE_OUTPUT] {
                    let st = AudioUnitSetProperty(u, PROP_STREAM_FORMAT, scope, 0, (&raw const asbd).cast(), size_of::<Asbd>() as u32);
                    if st != 0 {
                        return Err(format!("plugin does not accept stereo float audio (OSStatus {st})"));
                    }
                }
                let st = AudioUnitSetProperty(u, PROP_RENDER_CALLBACK, SCOPE_INPUT, 0, (&raw const cb).cast(), size_of::<RenderCallback>() as u32);
                if st != 0 {
                    return Err(format!("plugin refused audio input (OSStatus {st})"));
                }
                let st = AudioUnitInitialize(u);
                if st != 0 {
                    return Err(format!("plugin failed to initialise (OSStatus {st})"));
                }
            }
            self.rate = rate;
            self.sample_time = 0.0;
            Ok(())
        }

        /// Processes one block in place (`l.len() == r.len() <= AU_MAX_FRAMES`). On a render error
        /// the input passes through unchanged and `false` is returned.
        pub fn render(&mut self, l: &mut [f32], r: &mut [f32]) -> bool {
            let n = l.len().min(r.len()).min(AU_MAX_FRAMES);
            if n == 0 || self.rate == 0 {
                return true;
            }
            self.io.input[0][..n].copy_from_slice(&l[..n]);
            self.io.input[1][..n].copy_from_slice(&r[..n]);
            self.io.frames = n;
            let bytes = (n * 4) as u32;
            let mut list = StereoBufferList {
                count: 2,
                buffers: [AudioBuffer { channels: 1, bytes, data: l.as_mut_ptr().cast() }, AudioBuffer { channels: 1, bytes, data: r.as_mut_ptr().cast() }],
            };
            let ts = AudioTimeStamp { sample_time: self.sample_time, flags: 1, ..Default::default() };
            let mut flags = 0_u32;
            // SAFETY: the buffer list points at `n` writable samples per channel; the callback reads `io`.
            let st = unsafe { AudioUnitRender(self.inst.unit, &mut flags, &ts, 0, n as u32, &mut list) };
            self.sample_time += n as f64;
            if st != 0 {
                l[..n].copy_from_slice(&self.io.input[0][..n]);
                r[..n].copy_from_slice(&self.io.input[1][..n]);
                return false;
            }
            // A plugin may hand back its own buffers instead of filling ours.
            for (buf, dst) in list.buffers.iter().zip([l.as_mut_ptr(), r.as_mut_ptr()]) {
                if !buf.data.is_null() && buf.data.cast::<f32>() != dst {
                    // SAFETY: the AU returned `n` valid samples in its own buffer.
                    unsafe { std::ptr::copy_nonoverlapping(buf.data.cast::<f32>(), dst, n) };
                }
            }
            true
        }

        /// Clears tails and internal history (seek / new track).
        pub fn reset(&mut self) {
            // SAFETY: plain reset on a live instance.
            unsafe {
                let _ = AudioUnitReset(self.inst.unit, SCOPE_GLOBAL, 0);
            }
            self.sample_time = 0.0;
        }
    }
}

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
