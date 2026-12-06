// wgpu surface from a raw CAMetalLayer pointer.
#![allow(unsafe_code)]
use super::*;

/// wgpu's native futures are ready on the first poll; anything else means the GPU said no.
fn ready<F: std::future::Future>(f: F) -> Option<F::Output> {
    let mut f = std::pin::pin!(f);
    match f.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(v) => Some(v),
        std::task::Poll::Pending => None,
    }
}

pub(super) fn render_loop(layer_addr: usize, sh: &Shared, rx: &Receiver<Cmd>, core: CoreHandle, sample_rate: u32) -> Result<(), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::METAL, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    // SAFETY: `layer_addr` is a CAMetalLayer this thread holds a retain on until `render_loop` returns, so it outlives the surface.
    let surface = unsafe { instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer_addr as *mut _)) }.map_err(|e| e.to_string())?;
    let adapter = ready(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: Some(&surface),
        ..Default::default()
    }))
    .ok_or("adapter pending")?
    .map_err(|e| e.to_string())?;
    let (device, queue) = ready(adapter.request_device(&Default::default())).ok_or("device pending")?.map_err(|e| e.to_string())?;
    let mut config = surface.get_default_config(&adapter, 64, 64).ok_or("surface unsupported")?;
    config.format = config.format.remove_srgb_suffix();
    config.present_mode = wgpu::PresentMode::Fifo;
    let mut engine = Engine::new(
        &device,
        &queue,
        EngineConfig {
            width: 64,
            height: 64,
            output_format: config.format,
            sample_rate: sample_rate.max(8_000),
            preset_duration: sh.preset_secs.load(Ordering::Relaxed) as f64,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    engine.load_idle_preset().map_err(|e| e.to_string())?;

    let started = Instant::now();
    let (mut frame, mut cursor, mut pcm) = (0_u32, 0_u64, Vec::new());
    let mut next_switch = 0.0_f64;
    let mut configured = 0_u64;
    let mut list: Vec<PathBuf> = Vec::new();
    let root = crate::visualizer::presets::root();
    let mut prefs = Prefs::default();
    let mut rot = Rotation { rng: started.elapsed().as_nanos() as u64 | 1, ..Default::default() };
    let mut seen_gen = u64::MAX;
    let mut preset_rx: Option<Receiver<Vec<PathBuf>>> = None;
    // Drop audio queued before the overlay opened.
    core.meter_pcm_since(&mut cursor, &mut pcm);
    pcm.clear();
    while !sh.stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(16));
        let size = sh.size.load(Ordering::Relaxed);
        if size == 0 || sh.hidden.load(Ordering::Relaxed) {
            // Covered or minimized: wake rarely instead of 62 times a second (the overlay reappears within this).
            std::thread::sleep(Duration::from_millis(234));
            continue;
        }
        if size != configured {
            configured = size;
            (config.width, config.height) = ((size >> 32) as u32, size as u32);
            surface.configure(&device, &config);
            engine.resize(config.width, config.height).map_err(|e| e.to_string())?;
        }
        core.meter_pcm_since(&mut cursor, &mut pcm);
        if !pcm.is_empty() {
            engine.push_pcm_f32(&pcm, 2);
            pcm.clear();
        }
        let time = started.elapsed().as_secs_f64();
        // Rescan off this thread whenever Settings (or the first-run seed) changed the installed groups.
        let generation = crate::visualizer::presets::generation();
        if generation != seen_gen && preset_rx.is_none() {
            seen_gen = generation;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                if crate::visualizer::presets::seed_defaults() {
                    crate::visualizer::presets::run_pending();
                }
                let _ = tx.send(crate::visualizer::presets::list());
            });
            preset_rx = Some(rx);
        }
        if let Some(l) = preset_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            let first = list.is_empty();
            list = l;
            preset_rx = None;
            if first {
                next_switch = 0.0;
            }
        }
        let mut want = None;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Prefs(p) => {
                    want = rot.on_prefs(&prefs, &p, &root).or(want);
                    prefs = p;
                }
                Cmd::Next => want = Some(Pick::Next),
                Cmd::Prev => want = Some(Pick::Prev),
            }
        }
        let want = want.or_else(|| rot.due(&prefs, time >= next_switch, !list.is_empty()));
        if let Some(pick) = want {
            next_switch = time + sh.preset_secs.load(Ordering::Relaxed) as f64;
            // A preset lactea can't read or compile keeps the current one running; the next slot tries another.
            if let Some(path) = rot.path(pick, &prefs, &root, &list)
                && let Ok(bytes) = std::fs::read(&path)
                && engine
                    .load_preset(&bytes, &path.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default(), Transition::Soft { seconds: BLEND_SECS })
                    .is_ok()
            {
                let rel = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().into_owned();
                if let Ok(mut c) = sh.current.lock() {
                    *c = Some(rel);
                }
                sh.current_gen.fetch_add(1, Ordering::Relaxed);
                rot.landed(pick, path);
            }
        }
        let tex = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                configured = 0;
                continue;
            }
            _ => continue,
        };
        let target = tex.texture.create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        engine.render(&mut enc, &target, FrameClock { time, frame });
        queue.submit([enc.finish()]);
        queue.present(tex);
        frame = frame.wrapping_add(1);
    }
    Ok(())
}
