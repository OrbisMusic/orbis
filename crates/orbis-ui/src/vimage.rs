//! Artwork scaling for the thumbnail cache, with Accelerate's vImage (an Apple API).
#![allow(unsafe_code)]

/// Hard ceiling on image width/height to prevent integer overflow and OOM on malformed metadata.
pub const MAX_IMAGE_DIM: u32 = 16_384;

#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn checked_rgba_bytes(w: u32, h: u32) -> Option<usize> {
    if w == 0 || h == 0 || w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM {
        return None;
    }
    (w as usize).checked_mul(h as usize).and_then(|px| px.checked_mul(4))
}

/// Scales an `ARGB8888`/`RGBA8888` image using macOS `Accelerate` `vImageScale_ARGB8888` (Lanczos)
/// with a portable bilinear fallback on non-macOS hosts.
/// `None` for a zero or oversized dimension, or a pixel buffer smaller than `width * height * 4`.
pub fn scale_rgba_vimage(src: &RgbaImage, dst_w: u32, dst_h: u32) -> Option<RgbaImage> {
    let expected = checked_rgba_bytes(src.width, src.height)?;
    let dst_bytes = checked_rgba_bytes(dst_w, dst_h)?;
    if src.pixels.len() < expected {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(scaled) = mac_vimage_scale(src, dst_w, dst_h, dst_bytes) {
            return Some(scaled);
        }
    }
    Some(bilinear_scale(src, dst_w, dst_h, dst_bytes))
}

#[cfg(target_os = "macos")]
fn mac_vimage_scale(src: &RgbaImage, dst_w: u32, dst_h: u32, dst_bytes: usize) -> Option<RgbaImage> {
    use std::ffi::c_void;
    #[repr(C)]
    struct VImageBuffer {
        data: *mut c_void,
        height: usize,
        width: usize,
        row_bytes: usize,
    }
    // SAFETY: the signature matches vImageScale_ARGB8888 in Accelerate/vImage/Geometry.h.
    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn vImageScale_ARGB8888(src: *const VImageBuffer, dest: *const VImageBuffer, temp_buffer: *mut c_void, flags: u32) -> isize;
    }
    const KV_IMAGE_HIGH_QUALITY_RESAMPLING: u32 = 32;
    let src_row_bytes = (src.width as usize).checked_mul(4)?;
    let dst_row_bytes = (dst_w as usize).checked_mul(4)?;
    let mut dst_pixels = vec![0_u8; dst_bytes];
    let src_buf = VImageBuffer { data: src.pixels.as_ptr() as *mut c_void, height: src.height as usize, width: src.width as usize, row_bytes: src_row_bytes };
    let dst_buf = VImageBuffer { data: dst_pixels.as_mut_ptr().cast(), height: dst_h as usize, width: dst_w as usize, row_bytes: dst_row_bytes };
    // SAFETY: both buffers point at live Vecs sized height * row_bytes (the caller sized them with
    // checked_rgba_bytes and checked src.pixels.len() >= expected); vImage only reads src and writes dst, and a null temp buffer is allowed.
    let err = unsafe { vImageScale_ARGB8888(&src_buf, &dst_buf, std::ptr::null_mut(), KV_IMAGE_HIGH_QUALITY_RESAMPLING) };
    if err == 0 { Some(RgbaImage { width: dst_w, height: dst_h, pixels: dst_pixels }) } else { None }
}

fn bilinear_scale(src: &RgbaImage, dst_w: u32, dst_h: u32, dst_bytes: usize) -> RgbaImage {
    let mut out = vec![0_u8; dst_bytes];
    let sx = src.width as f32 / dst_w as f32;
    let sy = src.height as f32 / dst_h as f32;
    let src_w = src.width as usize;
    let dw = dst_w as usize;
    for y in 0..dst_h {
        let src_y = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (src.height - 1) as f32) as usize;
        for x in 0..dst_w {
            let src_x = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (src.width - 1) as f32) as usize;
            let si = (src_y * src_w + src_x) * 4;
            let di = (y as usize * dw + x as usize) * 4;
            out[di..di + 4].copy_from_slice(&src.pixels[si..si + 4]);
        }
    }
    RgbaImage { width: dst_w, height: dst_h, pixels: out }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{RgbaImage, scale_rgba_vimage};

    #[test]
    fn downscales_artwork() {
        let src = RgbaImage { width: 640, height: 640, pixels: vec![200_u8; 640 * 640 * 4] };
        let scaled = scale_rgba_vimage(&src, 320, 320).unwrap();
        assert_eq!((scaled.width, scaled.height, scaled.pixels.len()), (320, 320, 320 * 320 * 4));
    }

    #[test]
    fn rejects_bad_dimensions_and_short_buffers() {
        assert!(scale_rgba_vimage(&RgbaImage { width: 0, height: 4, pixels: Vec::new() }, 2, 2).is_none());
        assert!(scale_rgba_vimage(&RgbaImage { width: 2, height: 2, pixels: vec![0; 4] }, 1, 1).is_none());
        assert!(scale_rgba_vimage(&RgbaImage { width: 0x8000_0000, height: 0x8000_0000, pixels: vec![0; 16] }, 320, 320).is_none());
    }
}
