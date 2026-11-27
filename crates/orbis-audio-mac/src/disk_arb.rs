use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Event-driven macOS `DiskArbitration` mount/unmount watcher for external audiophile SSDs.
/// Sets a lock-free dirty flag immediately when any disk appears or disappears without polling.
pub struct DiskVolumeWatcher {
    dirty: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    run_loop: Arc<std::sync::Mutex<Option<usize>>>,
}

impl DiskVolumeWatcher {
    pub fn start() -> Self {
        let dirty = Arc::new(AtomicBool::new(false));
        #[cfg(target_os = "macos")]
        {
            let run_loop = Arc::new(std::sync::Mutex::new(None));
            mac::spawn_da_thread(Arc::clone(&dirty), Arc::clone(&run_loop));
            Self { dirty, run_loop }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self { dirty }
        }
    }

    /// Returns `true` if a volume mount/unmount event occurred since the last check.
    pub fn take_changed(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
}

#[cfg(target_os = "macos")]
impl Drop for DiskVolumeWatcher {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.run_loop.lock()
            && let Some(rl) = guard.take()
        {
            mac::stop_run_loop(rl);
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    type DaSessionRef = *mut c_void;
    type DaDiskRef = *const c_void;
    type CfRunLoopRef = *mut c_void;
    type CfStringRef = *const c_void;
    type DaDiskCallback = unsafe extern "C" fn(disk: DaDiskRef, context: *mut c_void);

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: CfStringRef;
        fn CFRunLoopGetCurrent() -> CfRunLoopRef;
        fn CFRunLoopRun();
        fn CFRunLoopStop(rl: CfRunLoopRef);
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "DiskArbitration", kind = "framework")]
    unsafe extern "C" {
        fn DASessionCreate(allocator: *const c_void) -> DaSessionRef;
        fn DARegisterDiskAppearedCallback(session: DaSessionRef, match_dict: *const c_void, cb: DaDiskCallback, ctx: *mut c_void);
        fn DARegisterDiskDisappearedCallback(session: DaSessionRef, match_dict: *const c_void, cb: DaDiskCallback, ctx: *mut c_void);
        fn DAUnregisterCallback(session: DaSessionRef, cb: DaDiskCallback, ctx: *mut c_void);
        fn DASessionScheduleWithRunLoop(session: DaSessionRef, rl: CfRunLoopRef, mode: CfStringRef);
        fn DASessionUnscheduleFromRunLoop(session: DaSessionRef, rl: CfRunLoopRef, mode: CfStringRef);
    }

    unsafe extern "C" fn on_disk_event(_disk: DaDiskRef, ctx: *mut c_void) {
        if !ctx.is_null() {
            let flag = unsafe { &*(ctx as *const AtomicBool) };
            flag.store(true, Ordering::Release);
        }
    }

    pub fn spawn_da_thread(dirty: Arc<AtomicBool>, run_loop_slot: Arc<Mutex<Option<usize>>>) {
        let _ = thread::Builder::new().name("orbis-disk-arb".into()).spawn(move || unsafe {
            let session = DASessionCreate(std::ptr::null());
            if session.is_null() {
                return;
            }
            let rl = CFRunLoopGetCurrent();
            let ctx_ptr = Arc::into_raw(dirty) as *mut c_void;
            DARegisterDiskAppearedCallback(session, std::ptr::null(), on_disk_event, ctx_ptr);
            DARegisterDiskDisappearedCallback(session, std::ptr::null(), on_disk_event, ctx_ptr);
            DASessionScheduleWithRunLoop(session, rl, kCFRunLoopDefaultMode);
            if let Ok(mut g) = run_loop_slot.lock() {
                *g = Some(rl as usize);
            }
            CFRunLoopRun();
            DAUnregisterCallback(session, on_disk_event, ctx_ptr);
            DASessionUnscheduleFromRunLoop(session, rl, kCFRunLoopDefaultMode);
            CFRelease(session);
            drop(Arc::from_raw(ctx_ptr as *const AtomicBool));
        });
    }

    pub fn stop_run_loop(rl_addr: usize) {
        if rl_addr != 0 {
            unsafe { CFRunLoopStop(rl_addr as CfRunLoopRef); }
        }
    }
}
