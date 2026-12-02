//! Lightweight native macOS AVFoundation live HTTP/HTTPS radio stream player.
#![allow(unexpected_cfgs)]
// Plays HTTP radio through AVFoundation (objc).
#![allow(unsafe_code)]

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

/// How a station started.
pub enum RadioStart {
    Playing,
    /// An Ogg stream, opened: it plays once `orbis-control` opens an output for it (`QueryRequest::LiveRadio`), and
    /// `finish_live` then makes it the active station.
    Live(Box<dyn std::io::Read + Send + Sync>),
}

/// Why a station did not start.
pub enum RadioPlayError {
    InvalidUrl,
    /// The URL is fine but no audio output could be opened (e.g. the device is held exclusively).
    Output,
}

#[derive(Default)]
pub struct LiveRadioPlayer {
    #[cfg(target_os = "macos")]
    av_player: Option<id>,
    /// Ogg FLAC/Vorbis stations, which AVPlayer cannot open.
    live: Option<orbis_types::local_work::LiveRadio>,
    /// The Ogg station waiting for its output: `(id, name, meta)`.
    pending_live: Option<(String, String, String)>,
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
    pub fn play(&mut self, station_id: String, name: String, meta: String, url: &str, volume: f32) -> Result<RadioStart, RadioPlayError> {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) || trimmed.chars().any(char::is_whitespace) {
            return Err(RadioPlayError::InvalidUrl);
        }
        self.stop();
        if is_ogg_stream(trimmed) {
            let Ok(reader) = orbis_catalog::open_live_stream(trimmed) else { return Err(RadioPlayError::Output) };
            self.pending_live = Some((station_id, name, meta));
            return Ok(RadioStart::Live(Box::new(reader)));
        }
        // SAFETY: Foundation/AVFoundation messages with receivers checked non-nil; the player is retained here and
        // released once in `stop`, and every early return drains the pool.
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let ns_str = NSString::alloc(nil).init_str(trimmed);
            let ns_url: id = msg_send![class!(NSURL), URLWithString: ns_str];
            let _: () = msg_send![ns_str, release];
            if ns_url == nil {
                let _: () = msg_send![pool, drain];
                return Err(RadioPlayError::InvalidUrl);
            }
            let player: id = msg_send![class!(AVPlayer), playerWithURL: ns_url];
            if player == nil {
                let _: () = msg_send![pool, drain];
                return Err(RadioPlayError::InvalidUrl);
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
        Ok(RadioStart::Playing)
    }

    #[cfg(not(target_os = "macos"))]
    pub fn play(&mut self, station_id: String, name: String, meta: String, url: &str, _volume: f32) -> Result<RadioStart, RadioPlayError> {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) || trimmed.chars().any(char::is_whitespace) {
            return Err(RadioPlayError::InvalidUrl);
        }
        self.active_station_id = Some(station_id);
        self.active_station_name = Some(name);
        self.active_station_meta = Some(meta);
        Ok(RadioStart::Playing)
    }

    /// The output for the Ogg station `id` opened (`Some`) or not: `Some(true)` once it plays, `Some(false)` when it
    /// cannot, `None` when the station was stopped or replaced meanwhile.
    pub fn finish_live(&mut self, id: &str, live: Option<orbis_types::local_work::LiveRadio>) -> Option<bool> {
        let (station_id, name, meta) = self.pending_live.take_if(|(pending, ..)| pending.as_str() == id)?;
        let Some(live) = live else { return Some(false) };
        self.live = Some(live);
        self.active_station_id = Some(station_id);
        self.active_station_name = Some(name);
        self.active_station_meta = Some(meta);
        Some(true)
    }

    /// Polls AVPlayer/AVPlayerItem health; if the stream failed, stops playback and returns the station name.
    pub fn poll_failed(&mut self) -> Option<String> {
        if self.live.as_ref().is_some_and(orbis_types::local_work::LiveRadio::failed) {
            let name = self.active_station_name.clone().unwrap_or_default();
            self.stop();
            return Some(name);
        }
        #[cfg(target_os = "macos")]
        {
            let player = self.av_player?;
            // SAFETY: `player` is the AVPlayer retained in `play`, alive until `stop` releases it; the item is nil-checked.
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
        if let Some(live) = &self.live {
            live.set_volume(volume);
        }
        #[cfg(target_os = "macos")]
        if let Some(player) = self.av_player {
            // SAFETY: `player` is the AVPlayer retained in `play`, alive until `stop` releases it.
            unsafe {
                let _: () = msg_send![player, setVolume: volume.clamp(0.0, 1.0)];
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = volume;
    }

    pub fn stop(&mut self) {
        self.live = None;
        self.pending_live = None;
        #[cfg(target_os = "macos")]
        if let Some(player) = self.av_player.take() {
            // SAFETY: `take` hands over the one retain from `play`, so this release balances it exactly once.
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

/// Ogg-wrapped streams (Radio Paradise `…-flac`, `.flac`, `.ogg`/`.oga`) go to the native decoder.
fn is_ogg_stream(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    ["flac", ".ogg", ".oga"].iter().any(|ext| path.ends_with(ext))
}

#[cfg(test)]
mod tests {
    use super::is_ogg_stream;

    #[test]
    fn routes_only_ogg_flac_streams_to_the_native_decoder() {
        assert!(is_ogg_stream("https://stream.radioparadise.com/mellow-flac"));
        assert!(is_ogg_stream("https://x.fm/live.FLAC?token=1"));
        assert!(is_ogg_stream("https://x.fm/live.ogg"));
        assert!(!is_ogg_stream("https://stream.radioparadise.com/aac-320"));
        assert!(!is_ogg_stream("https://x.fm/stream.mp3?f=flac"));
    }
}
