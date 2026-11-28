use super::{TARGET_SAMPLE_RATE, encode_pcm16_wav, validate_ptt_input_isolation};
use anyhow::{Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use orbis_types::AudioTargetInfo;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

/// Selects a dedicated non-Bluetooth microphone isolated from the active output DAC.
pub fn select_isolated_input_device(
    active_output: &AudioTargetInfo,
) -> Result<(cpal::Device, String)> {
    let host = cpal::default_host();
    if let Some(def) = host.default_input_device()
        && let Ok(name) = def.name()
        && validate_ptt_input_isolation(&name, active_output).safe
    {
        return Ok((def, name));
    }
    for dev in host.input_devices()? {
        if let Ok(name) = dev.name()
            && validate_ptt_input_isolation(&name, active_output).safe
        {
            return Ok((dev, name));
        }
    }
    bail!(
        "No isolated non-Bluetooth microphone found (Bluetooth HFP inputs are blocked to protect DAC/A2DP)"
    )
}

/// Records microphone audio via `cpal` from an isolated non-BT input and returns `(device_name, 16kHz mono WAV)`.
pub fn record_isolated_wav(
    active_output: &AudioTargetInfo,
    stop: Arc<AtomicBool>,
    max_duration: Duration,
) -> Result<(String, Vec<u8>)> {
    let (device, dev_name) = select_isolated_input_device(active_output)?;
    let cfg = device.default_input_config()?;
    let src_rate = cfg.sample_rate().0.max(8_000);
    let ch = usize::from(cfg.channels().max(1));
    let cap = (src_rate as usize).saturating_mul(16);
    let buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(src_rate as usize * 4)));
    let (b, st, sc) = (
        buf.clone(),
        stop.clone(),
        cpal::StreamConfig::from(cfg.clone()),
    );

    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &sc,
            move |d: &[f32], _| push_mono(&b, &st, d, ch, cap),
            |_| {},
            None,
        )?,
        cpal::SampleFormat::I16 => device.build_input_stream(
            &sc,
            move |d: &[i16], _| {
                let f: Vec<f32> = d.iter().map(|&s| f32::from(s) / 32768.0).collect();
                push_mono(&b, &st, &f, ch, cap);
            },
            |_| {},
            None,
        )?,
        cpal::SampleFormat::U16 => device.build_input_stream(
            &sc,
            move |d: &[u16], _| {
                let f: Vec<f32> = d
                    .iter()
                    .map(|&s| (f32::from(s) - 32768.0) / 32768.0)
                    .collect();
                push_mono(&b, &st, &f, ch, cap);
            },
            |_| {},
            None,
        )?,
        other => bail!("Unsupported microphone sample format: {other:?}"),
    };

    stream.play()?;
    let started = Instant::now();
    while !stop.load(Ordering::Relaxed) && started.elapsed() < max_duration {
        std::thread::sleep(Duration::from_millis(30));
    }
    drop(stream);

    let mono = buf.lock().map(|g| g.clone()).unwrap_or_default();
    Ok((
        dev_name,
        encode_pcm16_wav(&downsample_16k_i16(&mono, src_rate), TARGET_SAMPLE_RATE),
    ))
}

fn push_mono(buf: &Arc<Mutex<Vec<f32>>>, stop: &AtomicBool, data: &[f32], ch: usize, cap: usize) {
    if stop.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut g) = buf.lock() {
        for frame in data.chunks(ch) {
            if g.len() >= cap {
                break;
            }
            g.push(frame.iter().copied().sum::<f32>() / frame.len().max(1) as f32);
        }
    }
}

fn downsample_16k_i16(mono: &[f32], src_rate: u32) -> Vec<i16> {
    if mono.is_empty() {
        return Vec::new();
    }
    let ratio = f64::from(src_rate) / f64::from(TARGET_SAMPLE_RATE);
    let out_len = ((mono.len() as f64) / ratio).max(1.0) as usize;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * ratio;
            let idx = (pos as usize).min(mono.len() - 1);
            let next = (idx + 1).min(mono.len() - 1);
            let frac = (pos - idx as f64) as f32;
            ((mono[idx] * (1.0 - frac) + mono[next] * frac).clamp(-1.0, 1.0) * 32767.0) as i16
        })
        .collect()
}
