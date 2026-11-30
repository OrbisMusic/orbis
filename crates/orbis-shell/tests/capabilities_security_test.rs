use orbis_control::TokioRuntimeHost;
use orbis_deck::{CapabilityGrant, CapabilitySpec, FsAccess, ModManifest, OrbisHome, UserSettings};
use orbis_shell::{
    AsyncIoBackend, CapError, CapabilityEnforcer, MAX_TEXT_FILE_BYTES, is_shipped_mod_verified,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_home(tag: &str) -> (PathBuf, OrbisHome) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("orbis-cap-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    (dir.clone(), OrbisHome::open(dir).expect("open home"))
}

fn cap_mod(name: &str, net: &[&str], fs_acc: Option<FsAccess>, exec: &[&str]) -> ModManifest {
    ModManifest {
        name: name.into(),
        capabilities: CapabilitySpec {
            net: net.iter().map(|s| (*s).into()).collect(),
            fs: fs_acc,
            exec: exec.iter().map(|s| (*s).into()).collect(),
        },
        ..Default::default()
    }
}

fn grant(name: &str, m: &ModManifest, granted: bool) -> UserSettings {
    let g = CapabilityGrant {
        digest: m.capability_digest(),
        granted,
    };
    UserSettings {
        capability_grants: BTreeMap::from([(name.into(), g)]),
        ..Default::default()
    }
}

#[test]
fn undeclared_and_grant_digest_checks_enforce_policy() {
    let (root, home) = fresh_home("grants");
    let enf = CapabilityEnforcer::new(home.clone());
    let (empty, cfg, f) = (
        cap_mod("pure", &[], None, &[]),
        UserSettings::default(),
        root.join("a"),
    );
    let net = |n, m, sv, c, u| enf.check_net(n, m, sv, c, u);
    let fs_chk = |n, m, sv, c, w| enf.check_fs(n, m, sv, c, &f, w);
    assert!(enf.is_approved("pure", &empty, false, &cfg));
    assert_eq!(
        net("pure", &empty, false, &cfg, "https://lrclib.net"),
        Err(CapError::NotDeclared)
    );
    assert_eq!(
        fs_chk("pure", &empty, false, &cfg, false),
        Err(CapError::NotDeclared)
    );
    assert_eq!(
        fs_chk("pure", &empty, false, &cfg, true),
        Err(CapError::NotDeclared)
    );
    assert_eq!(
        enf.check_exec("pure", &empty, false, &cfg, "curl"),
        Err(CapError::NotDeclared)
    );

    let ro = cap_mod("ro", &[], Some(FsAccess::ReadOnly), &[]);
    let ro_cfg = grant("ro", &ro, true);
    assert!(fs_chk("ro", &ro, false, &ro_cfg, false).is_ok());
    assert_eq!(
        fs_chk("ro", &ro, false, &ro_cfg, true),
        Err(CapError::NotDeclared)
    );

    let m = cap_mod(
        "lyrics",
        &["lrclib.net"],
        Some(FsAccess::AppHome),
        &["curl"],
    );
    let url = "https://lrclib.net/api";
    assert!(!enf.is_approved("lyrics", &m, false, &cfg));
    assert_eq!(
        net("lyrics", &m, false, &cfg, url),
        Err(CapError::NotGranted)
    );
    assert!(
        enf.is_approved("lyrics", &m, true, &cfg) && net("lyrics", &m, true, &cfg, url).is_ok()
    );

    let revoked = grant("lyrics", &m, false);
    assert!(!enf.is_approved("lyrics", &m, true, &revoked));
    assert_eq!(
        net("lyrics", &m, true, &revoked, url),
        Err(CapError::NotGranted)
    );

    let granted = grant("lyrics", &m, true);
    let up = cap_mod(
        "lyrics",
        &["lrclib.net", "evil.com"],
        Some(FsAccess::AppHome),
        &["curl"],
    );
    assert!(enf.is_approved("lyrics", &m, false, &granted));
    assert!(!enf.is_approved("lyrics", &up, false, &granted));
    assert_eq!(
        net("lyrics", &up, false, &granted, "https://evil.com"),
        Err(CapError::NotGranted)
    );

    let mod_dir = home.paths().mods.join("lyrics");
    fs::create_dir_all(&mod_dir).unwrap();
    let (mj, js) = (br#"{"name":"lyrics"}"#, br#"export default class {};"#);
    fs::write(mod_dir.join("mod.json"), mj).unwrap();
    fs::write(mod_dir.join("main.js"), js).unwrap();
    let inv = serde_json::json!({
        "mods/lyrics/mod.json": blake3::hash(mj).to_hex().to_string(),
        "mods/lyrics/main.js": blake3::hash(js).to_hex().to_string(),
    });
    fs::write(&home.paths().installed, serde_json::to_vec(&inv).unwrap()).unwrap();
    assert!(is_shipped_mod_verified(&home, "lyrics") && !is_shipped_mod_verified(&home, "other"));
    fs::write(mod_dir.join("extra.js"), b"1").unwrap();
    assert!(!is_shipped_mod_verified(&home, "lyrics"));
    fs::remove_file(mod_dir.join("extra.js")).unwrap();
    fs::write(mod_dir.join("main.js"), b"tampered").unwrap();
    assert!(!is_shipped_mod_verified(&home, "lyrics"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn net_and_exec_allowlists_enforce_strict_boundaries() {
    let (root, home) = fresh_home("allow");
    let enf = CapabilityEnforcer::new(home);
    let m = cap_mod(
        "ne",
        &["lrclib.net", "*.example.com"],
        None,
        &["curl", "/usr/bin/ffprobe"],
    );
    let cfg = grant("ne", &m, true);
    let net = |u| enf.check_net("ne", &m, false, &cfg, u);
    let ex = |b| enf.check_exec("ne", &m, false, &cfg, b);

    for u in [
        "https://LRCLIB.NET/api",
        "http://api.example.com:8080/v1",
        "https://a.b.example.com",
    ] {
        assert!(net(u).is_ok(), "{u}");
    }
    let bad_net = "ftp://lrclib.net/x file:///etc/passwd https://evil-example.com/ https://example.com/ https://lrclib.net@evil.com/x not-a-url";
    for u in bad_net.split_whitespace() {
        assert_eq!(net(u), Err(CapError::DomainNotAllowed), "{u}");
    }
    for b in ["curl", "/usr/bin/ffprobe"] {
        assert!(ex(b).is_ok(), "{b}");
    }
    let bad_exec = std::iter::once("")
        .chain(". ./curl /tmp/curl ./evil /tmp/evil ffprobe jq".split_whitespace());
    for b in bad_exec {
        assert_eq!(ex(b), Err(CapError::BinaryNotAllowed), "{b}");
    }
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn fs_anti_escalation_blocks_protected_targets_and_fifo_oversized_reads() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;
    let (root, home) = fresh_home("fs");
    let ext = std::env::temp_dir().join(format!("orbis-cap-ext-{}", std::process::id()));
    let _ = fs::remove_dir_all(&ext);
    fs::create_dir_all(&ext).unwrap();
    fs::write(&home.paths().settings, "{}").unwrap();
    for (d, txt) in [("self", "// ok"), ("other", "// other")] {
        fs::create_dir_all(home.paths().mods.join(d)).unwrap();
        fs::write(home.paths().mods.join(d).join("main.js"), txt).unwrap();
    }
    let (s_set, s_ins, s_ext) = (
        root.join("data/ls"),
        root.join("data/li"),
        root.join("data/le"),
    );
    symlink(&home.paths().settings, &s_set).unwrap();
    symlink(&home.paths().installed, &s_ins).unwrap();
    symlink(ext.join("out.txt"), &s_ext).unwrap();

    let enf = CapabilityEnforcer::new(home.clone());
    let chk =
        |m: &ModManifest, c: &UserSettings, p: &Path, w| enf.check_fs("self", m, false, c, p, w);
    let rw = cap_mod("self", &[], Some(FsAccess::ReadWrite), &[]);
    let rw_cfg = grant("self", &rw, true);
    let denied = [
        home.paths().settings.clone(),
        home.paths().installed.clone(),
        root.join("data/../settings.json"),
        s_set,
        s_ins,
        home.paths().mods.join("other/main.js"),
        home.paths().mods.join("self/main.js"),
    ];
    for p in &denied {
        assert_eq!(chk(&rw, &rw_cfg, p, true), Err(CapError::ProtectedPath));
    }
    assert!(chk(&rw, &rw_cfg, &root.join("data/self/s.json"), true).is_ok());
    assert!(chk(&rw, &rw_cfg, &ext.join("user.txt"), true).is_ok());

    let ah = cap_mod("self", &[], Some(FsAccess::AppHome), &[]);
    let ah_cfg = grant("self", &ah, true);
    assert!(chk(&ah, &ah_cfg, &home.paths().mods.join("self/main.js"), false).is_ok());
    assert!(chk(&ah, &ah_cfg, &root.join("data/self/kv.json"), true).is_ok());
    for (p, w) in [(ext.join("out.txt"), false), (s_ext, true)] {
        assert_eq!(chk(&ah, &ah_cfg, &p, w), Err(CapError::ProtectedPath));
    }

    let fifo = root.join("data/pipe.fifo");
    let c_fifo = CString::new(fifo.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c_fifo.as_ptr(), 0o600) }, 0);
    let fifo_link = root.join("data/pipe_link");
    symlink(&fifo, &fifo_link).unwrap();
    let big = root.join("data/big.txt");
    fs::write(&big, vec![b'a'; MAX_TEXT_FILE_BYTES + 1]).unwrap();

    let rt = TokioRuntimeHost::start().expect("start tokio");
    let io = AsyncIoBackend::new(&rt, Arc::new(enf));
    let read = |p: &Path| rt.block_on(io.read_text_async("self", &ah, false, &ah_cfg, p));
    let t0 = Instant::now();
    assert_eq!(read(&fifo_link), Err(CapError::NotRegularFile));
    assert!(t0.elapsed() < Duration::from_millis(500));
    assert_eq!(read(&big), Err(CapError::FileTooLarge));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&ext);
}

#[cfg(unix)]
#[test]
fn fs_grants_deny_user_dotfiles_library_and_credentials_and_host_state() {
    use std::os::unix::fs::symlink;
    let (root, home) = fresh_home("fs-home");
    let user_home = std::env::home_dir().expect("HOME");
    fs::create_dir_all(home.paths().mods.join("other")).unwrap();
    let enf = CapabilityEnforcer::new(home.clone());
    let rw = cap_mod("self", &[], Some(FsAccess::ReadWrite), &[]);
    let cfg = grant("self", &rw, true);
    let chk = |p: &Path, w| enf.check_fs("self", &rw, false, &cfg, p, w);

    for p in [".zshrc", ".config/fish/config.fish", "Library/LaunchAgents/evil.plist", ".ssh/authorized_keys"] {
        assert_eq!(chk(&user_home.join(p), true), Err(CapError::ProtectedPath), "write {p}");
    }
    for p in [".ssh/id_ed25519", ".gnupg/pubring.kbx", ".aws/credentials", "Library/Keychains/login.keychain-db"] {
        assert_eq!(chk(&user_home.join(p), false), Err(CapError::ProtectedPath), "read {p}");
    }
    assert!(chk(&user_home.join(".zshrc"), false).is_ok());
    assert!(chk(&user_home.join("Music/orbis-export.txt"), true).is_ok());

    // A symlink outside $HOME that points at ~/.ssh is still resolved and denied.
    let link = root.join("data/ssh_link");
    symlink(user_home.join(".ssh"), &link).unwrap();
    assert_eq!(chk(&link.join("id_rsa"), false), Err(CapError::ProtectedPath));

    for p in [
        home.paths().keys.clone(),
        home.paths().shared.clone(),
        home.paths().layout_state.join("x.json"),
        root.join("data/other.json"),
        root.join("data/other/kv.json"),
    ] {
        assert_eq!(chk(&p, true), Err(CapError::ProtectedPath), "{}", p.display());
    }
    for p in [root.join("data/self.json"), root.join("data/self/kv.json"), root.join("data/notes.txt")] {
        assert!(chk(&p, true).is_ok(), "{}", p.display());
    }
    let _ = fs::remove_dir_all(&root);
}
