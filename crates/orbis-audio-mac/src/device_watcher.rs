use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static DEVICE_LIST_CHANGED: AtomicBool = AtomicBool::new(false);
static ACTIVE_WATCHERS: AtomicUsize = AtomicUsize::new(0);

#[cfg(target_os = "macos")]
unsafe extern "C" fn on_devices_changed(
    _obj: crate::coreaudio_ffi::AudioObjectID,
    _num_addrs: u32,
    _addrs: *const crate::coreaudio_ffi::AudioObjectPropertyAddress,
    _client_data: *mut std::ffi::c_void,
) -> crate::coreaudio_ffi::OSStatus {
    DEVICE_LIST_CHANGED.store(true, Ordering::Release);
    0
}

/// CoreAudio `kAudioHardwarePropertyDevices` listener that raises a lock-free flag on USB DAC / headphone hot-plug.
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
                let st = unsafe {
                    AudioObjectAddPropertyListener(
                        K_AUDIO_OBJECT_SYSTEM_OBJECT,
                        &a,
                        on_devices_changed,
                        std::ptr::null_mut(),
                    )
                };
                if st != 0 {
                    ACTIVE_WATCHERS.fetch_sub(1, Ordering::AcqRel);
                    return Self { registered: false };
                }
            }
            Self { registered: true }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self { registered: false }
        }
    }

    pub fn is_registered(&self) -> bool {
        self.registered
    }

    /// Consumes any pending CoreAudio device-list hot-plug event.
    pub fn take_changed(&self) -> bool {
        DEVICE_LIST_CHANGED.swap(false, Ordering::AcqRel)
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
                let a = addr(K_AUDIO_HARDWARE_PROP_DEVICES, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
                let _ = unsafe {
                    AudioObjectRemovePropertyListener(
                        K_AUDIO_OBJECT_SYSTEM_OBJECT,
                        &a,
                        on_devices_changed,
                        std::ptr::null_mut(),
                    )
                };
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
}
