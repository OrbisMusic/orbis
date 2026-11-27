use anyhow::{Result, bail};
use orbis_types::AudioTargetInfo;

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

/// Enforces the Voice PTT hardware clock invariant:
/// Activating Push-to-Talk MUST reject Bluetooth HFP microphones (which collapse A2DP stereo to 8kHz SCO)
/// and MUST never touch the active output DAC's `HogMode` or sample rate.
pub fn validate_ptt_input_isolation(
    input_device_name: &str,
    active_output: &AudioTargetInfo,
) -> PttIsolationReport {
    let lower_in = input_device_name.to_ascii_lowercase();
    let lower_out = active_output.name.to_ascii_lowercase();
    let is_bt_in = lower_in.contains("airpods")
        || lower_in.contains("bluetooth")
        || lower_in.contains("hands-free")
        || lower_in.contains("hfp");
    let same_bt_headset = is_bt_in && lower_out.contains("airpods")
        || (is_bt_in && lower_out.contains("bluetooth"));

    if is_bt_in || same_bt_headset {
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

/// On-device Push-to-Talk controller supporting local Whisper HTTP or macOS Speech framework.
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

    /// Transcribes a recorded 16kHz mono WAV buffer via local Whisper HTTP without touching cloud or output DAC.
    pub async fn transcribe_wav_local(&self, wav_bytes: Vec<u8>, active_output: &AudioTargetInfo) -> Result<String> {
        let iso = self.check_isolation(active_output);
        if !iso.safe {
            bail!("Voice PTT blocked: {}", iso.reason);
        }
        match &self.backend {
            PttBackend::LocalWhisperHttp(url) => {
                let client = reqwest::Client::new();
                let resp = client
                    .post(url)
                    .header("content-type", "audio/wav")
                    .body(wav_bytes)
                    .send()
                    .await?;
                if !resp.status().is_success() {
                    bail!("local whisper returned {}", resp.status());
                }
                let text = resp.text().await?;
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text)
                    && let Some(t) = json.get("text").and_then(|v| v.as_str())
                {
                    return Ok(t.trim().to_string());
                }
                Ok(text.trim().to_string())
            }
            PttBackend::MacOsSpeech => {
                bail!("SFSpeechRecognizer requires interactive macOS GUI audio session")
            }
        }
    }
}
