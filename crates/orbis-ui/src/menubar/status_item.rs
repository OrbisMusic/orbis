use cocoa::appkit::NSApp;
use cocoa::base::{id, nil};
use cocoa::foundation::NSAutoreleasePool;
use objc::declare::ClassDecl;
use objc::runtime::{BOOL, Class, NO, Object, Sel, YES};
use objc::{class, msg_send, sel, sel_impl};
use std::sync::Once;

extern "C" fn on_click_activate(_this: &Object, _cmd: Sel, _sender: id) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let app = NSApp();
        if app != nil {
            let _: () = msg_send![app, activateIgnoringOtherApps: YES];
            let windows: id = msg_send![app, windows];
            if windows != nil {
                let count: usize = msg_send![windows, count];
                for i in 0..count {
                    let win: id = msg_send![windows, objectAtIndex: i];
                    if win == nil { continue; }
                    let can_main: BOOL = msg_send![win, canBecomeMainWindow];
                    if can_main != NO {
                        let mini: BOOL = msg_send![win, isMiniaturized];
                        if mini != NO {
                            let _: () = msg_send![win, deminiaturize: nil];
                        }
                        let _: () = msg_send![win, makeKeyAndOrderFront: nil];
                    }
                }
            }
        }
        let _: () = msg_send![pool, drain];
    }));
}

fn target_class() -> &'static Class {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        if let Some(mut decl) = ClassDecl::new("OrbisMenuBarTarget", class!(NSObject)) {
            unsafe {
                decl.add_method(
                    sel!(activateOrbis:),
                    on_click_activate as extern "C" fn(&Object, Sel, id),
                );
            }
            decl.register();
        }
    });
    Class::get("OrbisMenuBarTarget").expect("OrbisMenuBarTarget registered")
}

pub unsafe fn create_item() -> (id, id) {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let bar: id = msg_send![class!(NSStatusBar), systemStatusBar];
        let item: id = msg_send![bar, statusItemWithLength: -1.0_f64];
        let mut target = nil;
        if item != nil {
            let _: id = msg_send![item, retain];
            target = msg_send![target_class(), new];
            let btn: id = msg_send![item, button];
            if btn != nil {
                let _: () = msg_send![btn, setTarget: target];
                let _: () = msg_send![btn, setAction: sel!(activateOrbis:)];
            }
        }
        let _: () = msg_send![pool, drain];
        (item, target)
    }
}

pub unsafe fn remove_item(item: &mut id, target: &mut id) {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        if *item != nil {
            let btn: id = msg_send![*item, button];
            if btn != nil {
                let _: () = msg_send![btn, setTarget: nil];
                let _: () = msg_send![btn, setAction: Sel::from_ptr(std::ptr::null())];
            }
            let bar: id = msg_send![class!(NSStatusBar), systemStatusBar];
            let _: () = msg_send![bar, removeStatusItem: *item];
            let _: () = msg_send![*item, release];
            *item = nil;
        }
        if *target != nil {
            let _: () = msg_send![*target, release];
            *target = nil;
        }
        let _: () = msg_send![pool, drain];
    }
}

pub unsafe fn set_length(item: id, width: f64) {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let _: () = msg_send![item, setLength: width];
        let _: () = msg_send![pool, drain];
    }
}
