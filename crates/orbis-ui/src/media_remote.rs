//! Media keys, Control Center and AirPods buttons: `MPRemoteCommandCenter` targets that queue commands for `on_tick`.
// Registers MPRemoteCommandCenter targets through objc.
#![allow(unsafe_code)]

use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub enum RemoteCmd {
    Play,
    Pause,
    Toggle,
    Next,
    Prev,
    Seek(f64),
}

struct Chan {
    tx: async_channel::Sender<RemoteCmd>,
    rx: async_channel::Receiver<RemoteCmd>,
    wake: async_channel::Sender<()>,
}

static CHAN: OnceLock<Chan> = OnceLock::new();

fn push(cmd: RemoteCmd) {
    if let Some(c) = CHAN.get() {
        let _ = c.tx.try_send(cmd);
        let _ = c.wake.try_send(());
    }
}

/// Registers the handlers once; `wake` nudges the tick loop, which sleeps while paused.
pub fn install(wake: async_channel::Sender<()>) {
    let (tx, rx) = async_channel::unbounded();
    if CHAN.set(Chan { tx, rx, wake }).is_err() {
        return;
    }
    #[cfg(target_os = "macos")]
    macos::register();
}

impl crate::state::OrbisApp {
    /// Returns true when a command ran, so the caller repaints.
    pub(crate) fn apply_media_remote(&mut self) -> bool {
        let mut ran = false;
        while let Some(cmd) = CHAN.get().and_then(|c| c.rx.try_recv().ok()) {
            ran = true;
            match cmd {
                RemoteCmd::Play if !self.is_playing() => self.toggle_play(),
                RemoteCmd::Pause if self.is_playing() => self.toggle_play(),
                RemoteCmd::Play | RemoteCmd::Pause => {}
                RemoteCmd::Toggle => self.toggle_play(),
                RemoteCmd::Next => self.move_track(1, false),
                RemoteCmd::Prev => self.move_track(-1, false),
                RemoteCmd::Seek(sec) => self.seek_to(sec),
            }
        }
        ran
    }
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos {
    use super::{RemoteCmd, push};
    use cocoa::base::{id, nil};
    use objc::declare::ClassDecl;
    use objc::runtime::{Class, Object, Sel, YES};
    use objc::{class, msg_send, sel, sel_impl};

    #[link(name = "MediaPlayer", kind = "framework")]
    unsafe extern "C" {}

    /// `MPRemoteCommandHandlerStatusSuccess`.
    const OK: isize = 0;

    macro_rules! handler {
        ($name:ident, $cmd:expr) => {
            extern "C" fn $name(_this: &Object, _cmd: Sel, _event: id) -> isize {
                push($cmd);
                OK
            }
        };
    }
    handler!(on_play, RemoteCmd::Play);
    handler!(on_pause, RemoteCmd::Pause);
    handler!(on_toggle, RemoteCmd::Toggle);
    handler!(on_next, RemoteCmd::Next);
    handler!(on_prev, RemoteCmd::Prev);

    extern "C" fn on_seek(_this: &Object, _cmd: Sel, event: id) -> isize {
        if event != nil {
            // SAFETY: MediaPlayer sends this action only with an MPChangePlaybackPositionCommandEvent, checked non-nil.
            let pos: f64 = unsafe { msg_send![event, positionTime] };
            push(RemoteCmd::Seek(pos));
        }
        OK
    }

    pub(super) fn register() {
        let Some(center_cls) = Class::get("MPRemoteCommandCenter") else { return };
        let Some(mut decl) = ClassDecl::new("OrbisRemoteCommandTarget", class!(NSObject)) else { return };
        type H = extern "C" fn(&Object, Sel, id) -> isize;
        // SAFETY: each handler is an `extern "C"` fn whose signature matches the `v@:@`-style action it is added for.
        unsafe {
            decl.add_method(sel!(orbisPlay:), on_play as H);
            decl.add_method(sel!(orbisPause:), on_pause as H);
            decl.add_method(sel!(orbisToggle:), on_toggle as H);
            decl.add_method(sel!(orbisNext:), on_next as H);
            decl.add_method(sel!(orbisPrev:), on_prev as H);
            decl.add_method(sel!(orbisSeek:), on_seek as H);
        }
        let target_cls = decl.register();
        // SAFETY: messages to the registered target class and the shared command center, both checked non-nil;
        // the selectors are MPRemoteCommandCenter's documented command getters.
        unsafe {
            // Never released: the handlers stay registered for the app's lifetime.
            let target: id = msg_send![target_cls, new];
            let center: id = msg_send![center_cls, sharedCommandCenter];
            if center == nil || target == nil {
                return;
            }
            let bind = |getter: Sel, action: Sel| {
                let command: id = msg_send![center, performSelector: getter];
                if command != nil {
                    let _: () = msg_send![command, setEnabled: YES];
                    let _: () = msg_send![command, addTarget: target action: action];
                }
            };
            bind(sel!(playCommand), sel!(orbisPlay:));
            bind(sel!(pauseCommand), sel!(orbisPause:));
            bind(sel!(togglePlayPauseCommand), sel!(orbisToggle:));
            bind(sel!(nextTrackCommand), sel!(orbisNext:));
            bind(sel!(previousTrackCommand), sel!(orbisPrev:));
            bind(sel!(changePlaybackPositionCommand), sel!(orbisSeek:));
        }
    }
}
