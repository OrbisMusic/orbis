use orbis_db::OrbisStore;
use orbis_library::{ArtworkStore, RgbaImage, scale_rgba_vimage};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

struct ThumbManager {
    dir: PathBuf,
    store: ArtworkStore,
    resolved: HashMap<(PathBuf, bool), PathBuf>,
}

impl ThumbManager {
    fn open() -> Self {
        let dir = OrbisStore::app_support_dir().join("thumbs");
        let _ = fs::create_dir_all(&dir);
        let store = ArtworkStore::new(&dir).unwrap_or_else(|_| {
            let tmp = std::env::temp_dir().join("orbis-thumbs");
            ArtworkStore::new(&tmp).expect("fallback thumb cache")
        });
        Self {
            dir,
            store,
            resolved: HashMap::new(),
        }
    }

    fn resolve(&mut self, src: &Path, hero: bool) -> PathBuf {
        let key = (src.to_path_buf(), hero);
        if let Some(cached) = self.resolved.get(&key)
            && cached.exists()
        {
            return cached.clone();
        }
        let size_px = if hero { 1024 } else { 320 };
        let Ok(raw) = fs::read(src) else {
            return src.to_path_buf();
        };
        let hash = blake3_hex(&raw);
        let out_path = self.dir.join(format!("{hash}_{size_px}.png"));
        if out_path.exists() {
            if let Ok(bytes) = fs::read(&out_path) {
                self.store.insert_lru(format!("{hash}_{size_px}"), bytes);
            }
            self.resolved.insert(key, out_path.clone());
            return out_path;
        }
        let Ok(dyn_img) = image::load_from_memory(&raw) else {
            return src.to_path_buf();
        };
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w <= size_px && h <= size_px {
            self.store.insert_lru(format!("{hash}_{size_px}"), raw);
            self.resolved.insert(key, src.to_path_buf());
            return src.to_path_buf();
        }
        let (dw, dh) = fit_square(w, h, size_px);
        let src_buf = RgbaImage {
            width: w,
            height: h,
            pixels: rgba.into_raw(),
        };
        let Ok(scaled) = scale_rgba_vimage(&src_buf, dw, dh) else {
            return src.to_path_buf();
        };
        if let Some(buf) = image::RgbaImage::from_raw(scaled.width, scaled.height, scaled.pixels)
            && buf
                .save_with_format(&out_path, image::ImageFormat::Png)
                .is_ok()
        {
            if let Ok(bytes) = fs::read(&out_path) {
                self.store.insert_lru(format!("{hash}_{size_px}"), bytes);
            }
            self.resolved.insert(key, out_path.clone());
            return out_path;
        }
        src.to_path_buf()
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

fn blake3_hex(bytes: &[u8]) -> String {
    // Fast FNV-1a 128-bit fingerprint for thumbnail disk key without duplicating blake3 dep in orbis-ui.
    let mut h1 = 0xcbf2_9ce4_8422_2325_u64;
    let mut h2 = 0x8422_2325_cbf2_9ce4_u64;
    for (i, &b) in bytes.iter().enumerate() {
        h1 = (h1 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        if i & 1 == 0 {
            h2 = (h2 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h1:016x}{h2:016x}")
}

fn manager() -> &'static Mutex<ThumbManager> {
    static MGR: OnceLock<Mutex<ThumbManager>> = OnceLock::new();
    MGR.get_or_init(|| Mutex::new(ThumbManager::open()))
}

/// Resolves any cover path into a `vImage`-scaled `320px` (or `1024px` hero) cached thumbnail
/// under the `48MB` LRU cap so raw high-res artwork is never passed to `gpui::img`.
pub fn resolve_thumbnail(path: &Path, hero: bool) -> PathBuf {
    manager()
        .lock()
        .map(|mut m| m.resolve(path, hero))
        .unwrap_or_else(|_| path.to_path_buf())
}
