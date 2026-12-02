//! Credential storage backed by the macOS Keychain via `/usr/bin/security` (no `unsafe` required).

use std::process::Command;

const SERVICE: &str = "app.orbis.music.backup";

pub fn set_secret(account: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return delete_secret(account);
    }
    let out = Command::new("/usr/bin/security")
        .args(["add-generic-password", "-U", "-s", SERVICE, "-a", account, "-w", value])
        .output()
        .map_err(|e| format!("keychain write failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

pub fn get_secret(account: &str) -> Option<String> {
    let out = Command::new("/usr/bin/security").args(["find-generic-password", "-s", SERVICE, "-a", account, "-w"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub fn delete_secret(account: &str) -> Result<(), String> {
    let _ = Command::new("/usr/bin/security").args(["delete-generic-password", "-s", SERVICE, "-a", account]).output();
    Ok(())
}
