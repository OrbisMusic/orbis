#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HogStatus {
    Acquired,
    DebugBypassed,
    Failed(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateLockOutcome {
    LockedNative(u32),
    FallbackShared {
        requested: u32,
        actual: u32,
        reason: String,
    },
}

/// RAII CoreAudio HogMode guard. Refuses invalid `device_id == 0` or when `ORBIS_NO_HOG=1`.
pub struct HogGuard {
    device_id: u32,
    acquired: bool,
    pub status: HogStatus,
}

impl HogGuard {
    pub fn acquire(device_id: u32, request_exclusive: bool) -> Self {
        if !request_exclusive || std::env::var("ORBIS_NO_HOG").ok().as_deref() == Some("1") {
            return Self {
                device_id,
                acquired: false,
                status: HogStatus::DebugBypassed,
            };
        }
        if device_id == 0 {
            return Self {
                device_id,
                acquired: false,
                status: HogStatus::Failed(-1),
            };
        }
        #[cfg(target_os = "macos")]
        {
            use crate::devices::ffi::*;
            let a = addr(
                K_AUDIO_DEVICE_PROP_HOG_MODE,
                K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            );
            let my_pid = std::process::id() as i32;
            if let Some(owner) = read_hog_pid(device_id, &a) {
                if owner == my_pid {
                    return Self {
                        device_id,
                        acquired: false,
                        status: HogStatus::Acquired,
                    };
                }
                if owner != -1 {
                    return Self {
                        device_id,
                        acquired: false,
                        status: HogStatus::Failed(-1),
                    };
                }
            }
            // CoreAudio mutates `*inData` in place with the resulting owner `pid_t`.
            let mut pid = my_pid;
            let st = unsafe {
                AudioObjectSetPropertyData(
                    device_id,
                    &a,
                    0,
                    std::ptr::null(),
                    std::mem::size_of::<i32>() as u32,
                    std::ptr::addr_of_mut!(pid).cast(),
                )
            };
            if st == 0 && pid == my_pid {
                Self {
                    device_id,
                    acquired: true,
                    status: HogStatus::Acquired,
                }
            } else {
                Self {
                    device_id,
                    acquired: false,
                    status: HogStatus::Failed(if st == 0 { -1 } else { st }),
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self {
                device_id,
                acquired: false,
                status: HogStatus::Failed(-1),
            }
        }
    }

    pub fn is_exclusive(&self) -> bool {
        self.acquired
    }
}

impl Drop for HogGuard {
    fn drop(&mut self) {
        if !self.acquired {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            use crate::devices::ffi::*;
            let a = addr(
                K_AUDIO_DEVICE_PROP_HOG_MODE,
                K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            );
            let my_pid = std::process::id() as i32;
            if read_hog_pid(self.device_id, &a) != Some(my_pid) {
                return;
            }
            // Mutable stack slot: CoreAudio writes the updated owner `pid_t` back into `inData`.
            let mut release_pid: i32 = -1;
            let _ = unsafe {
                AudioObjectSetPropertyData(
                    self.device_id,
                    &a,
                    0,
                    std::ptr::null(),
                    std::mem::size_of::<i32>() as u32,
                    std::ptr::addr_of_mut!(release_pid).cast(),
                )
            };
        }
    }
}

#[cfg(target_os = "macos")]
fn read_hog_pid(
    device_id: u32,
    prop: &crate::devices::ffi::AudioObjectPropertyAddress,
) -> Option<i32> {
    use crate::devices::ffi::AudioObjectGetPropertyData;
    let mut owner: i32 = -1;
    let mut sz = std::mem::size_of::<i32>() as u32;
    let st = unsafe {
        AudioObjectGetPropertyData(
            device_id,
            prop,
            0,
            std::ptr::null(),
            &mut sz,
            std::ptr::addr_of_mut!(owner).cast(),
        )
    };
    (st == 0).then_some(owner)
}

mod rate_lock;
pub use rate_lock::lock_nominal_sample_rate;
