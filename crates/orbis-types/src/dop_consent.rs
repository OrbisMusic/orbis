//! Per-device DoP opt-in. Many interfaces play 176.4 kHz PCM yet do not decode DoP; on those, DoP
//! (always at fixed volume) comes out as full-scale noise. So DoP stays off until the user confirms
//! it for that device.
//!
//! Keyed by CoreAudio device UID, like `DeviceAudioProfile`: two DACs with the same name never
//! share a confirmation, and a device without a UID never gets one.

use std::path::PathBuf;

// A new file: the old name-keyed `dop_devices.txt` is deliberately ignored (no migration).
const FILE_NAME: &str = "dop_device_uids.txt";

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

/// The DoP gate: the user confirmed this device UID, and it can carry a DoP carrier rate at all.
pub fn dop_allowed(uid: &str, supported_rates: &[u32]) -> bool {
    gate(uid, supported_rates, &read_devices())
}

fn gate(uid: &str, supported_rates: &[u32], confirmed: &[String]) -> bool {
    let carrier = supported_rates.contains(&176_400) || supported_rates.contains(&352_800);
    let uid = uid.trim();
    carrier && !uid.is_empty() && confirmed.iter().any(|c| c == uid)
}

/// Remembers (or forgets) the user's "this DAC decodes DoP" confirmation for one device UID.
pub fn set_confirmed(uid: &str, confirmed: bool) -> std::io::Result<()> {
    let uid = uid.trim();
    if uid.is_empty() {
        return Err(std::io::Error::other("device has no UID"));
    }
    let path = store_path().ok_or_else(|| std::io::Error::other("no config directory"))?;
    let mut list = read_devices();
    list.retain(|d| d != uid);
    if confirmed {
        list.push(uid.to_string());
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
        let confirmed = vec!["AppleUSBAudioEngine:Holo:May:1".to_string()];
        // 176.4 kHz PCM support alone is no longer enough.
        assert!(!gate("AppleUSBAudioEngine:Focusrite:2i2:1", &rates, &confirmed));
        assert!(!gate("", &rates, &[String::new()]));
        assert!(gate("AppleUSBAudioEngine:Holo:May:1", &rates, &confirmed));
        // Even a confirmed device needs a DoP carrier rate.
        assert!(!gate("AppleUSBAudioEngine:Holo:May:1", &[44_100, 48_000, 96_000], &confirmed));
    }

    #[test]
    fn same_name_devices_do_not_share_dop_consent() {
        let rates = [44_100, 176_400];
        // Two "USB Audio DAC"s: only the confirmed UID gets DoP; a display name is never a key.
        let confirmed = vec!["AppleUSBAudioEngine:Generic:USB Audio DAC:1".to_string()];
        assert!(gate("AppleUSBAudioEngine:Generic:USB Audio DAC:1", &rates, &confirmed));
        assert!(!gate("AppleUSBAudioEngine:Generic:USB Audio DAC:2", &rates, &confirmed));
        // A device without a UID gets no consent at all.
        assert!(!gate("", &rates, &confirmed));
    }
}
