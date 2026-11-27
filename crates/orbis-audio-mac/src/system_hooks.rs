use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct NowPlayingMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: f64,
    pub elapsed_secs: f64,
    pub playing: bool,
}

/// RAII macOS IOKit sleep assertion preventing idle system sleep while audiophile playback is active.
pub struct SleepAssertion {
    #[cfg(target_os = "macos")]
    assertion_id: Option<u32>,
}

impl SleepAssertion {
    #[cfg(target_os = "macos")]
    pub fn acquire(reason: &str) -> Self {
        use std::ffi::c_void;
        type CFStringRef = *const c_void;
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFStringCreateWithBytes(
                alloc: *const c_void,
                bytes: *const u8,
                num_bytes: isize,
                encoding: u32,
                is_external: u8,
            ) -> CFStringRef;
            fn CFRelease(cf: *const c_void);
        }
        #[link(name = "IOKit", kind = "framework")]
        unsafe extern "C" {
            fn IOPMAssertionCreateWithName(
                assertion_type: CFStringRef,
                level: u32,
                name: CFStringRef,
                assertion_id: *mut u32,
            ) -> i32;
        }
        const UTF8: u32 = 0x0800_0100;
        const KIND: &[u8] = b"PreventUserIdleSystemSleep";
        let reason_bytes = reason.as_bytes();
        unsafe {
            let cf_type = CFStringCreateWithBytes(std::ptr::null(), KIND.as_ptr(), KIND.len() as isize, UTF8, 0);
            let cf_name = CFStringCreateWithBytes(std::ptr::null(), reason_bytes.as_ptr(), reason_bytes.len() as isize, UTF8, 0);
            let mut id = 0_u32;
            let ok = if !cf_type.is_null() && !cf_name.is_null() {
                IOPMAssertionCreateWithName(cf_type, 255, cf_name, &mut id) == 0
            } else {
                false
            };
            if !cf_type.is_null() { CFRelease(cf_type); }
            if !cf_name.is_null() { CFRelease(cf_name); }
            Self { assertion_id: ok.then_some(id) }
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn acquire(_reason: &str) -> Self {
        Self {}
    }

    pub fn is_active(&self) -> bool {
        #[cfg(target_os = "macos")]
        { self.assertion_id.is_some() }
        #[cfg(not(target_os = "macos"))]
        { false }
    }
}

impl Drop for SleepAssertion {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(id) = self.assertion_id.take() {
            #[link(name = "IOKit", kind = "framework")]
            unsafe extern "C" {
                fn IOPMAssertionRelease(assertion_id: u32) -> i32;
            }
            unsafe { let _ = IOPMAssertionRelease(id); }
        }
    }
}

/// Checks whether a track's backing volume (e.g. external SSD under `/Volumes/<Drive>`) is currently mounted.
pub fn is_volume_online(path: &Path) -> bool {
    let mut comps = path.components();
    if let (Some(c0), Some(c1), Some(c2)) = (comps.next(), comps.next(), comps.next())
        && c0.as_os_str() == "/"
        && c1.as_os_str() == "Volumes"
    {
        return Path::new("/Volumes").join(c2.as_os_str()).exists();
    }
    path.exists()
}
