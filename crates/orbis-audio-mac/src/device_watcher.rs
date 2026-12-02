// Registers CoreAudio property listeners.
#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static DEVICE_LIST_CHANGED: AtomicBool = AtomicBool::new(false);
static DEFAULT_OUTPUT_CHANGED: AtomicBool = AtomicBool::new(false);
static ACTIVE_WATCHERS: AtomicUsize = AtomicUsize::new(0);

/// # Safety
/// `addrs` must be null or point at `num_addrs` property addresses valid for the call (the HAL guarantees it).
#[cfg(target_os = "macos")]
unsafe extern "C" fn on_devices_changed(
    _obj: crate::coreaudio_ffi::AudioObjectID,
    num_addrs: u32,
    addrs: *const crate::coreaudio_ffi::AudioObjectPropertyAddress,
    _client_data: *mut std::ffi::c_void,
) -> crate::coreaudio_ffi::OSStatus {
    // SAFETY: non-null `addrs` points at `num_addrs` addresses the HAL keeps alive for this callback.
    let addrs = if addrs.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(addrs, num_addrs as usize) } };
    for a in addrs {
        if a.selector == crate::coreaudio_ffi::K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT {
            DEFAULT_OUTPUT_CHANGED.store(true, Ordering::Release);
        } else {
            DEVICE_LIST_CHANGED.store(true, Ordering::Release);
        }
    }
    0
}

#[cfg(target_os = "macos")]
const WATCHED: [u32; 2] = [crate::coreaudio_ffi::K_AUDIO_HARDWARE_PROP_DEVICES, crate::coreaudio_ffi::K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT];

/// CoreAudio listener raising lock-free flags on device hot-plug and on a system default-output change (e.g. Bluetooth menu).
pub struct AudioDeviceWatcher {
    registered: bool,
}

impl AudioDeviceWatcher {
    pub fn start() -> Self {
        #[cfg(target_os = "macos")]
        {
            use crate::coreaudio_ffi::*;
            let prev = ACTIVE_WATCHERS.fetch_add(1, Ordering::AcqRel);
            if prev == 0 {
                let a = addr(K_AUDIO_HARDWARE_PROP_DEVICES, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
                // SAFETY: `a` is a live local; the callback is a `'static` fn and the null client data is never read.
                let st = unsafe { AudioObjectAddPropertyListener(K_AUDIO_OBJECT_SYSTEM_OBJECT, &a, on_devices_changed, std::ptr::null_mut()) };
                if st != 0 {
                    ACTIVE_WATCHERS.fetch_sub(1, Ordering::AcqRel);
                    return Self { registered: false };
                }
                // Best effort: without it we still catch hot-plug, just not menu-bar default switches.
                let d = addr(K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
                // SAFETY: as above, for the default-output selector.
                let _ = unsafe { AudioObjectAddPropertyListener(K_AUDIO_OBJECT_SYSTEM_OBJECT, &d, on_devices_changed, std::ptr::null_mut()) };
            }
            Self { registered: true }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self { registered: false }
        }
    }

    /// Consumes any pending CoreAudio device-list hot-plug event.
    pub fn take_changed(&self) -> bool {
        DEVICE_LIST_CHANGED.swap(false, Ordering::AcqRel)
    }

    /// Consumes any pending system default-output change.
    pub fn take_default_changed(&self) -> bool {
        DEFAULT_OUTPUT_CHANGED.swap(false, Ordering::AcqRel)
    }

    #[cfg(test)]
    pub(crate) fn simulate_hotplug_for_test() {
        DEVICE_LIST_CHANGED.store(true, Ordering::Release);
    }
}

impl Drop for AudioDeviceWatcher {
    fn drop(&mut self) {
        if !self.registered {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            use crate::coreaudio_ffi::*;
            if ACTIVE_WATCHERS.fetch_sub(1, Ordering::AcqRel) == 1 {
                for sel in WATCHED {
                    let a = addr(sel, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
                    // SAFETY: removes the exact (selector, callback, null data) pair registered in `start`.
                    let _ = unsafe { AudioObjectRemovePropertyListener(K_AUDIO_OBJECT_SYSTEM_OBJECT, &a, on_devices_changed, std::ptr::null_mut()) };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AudioDeviceWatcher;

    #[test]
    fn watcher_registers_and_consumes_hotplug_signal() {
        let w = AudioDeviceWatcher::start();
        let _ = w.take_changed();
        assert!(!w.take_changed());
        AudioDeviceWatcher::simulate_hotplug_for_test();
        assert!(w.take_changed());
        assert!(!w.take_changed());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn callback_routes_default_output_change_separately() {
        use crate::coreaudio_ffi::*;
        let w = AudioDeviceWatcher::start();
        let _ = w.take_default_changed();
        let a = addr(K_AUDIO_HARDWARE_PROP_DEFAULT_OUTPUT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        // SAFETY: `a` is one live address, matching `num_addrs = 1`.
        unsafe { super::on_devices_changed(K_AUDIO_OBJECT_SYSTEM_OBJECT, 1, &a, std::ptr::null_mut()) };
        assert!(w.take_default_changed());
    }
}
