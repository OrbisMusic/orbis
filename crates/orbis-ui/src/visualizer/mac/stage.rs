// AppKit view and layer setup for the visualizer (objc).
#![allow(unsafe_code)]
use super::render_loop::render_loop;
use super::*;

/// Main-thread handle: owns the native view; the render thread owns every GPU object.
pub struct Stage {
    view: id,
    parent: id,
    shared: Arc<Shared>,
    core: CoreHandle,
    last_frame: Cell<[f64; 4]>,
    tx: Sender<Cmd>,
    sent: RefCell<Option<Prefs>>,
    seen_gen: Cell<u64>,
    /// Flash pill (container, label), created on first use as subviews of `view`.
    hud: Cell<Option<(id, id)>>,
    hud_until: Cell<Option<Instant>>,
}

impl Stage {
    pub fn new(window: &gpui::Window, core: CoreHandle, sample_rate: u32) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(h) = handle.as_raw() else { return None };
        let parent = h.ns_view.as_ptr() as id;
        // SAFETY: `parent` is the live NSView from the window handle (main thread); the view we alloc is released in `Drop`.
        let (view, layer) = unsafe {
            let layer: id = msg_send![class!(CAMetalLayer), layer];
            let view: id = msg_send![class!(NSView), alloc];
            let view: id = msg_send![view, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0))];
            let _: () = msg_send![view, setLayer: layer];
            let _: () = msg_send![view, setWantsLayer: YES];
            let _: () = msg_send![parent, addSubview: view];
            (view, layer)
        };
        let shared = Arc::new(Shared {
            size: AtomicU64::new(0),
            hidden: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            preset_secs: AtomicU64::new(20),
            current: Mutex::new(None),
            current_gen: AtomicU64::new(0),
        });
        let (tx, rx) = std::sync::mpsc::channel();
        // The thread owns one retain on the layer, so it outlives the view when the overlay closes first.
        // SAFETY: `layer` is the CAMetalLayer created above; the render thread releases this retain when it exits.
        let _: id = unsafe { msg_send![layer, retain] };
        let layer_addr = layer as usize; // raw pointers aren't Send
        let sh = Arc::clone(&shared);
        let capture = core.clone();
        let spawned = std::thread::Builder::new().name("orbis-visualizer".into()).spawn(move || {
            // Utility QoS: the scheduler always prefers the UI and audio threads over this one.
            // SAFETY: plain libSystem call that only changes the calling thread's QoS.
            unsafe {
                pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
            }
            if let Err(e) = render_loop(layer_addr, &sh, &rx, core, sample_rate) {
                eprintln!("orbis: visualizer stopped: {e}");
            }
            // SAFETY: balances the retain taken before the spawn; the thread is the only owner of `layer_addr`.
            let _: () = unsafe { msg_send![layer_addr as id, release] };
        });
        if spawned.is_err() {
            // Nothing will release the layer or ever stop capturing: undo everything set up above.
            // SAFETY: the thread never started, so nothing else releases the layer or the view created above.
            unsafe {
                let _: () = msg_send![layer, release];
                let _: () = msg_send![view, removeFromSuperview];
                let _: () = msg_send![view, release];
            }
            return None;
        }
        capture.set_pcm_capture(true);
        Some(Self {
            view,
            parent,
            shared,
            core: capture,
            last_frame: Cell::new([0.0; 4]),
            tx,
            sent: RefCell::new(None),
            seen_gen: Cell::new(0),
            hud: Cell::new(None),
            hud_until: Cell::new(None),
        })
    }

    /// Moves the layer onto the overlay's bounds (GPUI: top-left origin, logical points).
    pub fn place(&self, b: Bounds<Pixels>, scale: f32) {
        let (x, y, w, hgt) =
            (f64::from(f32::from(b.origin.x)), f64::from(f32::from(b.origin.y)), f64::from(f32::from(b.size.width)), f64::from(f32::from(b.size.height)));
        let frame = [x, y, w, hgt];
        if self.last_frame.get() != frame {
            self.last_frame.set(frame);
            // SAFETY: `parent` and `view` stay alive while `self` exists (the view is released only in `Drop`).
            unsafe {
                let flipped: bool = msg_send![self.parent, isFlipped];
                let pb: NSRect = msg_send![self.parent, bounds];
                let ny = if flipped { y } else { pb.size.height - y - hgt };
                let _: () = msg_send![self.view, setFrame: NSRect::new(NSPoint::new(x, ny), NSSize::new(w, hgt))];
            }
        }
        let (mut pw, mut ph) = (w * f64::from(scale), hgt * f64::from(scale));
        let k = (MAX_PIXELS / (pw * ph).max(1.0)).sqrt().min(1.0);
        (pw, ph) = ((pw * k).round().max(1.0), (ph * k).round().max(1.0));
        self.shared.size.store(((pw as u64) << 32) | ph as u64, Ordering::Relaxed);
    }

    pub fn set_preset_secs(&self, secs: u16) {
        self.shared.preset_secs.store(u64::from(secs.max(5)), Ordering::Relaxed);
    }

    /// Sends the prefs when they differ from what the render thread already has (no allocation otherwise).
    pub fn set_prefs(&self, favorites_only: bool, favorites: &[String], locked: Option<&String>) {
        let same = self.sent.borrow().as_ref().is_some_and(|s| s.favorites_only == favorites_only && s.favorites == favorites && s.locked.as_ref() == locked);
        if !same {
            let p = Prefs { favorites_only, favorites: favorites.to_vec(), locked: locked.cloned() };
            *self.sent.borrow_mut() = Some(p.clone());
            let _ = self.tx.send(Cmd::Prefs(p));
        }
    }

    pub fn next(&self) {
        let _ = self.tx.send(Cmd::Next);
    }
    pub fn prev(&self) {
        let _ = self.tx.send(Cmd::Prev);
    }
    pub fn current(&self) -> Option<String> {
        self.shared.current.lock().ok()?.clone()
    }

    /// `true` once per change of the preset on screen (the titlebar label then repaints).
    pub fn take_changed(&self) -> bool {
        let g = self.shared.current_gen.load(Ordering::Relaxed);
        g != self.seen_gen.replace(g)
    }

    /// Shows `text` in a pill at the top of the visualizer for ~1.8s. GPUI toasts sit under this
    /// layer, so feedback for keys pressed while it is open has to be drawn natively.
    pub fn flash(&self, text: &str) {
        use cocoa::foundation::NSString;
        // SAFETY: AppKit calls on the main thread; `self.view` is alive, the pill is retained by its superview and the strings
        // we alloc are released after use.
        unsafe {
            if self.hud.get().is_none() {
                let pill: id = msg_send![class!(NSView), alloc];
                let pill: id = msg_send![pill, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0))];
                let _: () = msg_send![pill, setWantsLayer: YES];
                let layer: id = msg_send![pill, layer];
                let bg: id = msg_send![class!(NSColor), colorWithSRGBRed: 0.0f64 green: 0.0f64 blue: 0.0f64 alpha: 0.62f64];
                let cg: *mut std::ffi::c_void = msg_send![bg, CGColor];
                let _: () = msg_send![layer, setBackgroundColor: cg];
                let _: () = msg_send![layer, setCornerRadius: 14.0f64];
                let empty = NSString::alloc(cocoa::base::nil).init_str("");
                let label: id = msg_send![class!(NSTextField), labelWithString: empty];
                let _: () = msg_send![empty, release];
                let font: id = msg_send![class!(NSFont), systemFontOfSize: 13.0f64 weight: 0.23f64];
                let white: id = msg_send![class!(NSColor), whiteColor];
                let _: () = msg_send![label, setFont: font];
                let _: () = msg_send![label, setTextColor: white];
                let _: () = msg_send![pill, addSubview: label];
                let _: () = msg_send![self.view, addSubview: pill];
                let _: () = msg_send![pill, release];
                self.hud.set(Some((pill, label)));
            }
            let Some((pill, label)) = self.hud.get() else { return };
            let s = NSString::alloc(cocoa::base::nil).init_str(text);
            let _: () = msg_send![label, setStringValue: s];
            let _: () = msg_send![s, release];
            let _: () = msg_send![label, sizeToFit];
            let lf: NSRect = msg_send![label, frame];
            let [_, _, vw, vh] = self.last_frame.get();
            let (w, h) = ((lf.size.width + 32.0).min(vw - 24.0), lf.size.height + 14.0);
            let _: () = msg_send![label, setFrame: NSRect::new(NSPoint::new(16.0, 7.0), NSSize::new(w - 32.0, lf.size.height))];
            // The host view is not flipped: y counts from the bottom.
            let _: () = msg_send![pill, setFrame: NSRect::new(NSPoint::new(((vw - w) / 2.0).max(12.0), vh - h - 20.0), NSSize::new(w, h))];
            let _: () = msg_send![pill, setHidden: NO];
        }
        self.hud_until.set(Some(Instant::now() + Duration::from_millis(1800)));
    }

    /// Hides the flash pill once its time is up; called on every UI tick while the visualizer is open.
    pub fn tick_hud(&self) {
        if self.hud_until.get().is_some_and(|t| Instant::now() >= t) {
            self.hud_until.set(None);
            if let Some((pill, _)) = self.hud.get() {
                // SAFETY: the pill is retained by `self.view`, which `self` keeps alive.
                unsafe {
                    let _: () = msg_send![pill, setHidden: YES];
                }
            }
        }
    }

    pub fn set_hidden(&self, hidden: bool) {
        if self.shared.hidden.swap(hidden, Ordering::Relaxed) != hidden {
            // SAFETY: `self.view` is alive until `Drop`.
            unsafe {
                let _: () = msg_send![self.view, setHidden: if hidden { YES } else { NO }];
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // No join: a preset compile or a drawable wait could stall the UI. The thread sees `stop` within
        // one frame and frees the GPU objects itself; wgpu holds its own retain on the layer until then.
        self.shared.stop.store(true, Ordering::Relaxed);
        self.core.set_pcm_capture(false);
        // SAFETY: `self.view` holds the one retain from `new`; this removes and releases it exactly once.
        unsafe {
            let _: () = msg_send![self.view, removeFromSuperview];
            let _: () = msg_send![self.view, release];
        }
    }
}
