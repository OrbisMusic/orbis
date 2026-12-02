// Registers a Carbon global hotkey (C API).
#![allow(unsafe_code)]
#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    #[repr(C)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }
    #[repr(C)]
    struct EventHotKeyId {
        signature: u32,
        id: u32,
    }
    type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(target: *mut c_void, handler: Handler, n: u32, types: *const EventTypeSpec, data: *mut c_void, out: *mut *mut c_void) -> i32;
        fn RegisterEventHotKey(code: u32, mods: u32, id: EventHotKeyId, target: *mut c_void, opts: u32, out: *mut *mut c_void) -> i32;
    }

    const K_EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
    const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
    const K_VK_SPACE: u32 = 49;
    const OPTION_KEY: u32 = 1 << 11;

    static TX: OnceLock<async_channel::Sender<()>> = OnceLock::new();

    extern "C" fn on_hotkey(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
        if let Some(tx) = TX.get() {
            let _ = tx.try_send(());
        }
        0
    }

    /// Carbon hotkeys need no Accessibility permission. Main thread only.
    pub fn register(tx: async_channel::Sender<()>) -> bool {
        if TX.set(tx).is_err() {
            return false;
        }
        let spec = EventTypeSpec { event_class: K_EVENT_CLASS_KEYBOARD, event_kind: K_EVENT_HOT_KEY_PRESSED };
        let id = EventHotKeyId { signature: u32::from_be_bytes(*b"orbs"), id: 1 };
        let (mut handler, mut hotkey) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: the Carbon declarations match HIToolbox; `spec` and the out pointers live across the calls, and
        // `on_hotkey` is a static `extern "C"` fn that ignores its pointers.
        unsafe {
            let target = GetApplicationEventTarget();
            InstallEventHandler(target, on_hotkey, 1, &spec, std::ptr::null_mut(), &mut handler) == 0
                && RegisterEventHotKey(K_VK_SPACE, OPTION_KEY, id, target, 0, &mut hotkey) == 0
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod mac {
    pub fn register(_: async_channel::Sender<()>) -> bool {
        false
    }
}

pub(super) use mac::register;
