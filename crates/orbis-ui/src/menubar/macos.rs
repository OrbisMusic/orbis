// Draws the status item through AppKit (objc).
#![allow(unsafe_code)]
#[path = "status_item.rs"]
mod status_item;

pub use status_item::{create_item, remove_item, set_length};

use super::marquee::{FADE_PT, ICON_ZONE_W, ITEM_HEIGHT, MarqueeState, RIGHT_PAD, apply_edge_fade_strided};
use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSSize, NSString};
use objc::runtime::{NO, YES};
use objc::{class, msg_send, sel, sel_impl};

const SCALE: f64 = 2.0;
const MAX_STRIP_PX: isize = 4096;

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

/// # Safety
/// Main thread only (AppKit).
unsafe fn make_attrs() -> id {
    // SAFETY: class messages with AppKit's static attribute keys; both arrays outlive the dictionary call (it copies them).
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
    // SAFETY: size and stride are validated before AppKit allocates the rep; `write_bytes` clears exactly `stride * px_h`
    // bytes of the buffer the rep owns.
    unsafe {
        if !pt_w.is_finite() || pt_w <= 0.0 || px_w <= 0 || px_h <= 0 || px_w > MAX_STRIP_PX || px_h > MAX_STRIP_PX {
            return None;
        }
        let min_bpr = px_w.checked_mul(4)?;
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
            bytesPerRow: min_bpr
            bitsPerPixel: 32_isize
        ];
        if rep == nil {
            return None;
        }
        let _: () = msg_send![rep, setSize: NSSize::new(pt_w, ITEM_HEIGHT)];
        let data: *mut u8 = msg_send![rep, bitmapData];
        let bpr: isize = msg_send![rep, bytesPerRow];
        if data.is_null() || bpr < min_bpr {
            let _: () = msg_send![rep, release];
            return None;
        }
        let stride = usize::try_from(bpr).ok()?;
        let total = stride.checked_mul(usize::try_from(px_h).ok()?)?;
        std::ptr::write_bytes(data, 0, total);
        Some((rep, data, stride))
    }
}

unsafe fn rasterize_text(text: &str, pt_w: f64, draw_x: f64) -> Option<(Vec<u8>, usize, usize)> {
    // SAFETY: main thread (caller contract); the context draws into the rep from `alloc_bitmap`, read back within its
    // `stride * h` bytes before the rep is released once.
    unsafe {
        if !pt_w.is_finite() || pt_w <= 0.0 || !draw_x.is_finite() {
            return None;
        }
        let px_w = ((pt_w * SCALE).ceil().clamp(1.0, MAX_STRIP_PX as f64)) as isize;
        let px_h = ((ITEM_HEIGHT * SCALE).ceil().clamp(1.0, MAX_STRIP_PX as f64)) as isize;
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
            let y = if sz.height.is_finite() { ((ITEM_HEIGHT - sz.height) * 0.5).max(0.0) } else { 0.0 };
            let _: () = msg_send![ns, drawAtPoint: NSPoint::new(draw_x, y) withAttributes: attrs];
            let _: () = msg_send![ns, release];
            let _: () = msg_send![ctx, flushGraphics];
            let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
        }
        let w = px_w as usize;
        let h = px_h as usize;
        let row_bytes = w.checked_mul(4)?;
        let total_tight = row_bytes.checked_mul(h)?;
        let total_src = stride.checked_mul(h)?;
        let mut tight = vec![0_u8; total_tight];
        let src = std::slice::from_raw_parts(data, total_src);
        for row in 0..h {
            let s0 = row * stride;
            let d0 = row * row_bytes;
            tight[d0..d0 + row_bytes].copy_from_slice(&src[s0..s0 + row_bytes]);
        }
        let _: () = msg_send![rep, release];
        Some((tight, w, h))
    }
}

/// # Safety
/// Main thread only (AppKit text drawing).
pub unsafe fn measure_and_cache_strip(text: &str) -> (f64, Option<StripCache>) {
    // SAFETY: main thread (caller contract); the string we alloc is released and the pool drained before returning.
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let ns = NSString::alloc(nil).init_str(text);
        let attrs = make_attrs();
        let sz: NSSize = msg_send![ns, sizeWithAttributes: attrs];
        let _: () = msg_send![ns, release];
        let max_pt = (MAX_STRIP_PX as f64 / SCALE) - 2.0;
        let text_w_pt = if sz.width.is_finite() { sz.width.clamp(0.0, max_pt) } else { 0.0 };
        let strip = rasterize_text("♪", ICON_ZONE_W, 2.0).and_then(|(icon_rgba, icon_w, px_h)| {
            let (text_rgba, text_w, _) = rasterize_text(text, (text_w_pt + 2.0).max(1.0), 0.0)?;
            Some(StripCache { icon_w, text_w, px_h, icon_rgba, text_rgba })
        });
        let _: () = msg_send![pool, drain];
        (text_w_pt, strip)
    }
}

/// # Safety
/// Main thread only; `item` must be the live status item from `create_item`.
pub unsafe fn paint_item(item: id, state: &MarqueeState, strip: Option<&StripCache>, scroll_x: f64) {
    let Some(cache) = strip else { return };
    // SAFETY: main thread (caller contract); `dst` covers the rep's own `stride * dst_h` bytes, `item` is the live status
    // item, and every early return releases what it made.
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let pt_w = state.item_width();
        if !pt_w.is_finite() || pt_w <= 0.0 || !scroll_x.is_finite() {
            let _: () = msg_send![pool, drain];
            return;
        }
        let px_w = ((pt_w * SCALE).ceil().clamp(1.0, MAX_STRIP_PX as f64)) as isize;
        let px_h = cache.px_h as isize;
        let Some((rep, data, stride)) = alloc_bitmap(px_w, px_h, pt_w) else {
            let _: () = msg_send![pool, drain];
            return;
        };
        let dst_w = px_w as usize;
        let dst_h = px_h as usize;
        let Some(total_dst) = stride.checked_mul(dst_h) else {
            let _: () = msg_send![rep, release];
            let _: () = msg_send![pool, drain];
            return;
        };
        let dst = std::slice::from_raw_parts_mut(data, total_dst);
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

#[allow(clippy::too_many_arguments)] // raw pixel blit: buffer, stride, rect and clip are all independent
fn blit_clipped(dst: &mut [u8], dst_stride: usize, dst_w: usize, h: usize, src: &[u8], src_w: usize, dst_x: isize, clip_l: usize, clip_r: usize) {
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
