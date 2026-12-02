// Calls IOKit power assertions and MediaPlayer (objc).
#![allow(unsafe_code)]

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
            fn CFStringCreateWithBytes(alloc: *const c_void, bytes: *const u8, num_bytes: isize, encoding: u32, is_external: u8) -> CFStringRef;
            fn CFRelease(cf: *const c_void);
        }
        #[link(name = "IOKit", kind = "framework")]
        unsafe extern "C" {
            fn IOPMAssertionCreateWithName(assertion_type: CFStringRef, level: u32, name: CFStringRef, assertion_id: *mut u32) -> i32;
        }
        const UTF8: u32 = 0x0800_0100;
        const KIND: &[u8] = b"PreventUserIdleSystemSleep";
        let reason_bytes = reason.as_bytes();
        // SAFETY: both byte slices are valid for their lengths and copied by CF; the assertion only reads the
        // non-null CFStrings, each released exactly once; `id` is a valid out-pointer.
        unsafe {
            let cf_type = CFStringCreateWithBytes(std::ptr::null(), KIND.as_ptr(), KIND.len() as isize, UTF8, 0);
            let cf_name = CFStringCreateWithBytes(std::ptr::null(), reason_bytes.as_ptr(), reason_bytes.len() as isize, UTF8, 0);
            let mut id = 0_u32;
            let ok = if !cf_type.is_null() && !cf_name.is_null() { IOPMAssertionCreateWithName(cf_type, 255, cf_name, &mut id) == 0 } else { false };
            if !cf_type.is_null() {
                CFRelease(cf_type);
            }
            if !cf_name.is_null() {
                CFRelease(cf_name);
            }
            Self { assertion_id: ok.then_some(id) }
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn acquire(_reason: &str) -> Self {
        Self {}
    }

    pub fn is_active(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.assertion_id.is_some()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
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
            // SAFETY: `id` came from a successful `IOPMAssertionCreateWithName` and is released once (`take`).
            unsafe {
                let _ = IOPMAssertionRelease(id);
            }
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

/// Publishes live playback metadata to macOS Control Center / Now Playing (`MPNowPlayingInfoCenter`).
#[cfg(target_os = "macos")]
#[allow(unexpected_cfgs)]
pub fn update_now_playing(meta: &NowPlayingMetadata) {
    use objc::runtime::{Class, Object};
    use objc::{msg_send, sel, sel_impl};
    use std::ffi::CString;

    #[link(name = "MediaPlayer", kind = "framework")]
    unsafe extern "C" {}

    let Some(center_cls) = Class::get("MPNowPlayingInfoCenter") else { return };
    let Some(dict_cls) = Class::get("NSMutableDictionary") else { return };
    let Some(str_cls) = Class::get("NSString") else { return };
    let Some(num_cls) = Class::get("NSNumber") else { return };
    let Some(pool_cls) = Class::get("NSAutoreleasePool") else { return };

    // SAFETY: every class was looked up above; created objects are autoreleased into `pool`, drained at the end,
    // and each is null-checked before it is stored; `clean` outlives the `stringWithUTF8String:` call that copies it.
    unsafe {
        let pool: *mut Object = msg_send![pool_cls, new];
        let dict: *mut Object = msg_send![dict_cls, dictionaryWithCapacity: 6_usize];
        let ns_str = |s: &str| -> *mut Object {
            let clean = CString::new(s.replace('\0', "")).unwrap_or_default();
            msg_send![str_cls, stringWithUTF8String: clean.as_ptr()]
        };
        let set_obj = |k: &str, v: *mut Object| {
            let key = ns_str(k);
            if !key.is_null() && !v.is_null() {
                let _: () = msg_send![dict, setObject: v forKey: key];
            }
        };
        set_obj("title", ns_str(&meta.title));
        set_obj("artist", ns_str(&meta.artist));
        set_obj("albumTitle", ns_str(&meta.album));
        let dur: *mut Object = msg_send![num_cls, numberWithDouble: meta.duration_secs.max(0.0)];
        let elap: *mut Object = msg_send![num_cls, numberWithDouble: meta.elapsed_secs.max(0.0)];
        let rate: *mut Object = msg_send![num_cls, numberWithDouble: if meta.playing { 1.0_f64 } else { 0.0_f64 }];
        set_obj("playbackDuration", dur);
        set_obj("MPNowPlayingInfoPropertyElapsedPlaybackTime", elap);
        set_obj("MPNowPlayingInfoPropertyPlaybackRate", rate);

        let center: *mut Object = msg_send![center_cls, defaultCenter];
        if !center.is_null() {
            let _: () = msg_send![center, setNowPlayingInfo: dict];
            let state: usize = if meta.playing { 1 } else { 2 };
            let _: () = msg_send![center, setPlaybackState: state];
        }
        let _: () = msg_send![pool, drain];
    }
}

#[cfg(not(target_os = "macos"))]
pub fn update_now_playing(_meta: &NowPlayingMetadata) {}
