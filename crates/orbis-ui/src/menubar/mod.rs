#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos;
mod marquee;

use marquee::{MarqueeState, format_now_playing};
use std::time::Instant;

#[cfg(target_os = "macos")]
use cocoa::base::{id, nil};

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
    strip_cache: Option<macos::StripCache>,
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
            strip_cache: None,
        }
    }

    pub fn sync(
        &mut self,
        enabled: bool,
        is_playing: bool,
        track: Option<(&str, &str)>,
        now: Instant,
    ) {
        let label = track
            .map(|(t, a)| format_now_playing(t, a))
            .unwrap_or_default();
        if !enabled || !is_playing || label.is_empty() {
            self.hide();
            return;
        }
        #[cfg(target_os = "macos")]
        self.sync_macos(label, now);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (label, now);
        }
    }

    pub fn hide(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        self.last_x = -1.0;
        self.needs_paint = false;
        self.state.clear();
        #[cfg(target_os = "macos")]
        {
            self.strip_cache = None;
            unsafe {
                macos::remove_item(&mut self.status_item, &mut self.target);
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_macos(&mut self, label: String, now: Instant) {
        if !self.active || self.status_item == nil {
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
        if self.state.text != label || self.strip_cache.is_none() {
            let (text_w, strip) = unsafe { macos::measure_and_cache_strip(&label) };
            self.strip_cache = strip;
            self.state.set_text(label, text_w, now);
            unsafe {
                macos::set_length(self.status_item, self.state.item_width() + 8.0);
            }
            self.needs_paint = true;
            self.last_x = -1.0;
        }
        let scroll_x = self.state.advance(now);
        if self.needs_paint || (scroll_x - self.last_x).abs() >= 0.45 {
            unsafe {
                macos::paint_item(
                    self.status_item,
                    &self.state,
                    self.strip_cache.as_ref(),
                    scroll_x,
                );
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
