use super::*;

pub(crate) fn open_cpal_stream(
    dev: &cpal::Device,
    tel_cb: Arc<SharedTelemetry>,
    mut consumer: rtrb::Consumer<RingFrame>,
) -> Option<(cpal::Stream, u32)> {
    let default_cfg = dev.default_output_config().ok()?;
    let device_rate = default_cfg.sample_rate().0;
    let out_channels = usize::from(default_cfg.channels()).max(1);
    let cfg = default_cfg.into();
    let stream = dev
        .build_output_stream(
            &cfg,
            move |data: &mut [f32], _| {
                let want_gen = tel_cb.active_gen.load(Ordering::Acquire);
                while let Ok((g, _)) = consumer.peek() {
                    if *g != want_gen {
                        let _ = consumer.pop();
                    } else {
                        break;
                    }
                }
                if !tel_cb.playing.load(Ordering::Relaxed)
                    || tel_cb.hal_direct_active.load(Ordering::Acquire)
                {
                    data.fill(0.0);
                    return;
                }
                for frame in data.chunks_mut(out_channels) {
                    let [l, r] = loop {
                        match consumer.pop() {
                            Ok((g, pair)) if g == want_gen => break pair,
                            Ok(_) => continue,
                            Err(_) => break [0.0, 0.0],
                        }
                    };
                    if let Some(s0) = frame.get_mut(0) {
                        *s0 = l;
                    }
                    if let Some(s1) = frame.get_mut(1) {
                        *s1 = r;
                    }
                    for extra in frame.iter_mut().skip(2) {
                        *extra = 0.0;
                    }
                }
            },
            |_| {},
            None,
        )
        .ok()?;
    let _ = stream.play();
    Some((stream, device_rate))
}
