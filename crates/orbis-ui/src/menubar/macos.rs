use super::marquee::{
    FADE_PT, ICON_ZONE_W, ITEM_HEIGHT, MarqueeState, RIGHT_PAD, apply_edge_fade_strided,
};
use cocoa::appkit::NSApp;
use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSSize, NSString};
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

/// Pre-rendered 2x RGBA pixel strips so 30fps marquee scrolling blits rows without CoreText re-shaping.
pub struct StripCache {
    icon_w: usize,
    text_w: usize,
    px_h: usize,
    icon_rgba: Vec<u8>,
    text_rgba: Vec<u8>,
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
                if can_main != NO {
                    let mini: BOOL = msg_send![win, isMiniaturized];
                    if mini != NO {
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

unsafe fn alloc_bitmap(px_w: isize, px_h: isize, pt_w: f64) -> Option<(id, *mut u8, usize)> {
    unsafe {
        if px_w <= 0 || px_h <= 0 {
            return None;
        }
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
            return None;
        }
        let _: () = msg_send![rep, setSize: NSSize::new(pt_w, ITEM_HEIGHT)];
        let data: *mut u8 = msg_send![rep, bitmapData];
        let bpr: isize = msg_send![rep, bytesPerRow];
        if data.is_null() || bpr < px_w * 4 {
            let _: () = msg_send![rep, release];
            return None;
        }
        let stride = bpr as usize;
        std::ptr::write_bytes(data, 0, stride * px_h as usize);
        Some((rep, data, stride))
    }
}

unsafe fn rasterize_text(text: &str, pt_w: f64, draw_x: f64) -> Option<(Vec<u8>, usize, usize)> {
    unsafe {
        let px_w = (pt_w * SCALE).ceil().max(1.0) as isize;
        let px_h = (ITEM_HEIGHT * SCALE).ceil().max(1.0) as isize;
        let (rep, data, stride) = alloc_bitmap(px_w, px_h, pt_w)?;
        let ctx: id = msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: rep];
        if ctx != nil {
            let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
            let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: ctx];
            let xform: id = msg_send![class!(NSAffineTransform), transform];
            let _: () = msg_send![xform, scaleBy: SCALE];
            let _: () = msg_send![xform, concat];
            let attrs = make_attrs();
            let ns = NSString::alloc(nil).init_str(text);
            let sz: NSSize = msg_send![ns, sizeWithAttributes: attrs];
            let y = ((ITEM_HEIGHT - sz.height) * 0.5).max(0.0);
            let _: () = msg_send![ns, drawAtPoint: NSPoint::new(draw_x, y) withAttributes: attrs];
            let _: () = msg_send![ns, release];
            let _: () = msg_send![ctx, flushGraphics];
            let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
        }
        let w = px_w as usize;
        let h = px_h as usize;
        let mut tight = vec![0_u8; w * h * 4];
        let src = std::slice::from_raw_parts(data, stride * h);
        for row in 0..h {
            let s0 = row * stride;
            let d0 = row * w * 4;
            tight[d0..d0 + w * 4].copy_from_slice(&src[s0..s0 + w * 4]);
        }
        let _: () = msg_send![rep, release];
        Some((tight, w, h))
    }
}

pub unsafe fn measure_and_cache_strip(text: &str) -> (f64, Option<StripCache>) {
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let ns = NSString::alloc(nil).init_str(text);
        let attrs = make_attrs();
        let sz: NSSize = msg_send![ns, sizeWithAttributes: attrs];
        let _: () = msg_send![ns, release];
        let text_w_pt = sz.width.max(0.0);
        let strip = rasterize_text("♪", ICON_ZONE_W, 2.0).and_then(|(icon_rgba, icon_w, px_h)| {
            let (text_rgba, text_w, _) = rasterize_text(text, (text_w_pt + 2.0).max(1.0), 0.0)?;
            Some(StripCache { icon_w, text_w, px_h, icon_rgba, text_rgba })
        });
        let _: () = msg_send![pool, drain];
        (text_w_pt, strip)
    }
}

pub unsafe fn paint_item(item: id, state: &MarqueeState, strip: Option<&StripCache>, scroll_x: f64) {
    let Some(cache) = strip else { return };
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let pt_w = state.item_width();
        let px_w = (pt_w * SCALE).ceil() as isize;
        let px_h = cache.px_h as isize;
        let Some((rep, data, stride)) = alloc_bitmap(px_w, px_h, pt_w) else {
            let _: () = msg_send![pool, drain];
            return;
        };
        let dst_w = px_w as usize;
        let dst_h = px_h as usize;
        let dst = std::slice::from_raw_parts_mut(data, stride * dst_h);
        blit_clipped(dst, stride, dst_w, dst_h, &cache.icon_rgba, cache.icon_w, 0, 0, cache.icon_w.min(dst_w));

        let clip_l = (ICON_ZONE_W * SCALE).round() as usize;
        let clip_r = ((pt_w - RIGHT_PAD) * SCALE).round().min(dst_w as f64) as usize;
        let x0 = ((ICON_ZONE_W - scroll_x) * SCALE).round() as isize;
        blit_clipped(dst, stride, dst_w, dst_h, &cache.text_rgba, cache.text_w, x0, clip_l, clip_r);
        if state.is_scrolling() {
            let x1 = ((ICON_ZONE_W - scroll_x + state.cycle_width()) * SCALE).round() as isize;
            if (x1 as usize) < clip_r || x1 < clip_r as isize {
                blit_clipped(dst, stride, dst_w, dst_h, &cache.text_rgba, cache.text_w, x1, clip_l, clip_r);
            }
            apply_edge_fade_strided(dst, dst_w, dst_h, stride, clip_l, clip_r, (FADE_PT * SCALE) as usize);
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

fn blit_clipped(
    dst: &mut [u8],
    dst_stride: usize,
    dst_w: usize,
    h: usize,
    src: &[u8],
    src_w: usize,
    dst_x: isize,
    clip_l: usize,
    clip_r: usize,
) {
    let cl = clip_l.min(dst_w) as isize;
    let cr = clip_r.min(dst_w) as isize;
    let start_x = dst_x.max(cl);
    let end_x = (dst_x + src_w as isize).min(cr);
    if end_x <= start_x {
        return;
    }
    let copy_px = (end_x - start_x) as usize;
    let src_x0 = (start_x - dst_x) as usize;
    let dst_x0 = start_x as usize;
    let bytes = copy_px * 4;
    for y in 0..h {
        let s0 = (y * src_w + src_x0) * 4;
        let d0 = y * dst_stride + dst_x0 * 4;
        if s0 + bytes <= src.len() && d0 + bytes <= dst.len() {
            dst[d0..d0 + bytes].copy_from_slice(&src[s0..s0 + bytes]);
        }
    }
}
