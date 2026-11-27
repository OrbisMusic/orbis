use std::process::Command;

const SERVICE_NAME: &str = "app.orbis.music.byok";

/// Stores a Cloud BYOK API key securely in the macOS Keychain (never written to plaintext config files).
pub fn store_api_key(provider: &str, api_key: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("/usr/bin/security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                SERVICE_NAME,
                "-a",
                provider,
                "-w",
                api_key,
            ])
            .status()?;
        if !status.success() {
            anyhow::bail!("macOS Keychain add-generic-password failed");
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (provider, api_key);
        anyhow::bail!("Keychain storage is only supported on macOS")
    }
}

/// Retrieves a Cloud BYOK API key from macOS Keychain (or `ORBIS_AI_API_KEY` env override for headless tests).
pub fn load_api_key(provider: &str) -> Option<String> {
    if let Ok(env_key) = std::env::var("ORBIS_AI_API_KEY") && !env_key.trim().is_empty() {
        return Some(env_key.trim().to_string());
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", SERVICE_NAME, "-a", provider, "-w"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let key = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if key.is_empty() { None } else { Some(key) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = provider;
        None
    }
}

pub fn delete_api_key(provider: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", SERVICE_NAME, "-a", provider])
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = provider;
        false
    }
}
