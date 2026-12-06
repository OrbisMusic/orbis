use super::extract_interleaved;
use symphonia::core::audio::{AudioBuffer, AudioBufferRef, Channels, Signal, SignalSpec};

#[test]
fn five_one_folds_to_stereo_without_lfe() {
    let layout = Channels::FRONT_LEFT | Channels::FRONT_RIGHT | Channels::FRONT_CENTRE | Channels::LFE1 | Channels::REAR_LEFT | Channels::REAR_RIGHT;
    let mut buf = AudioBuffer::<f32>::new(1, SignalSpec::new(48_000, layout));
    buf.render_reserved(Some(1));
    for (i, v) in [0.1, 0.2, 0.3, 0.9, 0.4, 0.5].into_iter().enumerate() {
        buf.chan_mut(i)[0] = v;
    }
    let mut out = Vec::new();
    extract_interleaved(&mut None, &mut None, AudioBufferRef::F32(std::borrow::Cow::Borrowed(&buf)), &mut out);
    let h = std::f32::consts::FRAC_1_SQRT_2;
    let [l, r] = out[0];
    let peak = 1.0 + 2.0 * h; // the downmix is divided by its largest gain sum so it cannot clip
    assert!((l - (0.1 + h * (0.3 + 0.4)) / peak).abs() < 1e-6 && (r - (0.2 + h * (0.3 + 0.5)) / peak).abs() < 1e-6, "{l} {r}");
}

#[test]
fn empty_stereo_packet_yields_no_frames() {
    let buf = AudioBuffer::<f32>::new(0, SignalSpec::new(44_100, Channels::FRONT_LEFT | Channels::FRONT_RIGHT));
    let mut out = vec![[1.0, 1.0]];
    extract_interleaved(&mut None, &mut None, AudioBufferRef::F32(std::borrow::Cow::Borrowed(&buf)), &mut out);
    assert!(out.is_empty());
}
