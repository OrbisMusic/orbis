use crate::ai_engine::{
    is_local_endpoint, is_trusted_executable, no_redirect_client, read_response_bounded,
    scrub_all_secret_envs,
};
use anyhow::{Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use orbis_types::AudioTargetInfo;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

const TARGET_SAMPLE_RATE: u32 = 16_000;
const MAX_WHISPER_RESPONSE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PttBackend {
    MacOsSpeech,
    LocalWhisperHttp(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PttIsolationReport {
    pub safe: bool,
    pub selected_input: String,
    pub reason: String,
}

/// Rejects Bluetooth HFP microphones (which collapse A2DP stereo to 8kHz SCO)
/// and never touches the active output DAC's `HogMode` or sample rate.
pub fn validate_ptt_input_isolation(input_device_name: &str, active_output: &AudioTargetInfo) -> PttIsolationReport {
    let lower_in = input_device_name.to_ascii_lowercase();
    let lower_out = active_output.name.to_ascii_lowercase();
    let is_bt_in = ["airpods", "bluetooth", "hands-free", "hfp"].iter().any(|k| lower_in.contains(k));
    let same_bt = is_bt_in && (lower_out.contains("airpods") || lower_out.contains("bluetooth"));
    if is_bt_in || same_bt {
        return PttIsolationReport {
            safe: false,
            selected_input: "MacBook Pro Microphone".into(),
            reason: "Rejected Bluetooth HFP mic to protect stereo A2DP / DAC clock; fallback to dedicated built-in mic".into(),
        };
    }
    PttIsolationReport {
        safe: true,
        selected_input: input_device_name.to_string(),
        reason: "Dedicated non-Bluetooth input isolated from output DAC".into(),
    }
}

/// Encodes mono 16-bit PCM samples into a valid RIFF/WAVE payload.
pub fn encode_pcm16_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&sample_rate.saturating_mul(2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Selects a dedicated non-Bluetooth microphone isolated from the active output DAC.
pub fn select_isolated_input_device(active_output: &AudioTargetInfo) -> Result<(cpal::Device, String)> {
    let host = cpal::default_host();
    if let Some(def) = host.default_input_device()
        && let Ok(name) = def.name()
        && validate_ptt_input_isolation(&name, active_output).safe
    {
        return Ok((def, name));
    }
    for dev in host.input_devices()? {
        if let Ok(name) = dev.name() && validate_ptt_input_isolation(&name, active_output).safe {
            return Ok((dev, name));
        }
    }
    bail!("No isolated non-Bluetooth microphone found (Bluetooth HFP inputs are blocked to protect DAC/A2DP)")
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
    let (b, st, sc) = (buf.clone(), stop.clone(), cpal::StreamConfig::from(cfg.clone()));

    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(&sc, move |d: &[f32], _| push_mono(&b, &st, d, ch, cap), |_| {}, None)?,
        cpal::SampleFormat::I16 => device.build_input_stream(&sc, move |d: &[i16], _| {
            let f: Vec<f32> = d.iter().map(|&s| f32::from(s) / 32768.0).collect();
            push_mono(&b, &st, &f, ch, cap);
        }, |_| {}, None)?,
        cpal::SampleFormat::U16 => device.build_input_stream(&sc, move |d: &[u16], _| {
            let f: Vec<f32> = d.iter().map(|&s| (f32::from(s) - 32768.0) / 32768.0).collect();
            push_mono(&b, &st, &f, ch, cap);
        }, |_| {}, None)?,
        other => bail!("Unsupported microphone sample format: {other:?}"),
    };

    stream.play()?;
    let started = Instant::now();
    while !stop.load(Ordering::Relaxed) && started.elapsed() < max_duration {
        std::thread::sleep(Duration::from_millis(30));
    }
    drop(stream);

    let mono = buf.lock().map(|g| g.clone()).unwrap_or_default();
    Ok((dev_name, encode_pcm16_wav(&downsample_16k_i16(&mono, src_rate), TARGET_SAMPLE_RATE)))
}

fn push_mono(buf: &Arc<Mutex<Vec<f32>>>, stop: &AtomicBool, data: &[f32], ch: usize, cap: usize) {
    if stop.load(Ordering::Relaxed) { return; }
    if let Ok(mut g) = buf.lock() {
        for frame in data.chunks(ch) {
            if g.len() >= cap { break; }
            g.push(frame.iter().copied().sum::<f32>() / frame.len().max(1) as f32);
        }
    }
}

fn downsample_16k_i16(mono: &[f32], src_rate: u32) -> Vec<i16> {
    if mono.is_empty() { return Vec::new(); }
    let ratio = f64::from(src_rate) / f64::from(TARGET_SAMPLE_RATE);
    let out_len = ((mono.len() as f64) / ratio).max(1.0) as usize;
    (0..out_len).map(|i| {
        let pos = i as f64 * ratio;
        let idx = (pos as usize).min(mono.len() - 1);
        let next = (idx + 1).min(mono.len() - 1);
        let frac = (pos - idx as f64) as f32;
        ((mono[idx] * (1.0 - frac) + mono[next] * frac).clamp(-1.0, 1.0) * 32767.0) as i16
    }).collect()
}

/// On-device Push-to-Talk controller supporting local Whisper HTTP + local `whisper-cli` fallback.
pub struct VoicePttController {
    pub backend: PttBackend,
    pub preferred_input: String,
}

impl Default for VoicePttController {
    fn default() -> Self {
        Self {
            backend: PttBackend::LocalWhisperHttp("http://127.0.0.1:8080/inference".into()),
            preferred_input: "MacBook Pro Microphone".into(),
        }
    }
}

impl VoicePttController {
    pub fn check_isolation(&self, active_output: &AudioTargetInfo) -> PttIsolationReport {
        validate_ptt_input_isolation(&self.preferred_input, active_output)
    }

    pub async fn transcribe_wav_local(&self, wav_bytes: Vec<u8>, active_output: &AudioTargetInfo) -> Result<String> {
        let iso = self.check_isolation(active_output);
        if !iso.safe { bail!("Voice PTT blocked: {}", iso.reason); }
        match &self.backend {
            PttBackend::LocalWhisperHttp(url) => {
                if !is_local_endpoint(url) {
                    bail!("LocalWhisperHttp only allows localhost endpoints (127.0.0.1 / localhost / [::1])");
                }
                let client = no_redirect_client(Duration::from_secs(5)).map_err(|e| anyhow::anyhow!(e))?;
                if let Ok(resp) = client.post(url).header("content-type", "audio/wav").body(wav_bytes.clone()).send().await
                    && resp.status().is_success()
                    && let Ok(text) = read_response_bounded(resp, MAX_WHISPER_RESPONSE_BYTES).await
                {
                    let parsed = serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|j| j.get("text").and_then(|v| v.as_str()).map(str::to_string))
                        .unwrap_or(text);
                    if !parsed.trim().is_empty() { return Ok(parsed.trim().to_string()); }
                }
                let cli_res = tokio::time::timeout(
                    Duration::from_secs(16),
                    tokio::task::spawn_blocking(move || transcribe_via_local_whisper_cli(&wav_bytes)),
                )
                .await;
                if let Ok(Ok(Some(cli_text))) = cli_res { return Ok(cli_text); }
                bail!("No local Whisper server ({url}) or whisper-cli available")
            }
            PttBackend::MacOsSpeech => bail!("macOS Speech requires bundled app Info.plist; use LocalWhisperHttp"),
        }
    }
}

struct TempWavGuard(PathBuf);
impl Drop for TempWavGuard {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
}

fn create_private_temp_wav(wav_bytes: &[u8]) -> Option<TempWavGuard> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).ok()?;
    let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let path = std::env::temp_dir().join(format!("orbis-ptt-{}-{hex}.wav", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&path).ok()?;
    let guard = TempWavGuard(path);
    file.write_all(wav_bytes).ok()?;
    file.flush().ok()?;
    Some(guard)
}

fn resolve_whisper_cli() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/whisper-cli"),
        PathBuf::from("/usr/local/bin/whisper-cli"),
    ];
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            if dir.is_absolute() {
                candidates.push(dir.join("whisper-cli"));
            }
        }
    }
    candidates.into_iter().find(|p| is_trusted_executable(p))
}

fn transcribe_via_local_whisper_cli(wav_bytes: &[u8]) -> Option<String> {
    let model = std::env::var("ORBIS_WHISPER_MODEL").ok()?;
    if !std::fs::symlink_metadata(&model).ok().is_some_and(|m| m.file_type().is_file()) {
        return None;
    }
    let bin = resolve_whisper_cli()?;
    let tmp = create_private_temp_wav(wav_bytes)?;
    let mut cmd = Command::new(&bin);
    scrub_all_secret_envs(&mut cmd);
    cmd.args(["-m", &model, "-f"])
        .arg(&tmp.0)
        .arg("--no-timestamps")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let out_h = child.stdout.take().map(|s| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = s.take(MAX_WHISPER_RESPONSE_BYTES as u64).read_to_end(&mut b);
            b
        })
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Ok(Some(st)) = child.try_wait() { break st; }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    if !status.success() { return None; }
    let bytes = out_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let txt = String::from_utf8_lossy(&bytes).trim().to_string();
    (!txt.is_empty()).then_some(txt)
}
