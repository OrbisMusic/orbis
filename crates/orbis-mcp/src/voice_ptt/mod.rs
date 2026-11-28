use anyhow::{Result, bail};
use orbis_types::AudioTargetInfo;
use std::process::Command;
use std::time::Duration;

mod capture;
pub use capture::{record_isolated_wav, select_isolated_input_device};

const TARGET_SAMPLE_RATE: u32 = 16_000;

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
pub fn validate_ptt_input_isolation(
    input_device_name: &str,
    active_output: &AudioTargetInfo,
) -> PttIsolationReport {
    let lower_in = input_device_name.to_ascii_lowercase();
    let lower_out = active_output.name.to_ascii_lowercase();
    let is_bt_in = ["airpods", "bluetooth", "hands-free", "hfp"]
        .iter()
        .any(|k| lower_in.contains(k));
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

    pub async fn transcribe_wav_local(
        &self,
        wav_bytes: Vec<u8>,
        active_output: &AudioTargetInfo,
    ) -> Result<String> {
        let iso = self.check_isolation(active_output);
        if !iso.safe {
            bail!("Voice PTT blocked: {}", iso.reason);
        }
        match &self.backend {
            PttBackend::LocalWhisperHttp(url) => {
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(5))
                    .build()?;
                if let Ok(resp) = client
                    .post(url)
                    .header("content-type", "audio/wav")
                    .body(wav_bytes.clone())
                    .send()
                    .await
                    && resp.status().is_success()
                    && let Ok(text) = resp.text().await
                {
                    let parsed = serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|j| j.get("text").and_then(|v| v.as_str()).map(str::to_string))
                        .unwrap_or(text);
                    if !parsed.trim().is_empty() {
                        return Ok(parsed.trim().to_string());
                    }
                }
                if let Some(cli_text) = transcribe_via_local_whisper_cli(&wav_bytes) {
                    return Ok(cli_text);
                }
                bail!("No local Whisper server ({url}) or whisper-cli available")
            }
            PttBackend::MacOsSpeech => {
                bail!("macOS Speech requires bundled app Info.plist; use LocalWhisperHttp")
            }
        }
    }
}

fn transcribe_via_local_whisper_cli(wav_bytes: &[u8]) -> Option<String> {
    let model = std::env::var("ORBIS_WHISPER_MODEL").ok()?;
    let tmp = std::env::temp_dir().join(format!("orbis-ptt-{}.wav", std::process::id()));
    std::fs::write(&tmp, wav_bytes).ok()?;
    let mut found = None;
    for bin in [
        "whisper-cli",
        "/opt/homebrew/bin/whisper-cli",
        "/usr/local/bin/whisper-cli",
    ] {
        if let Ok(out) = Command::new(bin)
            .args(["-m", &model, "-f"])
            .arg(&tmp)
            .arg("--no-timestamps")
            .output()
            && out.status.success()
        {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !txt.is_empty() {
                found = Some(txt);
                break;
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    found
}
