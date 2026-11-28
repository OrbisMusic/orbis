use super::{SCALE, StripCache, alloc_bitmap};
use crate::menubar::marquee::{
    FADE_PT, ICON_ZONE_W, ITEM_HEIGHT, MarqueeState, RIGHT_PAD, apply_edge_fade_strided,
};
use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSSize};
use objc::runtime::YES;
use objc::{class, msg_send, sel, sel_impl};

pub unsafe fn paint_item(
    item: id,
    state: &MarqueeState,
    strip: Option<&StripCache>,
    scroll_x: f64,
) {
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
        blit_clipped(
            dst,
            stride,
            dst_w,
            dst_h,
            &cache.icon_rgba,
            cache.icon_w,
            0,
            0,
            cache.icon_w.min(dst_w),
        );

        let clip_l = (ICON_ZONE_W * SCALE).round() as usize;
        let clip_r = ((pt_w - RIGHT_PAD) * SCALE).round().min(dst_w as f64) as usize;
        let x0 = ((ICON_ZONE_W - scroll_x) * SCALE).round() as isize;
        blit_clipped(
            dst,
            stride,
            dst_w,
            dst_h,
            &cache.text_rgba,
            cache.text_w,
            x0,
            clip_l,
            clip_r,
        );
        if state.is_scrolling() {
            let x1 = ((ICON_ZONE_W - scroll_x + state.cycle_width()) * SCALE).round() as isize;
            if (x1 as usize) < clip_r || x1 < clip_r as isize {
                blit_clipped(
                    dst,
                    stride,
                    dst_w,
                    dst_h,
                    &cache.text_rgba,
                    cache.text_w,
                    x1,
                    clip_l,
                    clip_r,
                );
            }
            apply_edge_fade_strided(
                dst,
                dst_w,
                dst_h,
                stride,
                clip_l,
                clip_r,
                (FADE_PT * SCALE) as usize,
            );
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
