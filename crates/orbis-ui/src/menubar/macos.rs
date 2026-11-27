use super::marquee::{FADE_PT, ICON_ZONE_W, ITEM_HEIGHT, MarqueeState, RIGHT_PAD, apply_edge_fade};
use cocoa::appkit::NSApp;
use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{BOOL, Class, NO, Object, Sel, YES};
use objc::{class, msg_send, sel, sel_impl};
use std::sync::Once;

const SCALE: f64 = 2.0;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSFontAttributeName: id;
    static NSForegroundColorAttributeName: id;
    static NSCalibratedRGBColorSpace: id;
}

extern "C" fn on_click_activate(_this: &Object, _cmd: Sel, _sender: id) {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let app = NSApp();
        if app != nil {
            let _: () = msg_send![app, activateIgnoringOtherApps: YES];
            let windows: id = msg_send![app, windows];
            let count: usize = msg_send![windows, count];
            for i in 0..count {
                let win: id = msg_send![windows, objectAtIndex: i];
                let can_main: BOOL = msg_send![win, canBecomeMainWindow];
                if can_main == YES {
                    let mini: BOOL = msg_send![win, isMiniaturized];
                    if mini == YES {
                        let _: () = msg_send![win, deminiaturize: nil];
                    }
                    let _: () = msg_send![win, makeKeyAndOrderFront: nil];
                }
            }
        }
        let _: () = msg_send![pool, drain];
    }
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
        let _: () = msg_send![item, setLength: width];
    }
}

unsafe fn make_attrs() -> id {
    unsafe {
        let font: id = msg_send![class!(NSFont), menuBarFontOfSize: 13.5_f64];
        let black: id = msg_send![class!(NSColor), blackColor];
        let keys = [NSFontAttributeName, NSForegroundColorAttributeName];
        let objs = [font, black];
        msg_send![
            class!(NSDictionary),
            dictionaryWithObjects: objs.as_ptr()
            forKeys: keys.as_ptr()
            count: 2_usize
        ]
    }
}

pub unsafe fn measure_text(text: &str) -> f64 {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let ns = NSString::alloc(nil).init_str(text);
        let attrs = make_attrs();
        let sz: NSSize = msg_send![ns, sizeWithAttributes: attrs];
        let _: () = msg_send![ns, release];
        let _: () = msg_send![pool, drain];
        sz.width
    }
}

pub unsafe fn paint_item(item: id, state: &MarqueeState, scroll_x: f64) {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let pt_w = state.item_width();
        let px_w = (pt_w * SCALE).ceil() as isize;
        let px_h = (ITEM_HEIGHT * SCALE).ceil() as isize;
        let rep_alloc: id = msg_send![class!(NSBitmapImageRep), alloc];
        let rep: id = msg_send![
            rep_alloc,
            initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>()
            pixelsWide: px_w
            pixelsHigh: px_h
            bitsPerSample: 8_isize
            samplesPerPixel: 4_isize
            hasAlpha: YES
            isPlanar: NO
            colorSpaceName: NSCalibratedRGBColorSpace
            bytesPerRow: px_w * 4
            bitsPerPixel: 32_isize
        ];
        if rep == nil {
            let _: () = msg_send![pool, drain];
            return;
        }
        let _: () = msg_send![rep, setSize: NSSize::new(pt_w, ITEM_HEIGHT)];
        let data: *mut u8 = msg_send![rep, bitmapData];
        if !data.is_null() {
            std::ptr::write_bytes(data, 0, (px_w * px_h * 4) as usize);
        }
        let ctx: id = msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: rep];
        if ctx != nil {
            let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
            let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: ctx];
            let xform: id = msg_send![class!(NSAffineTransform), transform];
            let _: () = msg_send![xform, scaleBy: SCALE];
            let _: () = msg_send![xform, concat];

            let attrs = make_attrs();
            let note = NSString::alloc(nil).init_str("♪");
            let note_sz: NSSize = msg_send![note, sizeWithAttributes: attrs];
            let note_y = ((ITEM_HEIGHT - note_sz.height) * 0.5).max(0.0);
            let _: () = msg_send![note, drawAtPoint: NSPoint::new(2.0, note_y) withAttributes: attrs];
            let _: () = msg_send![note, release];

            let clip_w = (pt_w - ICON_ZONE_W - RIGHT_PAD).max(1.0);
            let clip_rect = NSRect::new(NSPoint::new(ICON_ZONE_W, 0.0), NSSize::new(clip_w, ITEM_HEIGHT));
            let _: () = msg_send![class!(NSBezierPath), clipRect: clip_rect];

            let ns = NSString::alloc(nil).init_str(&state.text);
            let txt_sz: NSSize = msg_send![ns, sizeWithAttributes: attrs];
            let txt_y = ((ITEM_HEIGHT - txt_sz.height) * 0.5).max(0.0);
            let x0 = ICON_ZONE_W - scroll_x;
            let _: () = msg_send![ns, drawAtPoint: NSPoint::new(x0, txt_y) withAttributes: attrs];
            if state.is_scrolling() {
                let x1 = x0 + state.cycle_width();
                if x1 < pt_w {
                    let _: () = msg_send![ns, drawAtPoint: NSPoint::new(x1, txt_y) withAttributes: attrs];
                }
            }
            let _: () = msg_send![ns, release];
            let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
        }

        if state.is_scrolling() && !data.is_null() {
            let buf = std::slice::from_raw_parts_mut(data, (px_w * px_h * 4) as usize);
            let clip_l = (ICON_ZONE_W * SCALE).round() as usize;
            let clip_r = ((pt_w - RIGHT_PAD) * SCALE).round() as usize;
            apply_edge_fade(buf, px_w as usize, px_h as usize, clip_l, clip_r, (FADE_PT * SCALE) as usize);
        }

        let img_alloc: id = msg_send![class!(NSImage), alloc];
        let img: id = msg_send![img_alloc, initWithSize: NSSize::new(pt_w, ITEM_HEIGHT)];
        let _: () = msg_send![img, addRepresentation: rep];
        let _: () = msg_send![img, setTemplate: YES];
        let btn: id = msg_send![item, button];
        if btn != nil {
            let _: () = msg_send![btn, setImage: img];
        }
        let _: () = msg_send![img, release];
        let _: () = msg_send![rep, release];
        let _: () = msg_send![pool, drain];
    }
}
