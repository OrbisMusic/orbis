#[path = "paint.rs"]
mod paint;
#[path = "status_item.rs"]
mod status_item;

pub use paint::paint_item;
pub use status_item::{create_item, remove_item, set_length};

use super::marquee::{ICON_ZONE_W, ITEM_HEIGHT};
use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSSize, NSString};
use objc::runtime::{NO, YES};
use objc::{class, msg_send, sel, sel_impl};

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
            Some(StripCache {
                icon_w,
                text_w,
                px_h,
                icon_rgba,
                text_rgba,
            })
        });
        let _: () = msg_send![pool, drain];
        (text_w_pt, strip)
    }
}
