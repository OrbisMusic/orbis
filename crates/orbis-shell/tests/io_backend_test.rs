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

#[test]
fn io_backend_enforces_limits_atomic_writes_redirect_allowlist_and_timeouts() {
    fn assert_err_traits<T: std::error::Error + Send + Sync + Clone + PartialEq + Eq + 'static>() {}
    assert_err_traits::<CapError>();

    let (root, home) = fresh_home("ops");
    let manifest = ModManifest {
        name: "io-mod".into(),
        capabilities: CapabilitySpec {
            net: vec!["127.0.0.1".into()],
            fs: Some(FsAccess::AppHome),
            exec: vec!["/bin/sh".into()],
        },
        ..Default::default()
    };
    let grant = CapabilityGrant {
        digest: manifest.capability_digest(),
        granted: true,
    };
    let cfg = UserSettings {
        capability_grants: BTreeMap::from([("io-mod".into(), grant)]),
        ..Default::default()
    };

    let exact = root.join("data/1m.txt");
    let ok_file = root.join("data/ok.txt");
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

    let ok_resp = rt
        .block_on(io.fetch_async(
            "io-mod",
            &manifest,
            false,
            &cfg,
            &format!("http://{addr}/ok"),
            FetchOptions::default(),
        ))
        .unwrap();
    assert!(ok_resp.ok && ok_resp.status == 200 && ok_resp.body == "ok");
    assert_eq!(
        rt.block_on(io.fetch_async(
            "io-mod",
            &manifest,
            false,
            &cfg,
            &format!("http://{addr}/redir"),
            FetchOptions::default()
        )),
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
