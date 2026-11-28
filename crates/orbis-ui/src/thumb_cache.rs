use image::Limits;
use orbis_db::OrbisStore;
use orbis_library::{ArtworkStore, RgbaImage, scale_rgba_vimage};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub(crate) const MAX_COVER_SRC_BYTES: u64 = 16 * 1024 * 1024;
const MAX_IMAGE_DIM: u32 = 8192;
const MAX_DECODE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;
const MAX_RESOLVED_CACHE: usize = 2048;

struct ThumbManager {
    dir: PathBuf,
    store: Option<ArtworkStore>,
    resolved: HashMap<(PathBuf, bool), PathBuf>,
}

fn ensure_private_dir(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
}

pub(crate) fn read_regular_bounded(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > max_bytes {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut raw = Vec::with_capacity(meta.len().min(max_bytes) as usize);
    file.take(max_bytes + 1).read_to_end(&mut raw).ok()?;
    (raw.len() as u64 <= max_bytes).then_some(raw)
}

pub(crate) fn decode_bounded(raw: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(raw)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
    reader.limits(limits);
    reader.decode().ok()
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

impl ThumbManager {
    fn open() -> Self {
        let dir = OrbisStore::app_support_dir().join("thumbs");
        ensure_private_dir(&dir);
        let store = ArtworkStore::new(&dir).ok().or_else(|| {
            let tmp = std::env::temp_dir().join(format!("orbis-thumbs-{}", std::process::id()));
            ensure_private_dir(&tmp);
            ArtworkStore::new(&tmp).ok()
        });
        Self { dir, store, resolved: HashMap::new() }
    }

    fn record(&mut self, key: (PathBuf, bool), path: PathBuf) {
        if self.resolved.len() >= MAX_RESOLVED_CACHE {
            self.resolved.clear();
        }
        self.resolved.insert(key, path);
    }

    fn resolve(&mut self, src: &Path, hero: bool) -> PathBuf {
        let key = (src.to_path_buf(), hero);
        if let Some(cached) = self.resolved.get(&key)
            && cached.exists()
        {
            return cached.clone();
        }
        let size_px = if hero { 1024 } else { 320 };
        let Some(raw) = read_regular_bounded(src, MAX_COVER_SRC_BYTES) else {
            return src.to_path_buf();
        };
        let hash = blake3::hash(&raw).to_hex().to_string();
        let out_path = self.dir.join(format!("{hash}_{size_px}.png"));
        if out_path.exists() {
            if let Some(bytes) = read_regular_bounded(&out_path, MAX_COVER_SRC_BYTES)
                && let Some(ref mut st) = self.store
            {
                st.insert_lru(format!("{hash}_{size_px}"), bytes);
            }
            self.record(key, out_path.clone());
            return out_path;
        }
        let Some(dyn_img) = decode_bounded(&raw) else { return src.to_path_buf() };
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w <= size_px && h <= size_px {
            if let Some(ref mut st) = self.store {
                st.insert_lru(format!("{hash}_{size_px}"), raw);
            }
            self.record(key, src.to_path_buf());
            return src.to_path_buf();
        }
        let (dw, dh) = fit_square(w, h, size_px);
        let src_buf = RgbaImage { width: w, height: h, pixels: rgba.into_raw() };
        let Ok(scaled) = scale_rgba_vimage(&src_buf, dw, dh) else {
            return src.to_path_buf();
        };
        if let Some(buf) = image::RgbaImage::from_raw(scaled.width, scaled.height, scaled.pixels)
            && atomic_write_png(&self.dir, &out_path, &buf)
        {
            if let Some(bytes) = read_regular_bounded(&out_path, MAX_COVER_SRC_BYTES)
                && let Some(ref mut st) = self.store
            {
                st.insert_lru(format!("{hash}_{size_px}"), bytes);
            }
            self.record(key, out_path.clone());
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
