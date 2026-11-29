//! Dock icon follows the playing track's album cover; the app icon comes back when playback stops.
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// The Dock never draws the icon larger than this.
const ICON_PX: u32 = 512;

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
                    std::thread::spawn(move || { let _ = tx.send(thumbnail_png(&p)); });
                    self.pending = Some(rx);
                }
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(png) => { self.pending = None; set_icon(png.as_deref()); }
                Err(TryRecvError::Disconnected) => self.pending = None,
                Err(TryRecvError::Empty) => {}
            }
        }
    }
}

/// Small PNG of the cover, so a 3000px scan costs ~1 MB instead of ~36 MB once decoded.
fn thumbnail_png(path: &Path) -> Option<Vec<u8>> {
    let img = image::open(path).ok()?.thumbnail(ICON_PX, ICON_PX);
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// `None` (or bytes macOS cannot read) restores the bundle icon.
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
fn set_icon(png: Option<&[u8]>) {
    use cocoa::appkit::NSApp;
    use cocoa::base::{id, nil};
    use objc::{class, msg_send, sel, sel_impl};

    unsafe {
        let mut image: id = nil;
        if let Some(bytes) = png {
            let data: id = msg_send![class!(NSData), dataWithBytes: bytes.as_ptr() length: bytes.len()];
            let alloc: id = msg_send![class!(NSImage), alloc];
            image = msg_send![alloc, initWithData: data];
        }
        let _: () = msg_send![NSApp(), setApplicationIconImage: image];
        if image != nil { let _: () = msg_send![image, release]; }
    }
}

#[cfg(not(target_os = "macos"))]
fn set_icon(_png: Option<&[u8]>) {}

#[cfg(test)]
mod tests {
    #[test]
    fn thumbnail_caps_size_and_rejects_missing_file() {
        let dir = std::env::temp_dir().join(format!("orbis-dock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("cover.png");
        image::RgbaImage::new(2000, 1000).save(&p).unwrap();
        let png = super::thumbnail_png(&p).unwrap();
        let t = image::load_from_memory(&png).unwrap();
        assert_eq!((t.width(), t.height()), (512, 256));
        assert!(super::thumbnail_png(&dir.join("missing.jpg")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
