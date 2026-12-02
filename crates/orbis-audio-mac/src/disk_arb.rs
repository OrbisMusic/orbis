// Runs a DiskArbitration session on a CoreFoundation run loop.
#![allow(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Event-driven macOS `DiskArbitration` mount/unmount watcher for external audiophile SSDs.
/// Retains its `CFRunLoopRef` safely and joins the background thread on `Drop` (no UAF or leak).
pub struct DiskVolumeWatcher {
    dirty: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    stop: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    run_loop: Arc<std::sync::Mutex<Option<usize>>>,
    #[cfg(target_os = "macos")]
    handle: Option<std::thread::JoinHandle<()>>,
}

impl DiskVolumeWatcher {
    pub fn start() -> Self {
        let dirty = Arc::new(AtomicBool::new(false));
        #[cfg(target_os = "macos")]
        {
            let stop = Arc::new(AtomicBool::new(false));
            let run_loop = Arc::new(std::sync::Mutex::new(None));
            let handle = mac::spawn_da_thread(Arc::clone(&dirty), Arc::clone(&stop), Arc::clone(&run_loop));
            Self { dirty, stop, run_loop, handle }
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
        self.stop.store(true, Ordering::Release);
        // Stop while holding the mutex so the worker cannot `CFRelease(rl)` concurrently.
        if let Ok(guard) = self.run_loop.lock()
            && let Some(rl) = *guard
        {
            mac::stop_run_loop(rl);
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};

    type DaSessionRef = *mut c_void;
    type DaDiskRef = *const c_void;
    type CfRunLoopRef = *mut c_void;
    type CfStringRef = *const c_void;
    type DaDiskCallback = unsafe extern "C" fn(disk: DaDiskRef, context: *mut c_void);

    const K_CF_RUN_LOOP_RUN_FINISHED: i32 = 1;
    const K_CF_RUN_LOOP_RUN_STOPPED: i32 = 2;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: CfStringRef;
        fn CFRunLoopGetCurrent() -> CfRunLoopRef;
        fn CFRunLoopRunInMode(mode: CfStringRef, seconds: f64, return_after_source_handled: u8) -> i32;
        fn CFRunLoopStop(rl: CfRunLoopRef);
        fn CFRetain(cf: *const c_void) -> *const c_void;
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

    /// # Safety
    /// `ctx` must be null or the `AtomicBool` leaked by `spawn_da_thread`, alive until the callback is unregistered.
    unsafe extern "C" fn on_disk_event(_disk: DaDiskRef, ctx: *mut c_void) {
        if !ctx.is_null() {
            // SAFETY: `ctx` comes from `Arc::into_raw` and remains valid until after `DAUnregisterCallback`.
            let flag = unsafe { &*(ctx as *const AtomicBool) };
            flag.store(true, Ordering::Release);
        }
    }

    pub fn spawn_da_thread(dirty: Arc<AtomicBool>, stop: Arc<AtomicBool>, run_loop_slot: Arc<Mutex<Option<usize>>>) -> Option<JoinHandle<()>> {
        thread::Builder::new()
            .name("orbis-disk-arb".into())
            // SAFETY: the session, run loop and context are created, retained and released on this thread in
            // matched pairs; `ctx_ptr` (from `Arc::into_raw`) stays valid until after `DAUnregisterCallback`, and the
            // run loop is published under the mutex so `Drop` only stops it while it is still retained.
            .spawn(move || unsafe {
                if stop.load(Ordering::Acquire) {
                    return;
                }
                let session = DASessionCreate(std::ptr::null());
                if session.is_null() {
                    return;
                }
                let rl = CFRunLoopGetCurrent();
                if rl.is_null() {
                    CFRelease(session);
                    return;
                }
                // Retain `rl` (CF Get Rule) so `CFRunLoopStop` never touches a freed RunLoop.
                CFRetain(rl);
                let ctx_ptr = Arc::into_raw(dirty) as *mut c_void;
                DARegisterDiskAppearedCallback(session, std::ptr::null(), on_disk_event, ctx_ptr);
                DARegisterDiskDisappearedCallback(session, std::ptr::null(), on_disk_event, ctx_ptr);
                DASessionScheduleWithRunLoop(session, rl, kCFRunLoopDefaultMode);

                let should_run = match run_loop_slot.lock() {
                    Ok(mut g) if !stop.load(Ordering::Acquire) => {
                        *g = Some(rl as usize);
                        true
                    }
                    _ => false,
                };

                if should_run {
                    while !stop.load(Ordering::Acquire) {
                        let res = CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.25, 0);
                        if res == K_CF_RUN_LOOP_RUN_FINISHED || res == K_CF_RUN_LOOP_RUN_STOPPED {
                            break;
                        }
                    }
                }

                if let Ok(mut g) = run_loop_slot.lock() {
                    *g = None;
                }
                DAUnregisterCallback(session, on_disk_event, ctx_ptr);
                DASessionUnscheduleFromRunLoop(session, rl, kCFRunLoopDefaultMode);
                CFRelease(session);
                CFRelease(rl);
                drop(Arc::from_raw(ctx_ptr as *const AtomicBool));
            })
            .ok()
    }

    pub fn stop_run_loop(rl_addr: usize) {
        if rl_addr != 0 {
            // SAFETY: Caller holds `run_loop` mutex, guaranteeing `rl` is retained until cleared.
            unsafe {
                CFRunLoopStop(rl_addr as CfRunLoopRef);
            }
        }
    }
}
