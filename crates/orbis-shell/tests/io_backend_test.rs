use orbis_control::TokioRuntimeHost;
use orbis_deck::{CapabilityGrant, CapabilitySpec, FsAccess, ModManifest, OrbisHome, UserSettings};
use orbis_shell::{
    AsyncIoBackend, CapError, CapabilityEnforcer, ExecOptions, FetchOptions, MAX_TEXT_FILE_BYTES,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_home(tag: &str) -> (PathBuf, OrbisHome) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("orbis-io-{tag}-{}-{n}", std::process::id()));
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

fn grant_all(mods: &[(&str, &ModManifest)]) -> UserSettings {
    let grants = mods
        .iter()
        .map(|(n, m)| {
            let g = CapabilityGrant {
                digest: m.capability_digest(),
                granted: true,
            };
            ((*n).into(), g)
        })
        .collect();
    UserSettings {
        capability_grants: grants,
        ..Default::default()
    }
}

#[test]
fn io_backend_enforces_limits_atomic_writes_redirect_allowlist_and_timeouts() {
    fn assert_err_traits<T: std::error::Error + Send + Sync + Clone + PartialEq + Eq + 'static>() {}
    assert_err_traits::<CapError>();

    let (root, home) = fresh_home("ops");
    let manifest = cap_mod(
        "io-mod",
        &["127.0.0.1"],
        Some(FsAccess::AppHome),
        &["/bin/sh"],
    );
    let cfg = grant_all(&[("io-mod", &manifest)]);
    let (exact, ok_file) = (root.join("data/1m.txt"), root.join("data/ok.txt"));
    fs::write(&exact, vec![b'b'; MAX_TEXT_FILE_BYTES]).unwrap();
    fs::write(&ok_file, "hello orbis").unwrap();

    let rt = TokioRuntimeHost::start().expect("start tokio");
    let io = AsyncIoBackend::new(&rt, Arc::new(CapabilityEnforcer::new(home.clone())));
    assert_eq!(
        rt.block_on(io.read_text_async("io-mod", &manifest, false, &cfg, &root.join("data"))),
        Err(CapError::NotRegularFile)
    );
    assert_eq!(
        rt.block_on(io.read_text_async("io-mod", &manifest, false, &cfg, &exact))
            .unwrap()
            .len(),
        MAX_TEXT_FILE_BYTES
    );
    assert_eq!(
        rt.block_on(io.read_text_async("io-mod", &manifest, false, &cfg, &ok_file))
            .as_deref(),
        Ok("hello orbis")
    );

    let out = root.join("data/out.txt");
    rt.block_on(io.write_text_async("io-mod", &manifest, false, &cfg, &out, "atomic"))
        .unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap(), "atomic");
    assert_eq!(
        rt.block_on(io.write_text_async(
            "io-mod",
            &manifest,
            false,
            &cfg,
            &home.paths().settings,
            "x"
        )),
        Err(CapError::ProtectedPath)
    );

    let addr = rt.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 512];
                let n = sock.read(&mut buf).await.unwrap();
                let resp = if String::from_utf8_lossy(&buf[..n]).contains("GET /redir") {
                    "HTTP/1.1 302 Found\r\nLocation: https://evil.example/pwn\r\nContent-Length: 0\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"
                };
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        addr
    });

    let fetch = |u: String| {
        rt.block_on(io.fetch_async(
            "io-mod",
            &manifest,
            false,
            &cfg,
            &u,
            FetchOptions::default(),
        ))
    };
    let ok_resp = fetch(format!("http://{addr}/ok")).unwrap();
    assert!(ok_resp.ok && ok_resp.status == 200 && ok_resp.body == "ok");
    assert_eq!(
        fetch(format!("http://{addr}/redir")),
        Err(CapError::DomainNotAllowed)
    );

    let ex = |cmd: &str, ms| {
        let opts = ExecOptions {
            timeout_ms: ms,
            ..Default::default()
        };
        rt.block_on(io.exec_async(
            "io-mod",
            &manifest,
            false,
            &cfg,
            "/bin/sh",
            &["-c".into(), cmd.into()],
            opts,
        ))
    };
    let ok = ex("echo hi", None).unwrap();
    assert_eq!((ok.code, ok.stdout.trim()), (0, "hi"));
    assert!(matches!(
        ex("exec sleep 2", Some(100)),
        Err(CapError::IoError(_))
    ));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn exec_async_rejects_hijack_env_vars_and_validates_cwd_via_check_fs() {
    let (root, home) = fresh_home("exec-sec");
    let ext = std::env::temp_dir().join(format!("orbis-io-ext-{}", std::process::id()));
    let _ = fs::remove_dir_all(&ext);
    fs::create_dir_all(&ext).unwrap();

    let rt = TokioRuntimeHost::start().expect("start tokio");
    let io = AsyncIoBackend::new(&rt, Arc::new(CapabilityEnforcer::new(home)));
    let m_nofs = cap_mod("nofs", &[], None, &["/bin/sh"]);
    let m_app = cap_mod("app", &[], Some(FsAccess::AppHome), &["/bin/sh"]);
    let cfg = grant_all(&[("nofs", &m_nofs), ("app", &m_app)]);
    let run = |n, m, cmd: &str, opts| {
        rt.block_on(io.exec_async(
            n,
            m,
            false,
            &cfg,
            "/bin/sh",
            &["-c".into(), cmd.into()],
            opts,
        ))
    };

    let bad_keys = "PATH path PATHEXT IFS ENV BASH_ENV LD_PRELOAD ld_library_path DYLD_INSERT_LIBRARIES dyld_framework_path";
    for key in bad_keys.split_whitespace() {
        let opts = ExecOptions {
            env: BTreeMap::from([(key.into(), "/tmp/evil".into())]),
            ..Default::default()
        };
        assert!(
            matches!(run("app", &m_app, "true", opts), Err(CapError::IoError(_))),
            "{key}"
        );
    }

    let out_opts = ExecOptions {
        cwd: Some(ext.display().to_string()),
        ..Default::default()
    };
    assert_eq!(
        run("nofs", &m_nofs, "pwd", out_opts.clone()),
        Err(CapError::NotDeclared)
    );
    assert_eq!(
        run("app", &m_app, "pwd", out_opts),
        Err(CapError::ProtectedPath)
    );

    let in_opts = ExecOptions {
        cwd: Some(root.join("data").display().to_string()),
        env: BTreeMap::from([("ORBIS_SAFE".into(), "ok".into())]),
        ..Default::default()
    };
    let ok = run("app", &m_app, "pwd && printf '%s' \"$ORBIS_SAFE\"", in_opts).unwrap();
    assert_eq!(ok.code, 0);
    let lines: Vec<&str> = ok.stdout.lines().collect();
    assert_eq!(
        PathBuf::from(lines[0]),
        fs::canonicalize(root.join("data")).unwrap()
    );
    assert_eq!(lines[1], "ok");
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&ext);
}

#[cfg(unix)]
#[test]
fn exec_env_is_cleared_to_allowlist_and_timeout_kills_process_group() {
    let (root, home) = fresh_home("exec-env");
    let rt = TokioRuntimeHost::start().expect("start tokio");
    let io = AsyncIoBackend::new(&rt, Arc::new(CapabilityEnforcer::new(home)));
    let m = cap_mod("envm", &[], None, &["/bin/sh", "/usr/bin/env"]);
    let cfg = grant_all(&[("envm", &m)]);
    let run = |bin: &str, args: &[&str], opts| {
        let args: Vec<String> = args.iter().map(|s| (*s).into()).collect();
        rt.block_on(io.exec_async("envm", &m, false, &cfg, bin, &args, opts))
    };

    for key in "GIT_SSH_COMMAND GIT_CONFIG_COUNT NODE_OPTIONS PAGER PYTHONSTARTUP PERL5OPT HOME".split_whitespace() {
        let opts = ExecOptions {
            env: BTreeMap::from([(key.into(), "x".into())]),
            ..Default::default()
        };
        assert!(matches!(run("/bin/sh", &["-c", "true"], opts), Err(CapError::IoError(_))), "{key}");
    }

    let opts = ExecOptions {
        env: BTreeMap::from([("ORBIS_X".into(), "1".into()), ("LC_ALL".into(), "C".into())]),
        ..Default::default()
    };
    let out = run("/usr/bin/env", &[], opts).unwrap();
    let allowed = ["HOME", "USER", "LOGNAME", "TMPDIR", "LANG", "TZ", "PATH", "ORBIS_X"];
    for line in out.stdout.lines() {
        let key = line.split('=').next().unwrap();
        assert!(allowed.contains(&key) || key.starts_with("LC_"), "leaked env {key}");
    }
    assert!(out.stdout.contains("ORBIS_X=1") && out.stdout.contains("PATH=/opt/homebrew/bin:"));

    // A backgrounded grandchild must die with the group when the timeout fires.
    let pid_file = root.join("bg.pid");
    let script = format!("sleep 30 & echo $! > '{}'; wait", pid_file.display());
    let opts = ExecOptions { timeout_ms: Some(300), ..Default::default() };
    assert!(matches!(run("/bin/sh", &["-c", &script], opts), Err(CapError::IoError(_))));
    let pid: i32 = fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    // kill(pid, 0) fails once the process is gone (a zombie is reaped by launchd/init quickly).
    while unsafe { libc::kill(pid, 0) } == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "grandchild {pid} survived timeout");
    let _ = fs::remove_dir_all(&root);
}
