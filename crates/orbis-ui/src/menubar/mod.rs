// Owns the NSStatusItem through AppKit (objc).
#![allow(unsafe_code)]
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos;
mod marquee;

use marquee::{MarqueeState, format_now_playing};
use std::time::Instant;

#[cfg(target_os = "macos")]
use cocoa::base::{BOOL, NO, id, nil};
#[cfg(target_os = "macos")]
use objc::{class, msg_send, sel, sel_impl};

#[cfg(target_os = "macos")]
enum StripSlot {
    Empty,
    Ready(macos::StripCache),
    Failed,
}

#[cfg(target_os = "macos")]
#[allow(unexpected_cfgs)]
fn is_main_thread() -> bool {
    // SAFETY: class message with no arguments, valid on any thread.
    let ok: BOOL = unsafe { msg_send![class!(NSThread), isMainThread] };
    ok != NO
}

/// Text for the status item, or `None` to hide it.
pub fn status_label(enabled: bool, is_playing: bool, label: String, force: bool) -> Option<String> {
    let has_track = is_playing && !label.is_empty();
    match (enabled && has_track, force) {
        (true, _) => Some(label),
        (false, true) if has_track => Some(label),
        (false, true) => Some("Orbis".to_string()),
        (false, false) => None,
    }
}

pub struct MenuBarMarquee {
    state: MarqueeState,
    active: bool,
    last_x: f64,
    needs_paint: bool,
    #[cfg(target_os = "macos")]
    status_item: id,
    #[cfg(target_os = "macos")]
    target: id,
    #[cfg(target_os = "macos")]
    strip_cache: StripSlot,
}

impl Default for MenuBarMarquee {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuBarMarquee {
    pub fn new() -> Self {
        Self {
            state: MarqueeState::new(),
            active: false,
            last_x: -1.0,
            needs_paint: false,
            #[cfg(target_os = "macos")]
            status_item: nil,
            #[cfg(target_os = "macos")]
            target: nil,
            #[cfg(target_os = "macos")]
            strip_cache: StripSlot::Empty,
        }
    }

    /// `force` keeps the item up (as "Orbis" when idle) so desktop widgets always have a way back to the app.
    pub fn sync(&mut self, enabled: bool, is_playing: bool, track: Option<(&str, &str)>, force: bool, now: Instant) {
        let label = track.map(|(t, a)| format_now_playing(t, a)).unwrap_or_default();
        let Some(label) = status_label(enabled, is_playing, label, force) else {
            self.hide();
            return;
        };
        #[cfg(target_os = "macos")]
        self.sync_macos(label, now);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (label, now);
        }
    }

    /// True while the shown title overflows and scrolls, the only time it needs ~30Hz syncs.
    pub fn is_scrolling(&self) -> bool {
        self.active && self.state.is_scrolling()
    }

    pub fn hide(&mut self) {
        if !self.active {
            return;
        }
        #[cfg(target_os = "macos")]
        if !is_main_thread() {
            return;
        }
        self.active = false;
        self.last_x = -1.0;
        self.needs_paint = false;
        self.state.clear();
        #[cfg(target_os = "macos")]
        {
            self.strip_cache = StripSlot::Empty;
            // SAFETY: main thread (checked above); `remove_item` nils both ids, so they are released once.
            unsafe {
                macos::remove_item(&mut self.status_item, &mut self.target);
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_macos(&mut self, label: String, now: Instant) {
        if !is_main_thread() {
            return;
        }
        if !self.active || self.status_item == nil {
            // SAFETY: main thread (checked above); the new item and target are owned by `self` until `hide`.
            unsafe {
                let (item, target) = macos::create_item();
                self.status_item = item;
                self.target = target;
            }
            self.active = self.status_item != nil;
            self.needs_paint = true;
            if !self.active {
                return;
            }
        }
        if self.state.text != label || matches!(self.strip_cache, StripSlot::Empty) {
            // SAFETY: main thread (checked above); only AppKit text drawing into an owned bitmap.
            let (text_w, strip) = unsafe { macos::measure_and_cache_strip(&label) };
            self.strip_cache = match strip {
                Some(cache) => StripSlot::Ready(cache),
                None => StripSlot::Failed,
            };
            self.state.set_text(label, text_w, now);
            // SAFETY: main thread; `self.status_item` is the live item created above.
            unsafe {
                macos::set_length(self.status_item, self.state.item_width() + 8.0);
            }
            self.needs_paint = true;
            self.last_x = -1.0;
        }
        let StripSlot::Ready(ref cache) = self.strip_cache else { return };
        let scroll_x = self.state.advance(now);
        if self.needs_paint || (scroll_x - self.last_x).abs() >= 0.45 {
            // SAFETY: main thread; `self.status_item` is the live item and `cache` the strip measured for it.
            unsafe {
                macos::paint_item(self.status_item, &self.state, Some(cache), scroll_x);
            }
            self.last_x = scroll_x;
            self.needs_paint = false;
        }
    }
}

impl Drop for MenuBarMarquee {
    fn drop(&mut self) {
        self.hide();
    }
}
