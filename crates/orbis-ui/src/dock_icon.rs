//! Dock icon follows the playing track's album cover; the app icon comes back when playback stops.
// Sets the Dock icon through AppKit (objc).
#![allow(unsafe_code)]
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// The Dock never draws the icon larger than this.
const ICON_PX: u32 = 512;
/// Apple's icon grid: the body fills 824/1024 of the canvas, so the disc sits at the same size as other Dock icons.
const DISC_PX: u32 = ICON_PX * 824 / 1024;

#[derive(Default)]
pub struct DockIcon {
    shown: Option<PathBuf>,
    pending: Option<Receiver<Option<Vec<u8>>>>,
}

impl DockIcon {
    /// Main thread only. The cover is decoded off-thread; the result is picked up on a later tick
    /// (ticks keep running while playing, which is the only time a cover is shown).
    pub fn sync(&mut self, cover: Option<&Path>) {
        if self.shown.as_deref() != cover {
            self.shown = cover.map(Path::to_path_buf);
            // Dropping an older receiver discards a stale decode still in flight.
            self.pending = None;
            match cover {
                None => set_icon(None),
                Some(p) => {
                    let (tx, rx) = mpsc::channel();
                    let p = p.to_path_buf();
                    std::thread::spawn(move || {
                        let _ = tx.send(thumbnail_png(&p));
                    });
                    self.pending = Some(rx);
                }
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(png) => {
                    self.pending = None;
                    set_icon(png.as_deref());
                }
                Err(TryRecvError::Disconnected) => self.pending = None,
                Err(TryRecvError::Empty) => {}
            }
        }
    }
}

/// Small round PNG of the cover, so a 3000px scan costs ~1 MB instead of ~36 MB once decoded.
fn thumbnail_png(path: &Path) -> Option<Vec<u8>> {
    let img = image::open(path).ok()?;
    let side = img.width().min(img.height());
    let disc = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side).thumbnail_exact(DISC_PX, DISC_PX).to_rgba8();
    let mut canvas = image::RgbaImage::new(ICON_PX, ICON_PX);
    let (r, pad) = (DISC_PX as f32 / 2.0, (ICON_PX - DISC_PX) / 2);
    for (x, y, px) in disc.enumerate_pixels() {
        let d = ((x as f32 + 0.5 - r).powi(2) + (y as f32 + 0.5 - r).powi(2)).sqrt();
        // 1px anti-aliased edge.
        let cover = (r - d + 0.5).clamp(0.0, 1.0);
        let mut p = *px;
        p[3] = (f32::from(p[3]) * cover).round() as u8;
        canvas.put_pixel(x + pad, y + pad, p);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    canvas.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// `None` (or bytes macOS cannot read) restores the bundle icon.
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
fn set_icon(png: Option<&[u8]>) {
    use cocoa::appkit::NSApp;
    use cocoa::base::{id, nil};
    use objc::{class, msg_send, sel, sel_impl};

    // SAFETY: `bytes` outlives the call (NSData copies them); the NSImage we alloc is released after AppKit retains
    // it, and a nil image is AppKit's documented way to restore the bundle icon.
    unsafe {
        let mut image: id = nil;
        if let Some(bytes) = png {
            let data: id = msg_send![class!(NSData), dataWithBytes: bytes.as_ptr() length: bytes.len()];
            let alloc: id = msg_send![class!(NSImage), alloc];
            image = msg_send![alloc, initWithData: data];
        }
        let _: () = msg_send![NSApp(), setApplicationIconImage: image];
        if image != nil {
            let _: () = msg_send![image, release];
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn set_icon(_png: Option<&[u8]>) {}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    #[test]
    fn thumbnail_is_round_square_icon_and_rejects_missing_file() {
        let dir = std::env::temp_dir().join(format!("orbis-dock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("cover.png");
        image::RgbaImage::from_pixel(2000, 1000, image::Rgba([200, 10, 10, 255])).save(&p).unwrap();
        let png = super::thumbnail_png(&p).unwrap();
        let t = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(t.dimensions(), (512, 512));
        assert_eq!(t.get_pixel(256, 256)[3], 255, "centre opaque");
        assert_eq!(t.get_pixel(60, 60)[3], 0, "outside the disc transparent");
        assert_eq!(t.get_pixel(256, 51)[3], 255, "top of disc reaches Apple's grid");
        assert!(super::thumbnail_png(&dir.join("missing.jpg")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
