// Calls AudioToolbox / CoreFoundation to load plugins and move their state.
#![allow(unsafe_code)]

use super::ffi::{
    AUFX, AUMF, AudioComponent, AudioComponentCopyName, AudioComponentFindNext, AudioComponentGetDescription, AudioComponentInstanceNew, AudioUnit,
    AudioUnitGetProperty, AudioUnitSetProperty, CF_PLIST_BINARY, CFDataCreate, CFDataGetBytePtr, CFDataGetLength, CFPropertyListCreateData,
    CFPropertyListCreateWithData, CFRelease, CFTypeRef, ComponentDesc, PROP_CLASS_INFO, PROP_LATENCY, SCOPE_GLOBAL, find_component, split_component_name,
    take_cf_string,
};
use crate::{Error, Result};
use orbis_types::{AuPluginId, AuPluginInfo};
use std::ptr::{null, null_mut};
use std::sync::Arc;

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

/// A live plugin. Property calls are thread-safe per the AU contract; render state is not here.
pub struct AuInstance {
    pub(crate) unit: AudioUnit,
    pub id: AuPluginId,
    pub name: String,
}

// SAFETY: the handle is only used through AudioUnit property/render calls, which the AU API
// allows from any thread; render buffers live in the worker-owned `AuRender`.
unsafe impl Send for AuInstance {}
// SAFETY: as for `Send`: shared access only reaches the thread-safe AU property calls.
unsafe impl Sync for AuInstance {}

impl AuInstance {
    /// Instantiates synchronously. Call off the main thread: an out-of-process AUv3 may need
    /// the main run loop to finish loading.
    pub fn new(id: AuPluginId, name: &str) -> Result<Arc<Self>> {
        let comp = find_component(id);
        if comp.is_null() {
            return Err(Error::PluginNotInstalled);
        }
        let mut unit: AudioUnit = null_mut();
        // SAFETY: `comp` came from the registry; `unit` is a valid out-pointer.
        let st = unsafe { AudioComponentInstanceNew(comp, &mut unit) };
        if st != 0 || unit.is_null() {
            return Err(Error::PluginLoad(st));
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

    pub fn set_state(&self, bytes: &[u8]) -> Result<()> {
        // SAFETY: CFData/CFPropertyList are created and released here; ClassInfo copies the plist.
        unsafe {
            let data = CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize);
            if data.is_null() {
                return Err(Error::OutOfMemory);
            }
            let plist = CFPropertyListCreateWithData(null(), data, 0, null_mut(), null_mut());
            CFRelease(data);
            if plist.is_null() {
                return Err(Error::StateNotPropertyList);
            }
            let st = AudioUnitSetProperty(self.unit, PROP_CLASS_INFO, SCOPE_GLOBAL, 0, (&raw const plist).cast(), size_of::<CFTypeRef>() as u32);
            CFRelease(plist);
            if st == 0 { Ok(()) } else { Err(Error::StateRejected(st)) }
        }
    }
}

impl Drop for AuInstance {
    fn drop(&mut self) {
        crate::au_editor::dispose_unit(self.unit);
    }
}
