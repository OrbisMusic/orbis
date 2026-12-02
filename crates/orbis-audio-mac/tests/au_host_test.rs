//! Runs against Apple's built-in Audio Units, present on every Mac.
#![cfg(target_os = "macos")]

use orbis_audio_mac::{AuInstance, AuRender, list_au_effects};
use orbis_types::AuPluginId;
use std::f32::consts::PI;

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
const LOWPASS: AuPluginId = AuPluginId { kind: code(b"aufx"), subtype: code(b"lpas"), manufacturer: code(b"appl") };
const SR: u32 = 48_000;

fn rms_after(render: &mut AuRender, freq: f32) -> f32 {
    let mut acc = 0.0;
    let mut n = 0;
    for block in 0..40 {
        let (mut l, mut r): (Vec<f32>, Vec<f32>) = (0..512)
            .map(|i| {
                let s = 0.5 * (2.0 * PI * freq * (block * 512 + i) as f32 / SR as f32).sin();
                (s, s)
            })
            .unzip();
        assert!(render.render(&mut l, &mut r), "render failed");
        if block >= 20 {
            acc += l.iter().map(|v| v * v).sum::<f32>();
            n += l.len();
        }
    }
    (acc / n as f32).sqrt()
}

#[test]
fn scan_finds_apple_effects() {
    let all = list_au_effects();
    let lp = all.iter().find(|p| p.id == LOWPASS).expect("AULowpass is part of macOS");
    assert_eq!(lp.manufacturer, "Apple");
    assert!(lp.name.contains("Lowpass"), "{}", lp.name);
}

#[test]
fn lowpass_plugin_filters_audio_and_state_round_trips() {
    let inst = AuInstance::new(LOWPASS, "AULowpass").expect("instantiate");
    let mut render = AuRender::new(inst.clone());
    render.configure(SR).expect("configure");
    let low = rms_after(&mut render, 200.0);
    render.reset();
    let high = rms_after(&mut render, 18_000.0);
    assert!(low > 0.3, "200 Hz should pass, rms {low}");
    assert!(high < low * 0.1, "18 kHz should be cut, rms {high} vs {low}");

    let saved = inst.state().expect("ClassInfo");
    let other = AuInstance::new(LOWPASS, "AULowpass").expect("second instance");
    other.set_state(&saved).expect("restore");
    assert_eq!(other.state().expect("state"), saved);
    assert!(other.set_state(b"not a plist").is_err());
}
