//! Plugin editor windows. Every AppKit call runs on the main queue (`dispatch_async`, never sync:
//! the GPUI thread may itself be blocked waiting on the core). Disposal is queued behind the
//! window close so a view never outlives its plugin.

// Opens AppKit windows (objc) and reads AudioToolbox view properties through FFI.
#![allow(unsafe_code)]

#[cfg(target_os = "macos")]
pub use imp::*;

#[cfg(not(target_os = "macos"))]
pub fn open_editor(_inst: std::sync::Arc<crate::au_host::AuInstance>) {}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod imp {
    use crate::au_host::{AuInstance, AudioComponentInstanceDispose, AudioUnit, CFRelease};
    use cocoa::base::{NO, YES, id, nil};
    use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
    use objc::runtime::Class;
    use objc::{class, msg_send, sel, sel_impl};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::ptr::addr_of;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    const PROP_COCOA_UI: u32 = 31;

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn AudioUnitGetPropertyInfo(u: AudioUnit, id: u32, scope: u32, elem: u32, size: *mut u32, writable: *mut u8) -> i32;
        fn AudioUnitGetProperty(u: AudioUnit, id: u32, scope: u32, elem: u32, data: *mut c_void, size: *mut u32) -> i32;
    }

    #[repr(C)]
    struct DispatchQueue {
        _private: [u8; 0],
    }
    unsafe extern "C" {
        static _dispatch_main_q: DispatchQueue;
        fn dispatch_async_f(queue: *const DispatchQueue, context: *mut c_void, work: extern "C" fn(*mut c_void));
    }

    extern "C" fn run_deferred(ctx: *mut c_void) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: `ctx` is the box leaked by `on_main`, consumed exactly once here.
            let work = unsafe { Box::from_raw(ctx.cast::<Box<dyn FnOnce() + Send>>()) };
            work();
        }));
    }

    fn on_main(f: impl FnOnce() + Send + 'static) {
        let boxed: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
        // SAFETY: hands ownership of the box to the main queue.
        unsafe { dispatch_async_f(addr_of!(_dispatch_main_q), Box::into_raw(boxed).cast(), run_deferred) };
    }

    /// Set once any editor was opened; until then no window can reference a plugin, so disposal
    /// may run inline (also keeps headless daemons, which never drain the main queue, leak-free).
    static EDITORS_USED: AtomicBool = AtomicBool::new(false);

    thread_local! {
        /// Main-thread registry: plugin handle -> its editor window.
        static WINDOWS: RefCell<HashMap<usize, usize>> = RefCell::new(HashMap::new());
    }

    /// Shows (or brings forward) the plugin's own editor, falling back to Apple's generic view.
    pub fn open_editor(inst: Arc<AuInstance>) {
        EDITORS_USED.store(true, Ordering::Release);
        on_main(move || {
            // SAFETY: on the main thread; `inst` keeps the plugin alive for the whole call.
            unsafe { show(inst.unit, &inst.name) };
            drop(inst);
        });
    }

    pub(crate) fn dispose_unit(unit: AudioUnit) {
        let key = unit as usize;
        let dispose = move || {
            if let Some(win) = WINDOWS.with(|w| w.borrow_mut().remove(&key)) {
                let win = win as id;
                // SAFETY: main thread; the window was retained by us (releasedWhenClosed = NO).
                unsafe {
                    let _: () = msg_send![win, close];
                    let _: () = msg_send![win, setContentView: nil];
                    let _: () = msg_send![win, release];
                }
            }
            // SAFETY: last owner; no render state or view references it any more.
            unsafe {
                let _ = AudioComponentInstanceDispose(key as AudioUnit);
            }
        };
        if EDITORS_USED.load(Ordering::Acquire) { on_main(dispose) } else { dispose() }
    }

    /// # Safety
    /// Main thread only; `unit` must be a live Audio Unit for the whole call.
    unsafe fn show(unit: AudioUnit, title: &str) {
        let key = unit as usize;
        // SAFETY: main thread (caller contract); `sharedApplication` is a class method with no arguments.
        let app: id = unsafe { msg_send![class!(NSApplication), sharedApplication] };
        if let Some(win) = WINDOWS.with(|w| w.borrow().get(&key).copied()) {
            // SAFETY: main thread; `win` is a window we retained in `WINDOWS` and release only in `dispose_unit`.
            unsafe {
                let _: () = msg_send![win as id, makeKeyAndOrderFront: nil];
                let _: () = msg_send![app, activateIgnoringOtherApps: YES];
            }
            return;
        }
        // SAFETY: main thread and live `unit`, as this function's own contract requires.
        let view = unsafe { make_view(unit) };
        if view == nil {
            return;
        }
        // SAFETY: main thread; `view` is a non-nil NSView; the new window is retained by us (releasedWhenClosed = NO)
        // and `ns_title` is released after `setTitle:` copied it.
        unsafe {
            let frame: NSRect = msg_send![view, frame];
            let size = NSSize::new(frame.size.width.max(360.0), frame.size.height.max(160.0));
            let win: id = msg_send![class!(NSWindow), alloc];
            // Titled | Closable | Miniaturizable, buffered backing.
            let win: id = msg_send![win, initWithContentRect: NSRect::new(NSPoint::new(0.0, 0.0), size) styleMask: 7_u64 backing: 2_u64 defer: NO];
            let _: () = msg_send![win, setReleasedWhenClosed: NO];
            let ns_title = NSString::alloc(nil).init_str(title);
            let _: () = msg_send![win, setTitle: ns_title];
            let _: () = msg_send![ns_title, release];
            let _: () = msg_send![win, setContentView: view];
            let _: () = msg_send![win, center];
            let _: () = msg_send![win, makeKeyAndOrderFront: nil];
            let _: () = msg_send![app, activateIgnoringOtherApps: YES];
            WINDOWS.with(|w| w.borrow_mut().insert(key, win as usize));
        }
    }

    /// The plugin's Cocoa view (`kAudioUnitProperty_CocoaUI`), else `AUGenericView`.
    ///
    /// # Safety
    /// Main thread only; `unit` must be a live Audio Unit.
    unsafe fn make_view(unit: AudioUnit) -> id {
        let mut size = 0_u32;
        let mut writable = 0_u8;
        // SAFETY: `unit` is live (caller contract); `size` and `writable` are valid out-pointers.
        let info_ok = unsafe { AudioUnitGetPropertyInfo(unit, PROP_COCOA_UI, 0, 0, &mut size, &mut writable) } == 0;
        if info_ok && size as usize >= 2 * size_of::<*const c_void>() {
            let mut buf = vec![0_u8; size as usize];
            // SAFETY: `buf` is writable for `size` bytes, the size the plugin itself reported for this property.
            if unsafe { AudioUnitGetProperty(unit, PROP_COCOA_UI, 0, 0, buf.as_mut_ptr().cast(), &mut size) } == 0 {
                // AudioUnitCocoaViewInfo { CFURLRef bundle; CFStringRef classes[]; } — both +1.
                // SAFETY: `buf` holds at least two pointers (size checked above); unaligned reads need no alignment.
                let url = unsafe { buf.as_ptr().cast::<*const c_void>().read_unaligned() };
                // SAFETY: as above, second pointer-sized slot of the same buffer.
                let class_name = unsafe { buf.as_ptr().cast::<*const c_void>().add(1).read_unaligned() };
                // SAFETY: main thread, live `unit`; `cocoa_view` checks both CF pointers for null.
                let view = unsafe { cocoa_view(unit, url, class_name) };
                // SAFETY: both CF objects were returned +1 by the property read and are released once, if non-null.
                unsafe {
                    if !url.is_null() {
                        CFRelease(url)
                    }
                    if !class_name.is_null() {
                        CFRelease(class_name)
                    }
                }
                if view != nil {
                    return view;
                }
            }
        }
        // SAFETY: main thread and live `unit`, as this function's own contract requires.
        unsafe { generic_view(unit) }
    }

    /// # Safety
    /// Main thread only; `unit` live; `url` / `class_name` null or a live CFURL / CFString.
    unsafe fn cocoa_view(unit: AudioUnit, url: *const c_void, class_name: *const c_void) -> id {
        if url.is_null() || class_name.is_null() {
            return nil;
        }
        // SAFETY: main thread; `url` and `class_name` are non-null CF objects toll-free bridged to NSURL / NSString;
        // every returned object is nil-checked before use and the factory is released once.
        unsafe {
            let bundle: id = msg_send![class!(NSBundle), bundleWithURL: url as id];
            if bundle == nil {
                return nil;
            }
            let _: bool = msg_send![bundle, load];
            let cls: *const Class = msg_send![bundle, classNamed: class_name as id];
            if cls.is_null() {
                return nil;
            }
            let factory: id = msg_send![cls, alloc];
            let factory: id = msg_send![factory, init];
            if factory == nil {
                return nil;
            }
            let view: id = msg_send![factory, uiViewForAudioUnit: unit withSize: NSSize::new(0.0, 0.0)];
            let _: () = msg_send![factory, release];
            view
        }
    }

    /// # Safety
    /// Main thread only; `unit` must be a live Audio Unit.
    unsafe fn generic_view(unit: AudioUnit) -> id {
        // SAFETY: main thread; `path` is released once after use; the view is nil-checked before any message
        // and autoreleased so the window that adopts it owns it.
        unsafe {
            if Class::get("AUGenericView").is_none() {
                let path = NSString::alloc(nil).init_str("/System/Library/Frameworks/CoreAudioKit.framework");
                let bundle: id = msg_send![class!(NSBundle), bundleWithPath: path];
                let _: () = msg_send![path, release];
                if bundle != nil {
                    let _: bool = msg_send![bundle, load];
                }
            }
            let Some(cls) = Class::get("AUGenericView") else { return nil };
            let view: id = msg_send![cls, alloc];
            let view: id = msg_send![view, initWithAudioUnit: unit];
            if view != nil {
                let _: () = msg_send![view, setShowsExpertParameters: YES];
                let _: id = msg_send![view, autorelease];
            }
            view
        }
    }
}
