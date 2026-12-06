// `set_utility_qos` calls `pthread_set_qos_class_self_np` (macOS QoS API).
#![allow(unsafe_code)]

use super::{MAX_COVER_SRC_BYTES, ThumbCache, decode_bounded, read_regular_bounded, record_result};
use crate::vimage::{RgbaImage, scale_rgba_vimage};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, OnceLock};

const MAX_IMAGE_DIM: u32 = 8192;

fn ensure_private_dir(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
}

fn atomic_write_png(dir: &Path, out_path: &Path, img: &image::RgbaImage) -> bool {
    let tmp_name = format!(".tmp-{}-{}.png", std::process::id(), out_path.file_name().and_then(|s| s.to_str()).unwrap_or("thumb"));
    let tmp_path = dir.join(tmp_name);
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let Ok(mut f) = opts.open(&tmp_path) else { return false };
    let ok = img.write_to(&mut f, image::ImageFormat::Png).is_ok() && f.sync_all().is_ok();
    drop(f);
    if ok && fs::rename(&tmp_path, out_path).is_ok() {
        true
    } else {
        let _ = fs::remove_file(&tmp_path);
        false
    }
}

fn fit_square(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    if w >= h {
        let nh = ((u64::from(h) * u64::from(max_side)) / u64::from(w.max(1))).max(1) as u32;
        (max_side, nh)
    } else {
        let nw = ((u64::from(w) * u64::from(max_side)) / u64::from(h.max(1))).max(1) as u32;
        (nw, max_side)
    }
}

/// Resolves and scales `src` under `dir`; returns `(path, succeeded)` so callers can cache failures.
pub(super) fn resolve_into(dir: &Path, src: &Path, hero: bool) -> (PathBuf, bool) {
    let size_px = if hero { 1024 } else { 320 };
    let Some(raw) = read_regular_bounded(src, MAX_COVER_SRC_BYTES) else {
        return (src.to_path_buf(), false);
    };
    let hash = blake3::hash(&raw).to_hex().to_string();
    let out_path = dir.join(format!("{hash}_{size_px}.png"));
    if out_path.exists() {
        return (out_path, true);
    }
    let Some(dyn_img) = decode_bounded(&raw) else {
        return (src.to_path_buf(), false);
    };
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w <= size_px && h <= size_px {
        return (src.to_path_buf(), true);
    }
    let (dw, dh) = fit_square(w, h, size_px);
    let src_buf = RgbaImage { width: w, height: h, pixels: rgba.into_raw() };
    let Some(scaled) = scale_rgba_vimage(&src_buf, dw, dh) else {
        return (src.to_path_buf(), false);
    };
    if let Some(buf) = image::RgbaImage::from_raw(scaled.width, scaled.height, scaled.pixels)
        && atomic_write_png(dir, &out_path, &buf)
    {
        return (out_path, true);
    }
    (src.to_path_buf(), false)
}

pub(super) fn decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(super::MAX_DECODE_ALLOC_BYTES);
    limits
}

pub(super) fn thumb_dir() -> PathBuf {
    let dir = orbis_types::OrbisPaths::current().thumbs;
    ensure_private_dir(&dir);
    dir
}

pub(super) fn enqueue(cache: &'static Mutex<ThumbCache>, src: PathBuf, hero: bool) {
    static TX: OnceLock<SyncSender<(PathBuf, bool)>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<(PathBuf, bool)>(QUEUE_BOUND);
        let _ = std::thread::Builder::new().name("orbis-thumbs".into()).spawn(move || {
            set_utility_qos();
            let dir = thumb_dir();
            while let Ok((path, is_hero)) = rx.recv() {
                let (out, ok) = resolve_into(&dir, &path, is_hero);
                record_result(cache, (path, is_hero), out, ok);
                crate::bg_cache::wake_ui();
            }
        });
        tx
    });
    // A full queue drops the request and forgets it was asked, so a cover still on screen asks again next frame (a fling over 100k albums never queues them all).
    if let Err(mpsc::TrySendError::Full((src, hero)) | mpsc::TrySendError::Disconnected((src, hero))) = tx.try_send((src, hero))
        && let Ok(mut c) = cache.lock()
    {
        c.inflight.remove(&(src, hero));
    }
}

/// Scaling jobs waiting at most.
const QUEUE_BOUND: usize = 64;

#[cfg(target_os = "macos")]
fn set_utility_qos() {
    const QOS_CLASS_UTILITY: u32 = 0x11;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    // SAFETY: plain integer arguments setting the calling thread's QoS class.
    unsafe {
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
    }
}

#[cfg(not(target_os = "macos"))]
fn set_utility_qos() {}
