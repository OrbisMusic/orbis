//! Per-device DoP opt-in. Many interfaces play 176.4 kHz PCM yet do not decode DoP; on those, DoP
//! (always at fixed volume) comes out as full-scale noise. So DoP stays off until the user confirms
//! it for that device.
//!
//! Keyed by CoreAudio device name, like `DeviceAudioProfile`: `AudioTargetInfo` carries no UID.

use std::path::PathBuf;

const FILE_NAME: &str = "dop_devices.txt";

/// Same precedence as `orbis-deck` `resolve_home_dir`: `$ORBIS_HOME` > `$XDG_CONFIG_HOME/orbis-music` > `~/.config/orbis-music`.
fn store_path() -> Option<PathBuf> {
    let env = |k: &str| std::env::var(k).ok().filter(|s| !s.trim().is_empty());
    let dir = env("ORBIS_HOME")
        .map(PathBuf::from)
        .or_else(|| env("XDG_CONFIG_HOME").map(|x| PathBuf::from(x).join("orbis-music")))
        .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".config").join("orbis-music")))?;
    Some(dir.join(FILE_NAME))
}

fn read_devices() -> Vec<String> {
    store_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

/// The DoP gate: the user confirmed this device, and it can carry a DoP carrier rate at all.
pub fn dop_allowed(device: &str, supported_rates: &[u32]) -> bool {
    gate(device, supported_rates, &read_devices())
}

fn gate(device: &str, supported_rates: &[u32], confirmed: &[String]) -> bool {
    let carrier = supported_rates.contains(&176_400) || supported_rates.contains(&352_800);
    let device = device.trim();
    carrier && !device.is_empty() && confirmed.iter().any(|c| c == device)
}

/// Remembers (or forgets) the user's "this DAC decodes DoP" confirmation.
pub fn set_confirmed(device: &str, confirmed: bool) -> std::io::Result<()> {
    let device = device.trim();
    if device.is_empty() {
        return Err(std::io::Error::other("empty device name"));
    }
    let path = store_path().ok_or_else(|| std::io::Error::other("no config directory"))?;
    let mut list = read_devices();
    list.retain(|d| d != device);
    if confirmed {
        list.push(device.to_string());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, list.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::gate;

    #[test]
    fn dop_is_off_unless_this_device_was_confirmed() {
        let rates = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
        let confirmed = vec!["Holo Audio May".to_string()];
        // 176.4 kHz PCM support alone is no longer enough.
        assert!(!gate("Focusrite Scarlett 2i2", &rates, &confirmed));
        assert!(!gate("", &rates, &[String::new()]));
        assert!(gate("Holo Audio May", &rates, &confirmed));
        // Even a confirmed device needs a DoP carrier rate.
        assert!(!gate("Holo Audio May", &[44_100, 48_000, 96_000], &confirmed));
    }
}
