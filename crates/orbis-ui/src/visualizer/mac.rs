// Hosts the visualizer CAMetalLayer through AppKit (objc) and wgpu.
#![allow(unsafe_code)]
use cocoa::base::{NO, YES, id};
use cocoa::foundation::{NSPoint, NSRect, NSSize};
use gpui::{Bounds, Pixels};
use lactea::{Engine, EngineConfig, FrameClock, Transition};
use objc::{class, msg_send, sel, sel_impl};
use orbis_control::CoreHandle;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BLEND_SECS: f64 = 3.0;
/// shortcut: the drawable is capped at ~720p and stretched to fit (MilkDrop is soft anyway), which keeps the
/// shared GPU free for the UI; raise it only if a weak GPU still shows no UI frame drops.
const MAX_PIXELS: f64 = 1280.0 * 720.0;

const QOS_CLASS_UTILITY: u32 = 0x11;
unsafe extern "C" {
    fn pthread_set_qos_class_self_np(qos: u32, relpri: i32) -> i32;
}

struct Shared {
    /// Drawable size packed as `w << 32 | h`; 0 until the overlay has been laid out.
    size: AtomicU64,
    hidden: AtomicBool,
    stop: AtomicBool,
    preset_secs: AtomicU64,
    /// The preset on screen (`Group/name.milk`), bumped through `current_gen` on every change.
    current: Mutex<Option<String>>,
    current_gen: AtomicU64,
}

/// What the user chose in Settings / the titlebar, mirrored to the render thread.
#[derive(Clone, Default)]
pub struct Prefs {
    pub favorites_only: bool,
    pub favorites: Vec<String>,
    pub locked: Option<String>,
}

enum Cmd {
    Prefs(Prefs),
    Next,
    Prev,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    Locked,
    Next,
    Prev,
}

/// Which preset goes on screen next: lock, history (`[` / `]`) and random rotation. Pure, so it is tested
/// without a GPU; the render loop only reads files and calls lactea.
#[derive(Default)]
struct Rotation {
    back: Vec<PathBuf>,
    fwd: Vec<PathBuf>,
    current: Option<PathBuf>,
    /// The lock already attempted: a locked preset that fails to load is not retried every frame.
    lock_tried: Option<String>,
    rng: u64,
}

mod render_loop;
mod rotation;
mod stage;
#[cfg(test)]
mod tests;

pub use stage::Stage;
