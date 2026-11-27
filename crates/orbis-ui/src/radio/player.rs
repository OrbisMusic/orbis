//! Lightweight native macOS AVFoundation live HTTP/HTTPS radio stream player.
#![allow(unexpected_cfgs)]

#[cfg(target_os = "macos")]
use cocoa::base::{id, nil};
#[cfg(target_os = "macos")]
use cocoa::foundation::{NSAutoreleasePool, NSString};
#[cfg(target_os = "macos")]
use objc::{class, msg_send, sel, sel_impl};

#[cfg(target_os = "macos")]
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "macos")]
const AV_STATUS_FAILED: isize = 2;

#[derive(Default)]
pub struct LiveRadioPlayer {
    #[cfg(target_os = "macos")]
    av_player: Option<id>,
    active_station_id: Option<String>,
    active_station_name: Option<String>,
    active_station_meta: Option<String>,
}

impl LiveRadioPlayer {
    pub fn active_id(&self) -> Option<&str> {
        self.active_station_id.as_deref()
    }

    pub fn active_name(&self) -> Option<&str> {
        self.active_station_name.as_deref()
    }

    pub fn active_meta(&self) -> Option<&str> {
        self.active_station_meta.as_deref()
    }

    pub fn is_playing(&self) -> bool {
        self.active_station_id.is_some()
    }

    #[cfg(target_os = "macos")]
    pub fn play(&mut self, station_id: String, name: String, meta: String, url: &str, volume: f32) -> bool {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://"))
            || trimmed.chars().any(char::is_whitespace)
        {
            return false;
        }
        self.stop();
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let ns_str = NSString::alloc(nil).init_str(trimmed);
            let ns_url: id = msg_send![class!(NSURL), URLWithString: ns_str];
            let _: () = msg_send![ns_str, release];
            if ns_url == nil {
                let _: () = msg_send![pool, drain];
                return false;
            }
            let player: id = msg_send![class!(AVPlayer), playerWithURL: ns_url];
            if player == nil {
                let _: () = msg_send![pool, drain];
                return false;
            }
            let _: id = msg_send![player, retain];
            let _: () = msg_send![player, setVolume: volume.clamp(0.0, 1.0)];
            let _: () = msg_send![player, play];
            let _: () = msg_send![pool, drain];
            self.av_player = Some(player);
            self.active_station_id = Some(station_id);
            self.active_station_name = Some(name);
            self.active_station_meta = Some(meta);
        }
        true
    }

    #[cfg(not(target_os = "macos"))]
    pub fn play(&mut self, station_id: String, name: String, meta: String, url: &str, _volume: f32) -> bool {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://"))
            || trimmed.chars().any(char::is_whitespace)
        {
            return false;
        }
        self.active_station_id = Some(station_id);
        self.active_station_name = Some(name);
        self.active_station_meta = Some(meta);
        true
    }

    /// Polls AVPlayer/AVPlayerItem health; if the stream failed, stops playback and returns the station name.
    pub fn poll_failed(&mut self) -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            let player = self.av_player?;
            let failed = unsafe {
                let p_status: isize = msg_send![player, status];
                let item: id = msg_send![player, currentItem];
                let i_status: isize = if item != nil { msg_send![item, status] } else { 0 };
                p_status == AV_STATUS_FAILED || i_status == AV_STATUS_FAILED
            };
            if failed {
                let name = self.active_station_name.clone().unwrap_or_default();
                self.stop();
                return Some(name);
            }
        }
        None
    }

    pub fn set_volume(&self, volume: f32) {
        #[cfg(target_os = "macos")]
        if let Some(player) = self.av_player {
            unsafe {
                let _: () = msg_send![player, setVolume: volume.clamp(0.0, 1.0)];
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = volume;
    }

    pub fn stop(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(player) = self.av_player.take() {
            unsafe {
                let _: () = msg_send![player, pause];
                let _: () = msg_send![player, release];
            }
        }
        self.active_station_id = None;
        self.active_station_name = None;
        self.active_station_meta = None;
    }
}

impl Drop for LiveRadioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}
