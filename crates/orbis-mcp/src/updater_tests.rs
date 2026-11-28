use super::*;
use crate::updater_install::find_app_bundle;

#[test]
fn parses_release_prefers_macos_asset_checks_hosts_and_swaps_atomically() {
    let json = r#"{
        "tag_name": "v0.2.0", "body": "Faster DSP",
        "html_url": "https://github.com/vunamhung/orbis-music/releases/tag/v0.2.0",
        "assets": [
            {"name": "Orbis-Music.dmg", "browser_download_url": "https://github.com/vunamhung/orbis-music/releases/download/v0.2.0/Orbis-Music.dmg"},
            {"name": "Orbis-Music-macos.zip", "browser_download_url": "https://github.com/vunamhung/orbis-music/releases/download/v0.2.0/Orbis-Music-macos.zip"}
        ]
    }"#;
    let info = parse_release_update("0.1.0", json).unwrap().expect("update available");
    assert_eq!(info.asset_name.as_deref(), Some("Orbis-Music-macos.zip"));
    assert!(parse_release_update("0.2.0", json).unwrap().is_none());
    assert!(is_trusted_github_url("https://objects.githubusercontent.com/file.zip"));
    assert!(!is_trusted_github_url("http://github.com/file.zip"));
    assert!(!is_trusted_github_url("https://evil.example/file.zip"));

    let tmp = std::env::temp_dir().join(format!("orbis-swap-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let dst = tmp.join("Orbis Music.app");
    let new_src = tmp.join("src.app");
    std::fs::create_dir_all(dst.join("Contents")).unwrap();
    std::fs::write(dst.join("Contents/ver"), "0.1.0").unwrap();
    std::fs::create_dir_all(new_src.join("Contents")).unwrap();
    std::fs::write(new_src.join("Contents/ver"), "0.2.0").unwrap();

    // Missing source must preserve the existing app untouched.
    assert!(swap_app_dir_atomic(&tmp.join("missing.app"), &dst).is_err());
    assert_eq!(std::fs::read_to_string(dst.join("Contents/ver")).unwrap(), "0.1.0");
    // Valid source swaps cleanly without leaving staging/backup dirs.
    swap_app_dir_atomic(&new_src, &dst).unwrap();
    assert_eq!(std::fs::read_to_string(dst.join("Contents/ver")).unwrap(), "0.2.0");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn signature_check_refuses_empty_key_and_tampered_data() {
    // Prehashed test vector from the minisign-verify crate.
    let key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
    let sig = "untrusted comment: signature from minisign secret key\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\ntrusted comment: timestamp:1556193335\tfile:test\ny/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==";
    assert!(verify_update_signature(key, b"test", sig).is_ok());
    assert!(verify_update_signature("", b"test", sig).is_err());
    assert!(verify_update_signature(key, b"Test", sig).is_err());
    assert!(verify_update_signature(key, b"test", "garbage").is_err());
}

#[test]
fn find_app_bundle_skips_symlinks_and_foreign_apps() {
    let tmp = std::env::temp_dir().join(format!("orbis-find-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let real_apps = tmp.join("real-apps");
    std::fs::create_dir_all(real_apps.join("Orbis Music.app")).unwrap();
    let mnt = tmp.join("mnt");
    std::fs::create_dir_all(mnt.join("Other.app")).unwrap();
    std::os::unix::fs::symlink(&real_apps, mnt.join("Applications")).unwrap();
    assert_eq!(find_app_bundle(&mnt, 1), None);
    std::fs::create_dir_all(mnt.join("wrap/Orbis Music.app")).unwrap();
    assert_eq!(find_app_bundle(&mnt, 0), None);
    assert_eq!(find_app_bundle(&mnt, 1), Some(mnt.join("wrap/Orbis Music.app")));
    let _ = std::fs::remove_dir_all(&tmp);
}
