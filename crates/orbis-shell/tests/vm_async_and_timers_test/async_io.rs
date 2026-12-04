//! Async I/O bridge: fetch, file and exec round trips with timeouts, skipped while checking.

use super::{find_text, fresh_home};
use orbis_control::TokioRuntimeHost;
use orbis_deck::{CapabilityGrant, CapabilitySpec, FsAccess, ModManifest, UserSettings};
use orbis_shell::{AsyncIoBackend, CapabilityEnforcer, ModVmInstance, ModVmServices, OrbisHostSnapshot};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn async_io_bridge_honors_timeout_ms_and_skips_during_check() {
    let (root, home) = fresh_home("async");
    let rt = TokioRuntimeHost::start().unwrap();
    let io = AsyncIoBackend::new(&rt, Arc::new(CapabilityEnforcer::new(home.clone())));
    let addr = rt.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 256];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"msg":"hi"}"#;
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            let _ = sock.write_all(resp.as_bytes()).await;
        });
        addr
    });

    let mod_dir = home.paths().mods.join("io-mod");
    fs::create_dir_all(&mod_dir).unwrap();
    let note_path = root.join("data/note.txt").to_string_lossy().to_string();
    fs::write(
        mod_dir.join("main.js"),
        r#"
import { View, text } from "orbis-ui";
import { fetch, writeTextFile, readTextFile, exec } from "orbis";
export default class IoMod extends View {
  init(p, cx) {
    this.status = "loading";
    cx.spawn(async () => {
      try {
        const res = await fetch(p.url, { timeoutMs: 1500 });
        const data = await res.json();
        await writeTextFile(p.file, data.msg);
        const textVal = await readTextFile(p.file);
        const okExec = await exec("/bin/sh", ["-c", "printf ok"], { timeoutMs: 1500 });
        let timedOut = false;
        try { await exec("/bin/sh", ["-c", "exec sleep 2"], { timeoutMs: 60 }); }
        catch (err) { timedOut = String(err.message || err).includes("timed out"); }
        this.status = `${textVal}:${okExec.stdout}:${timedOut}`;
      } catch (e) { this.status = "err:" + e.message; }
      cx.notify();
    });
  }
  render() { return text(`status:${this.status}`); }
}
"#,
    )
    .unwrap();

    let manifest = ModManifest {
        name: "io-mod".into(),
        capabilities: CapabilitySpec { net: vec!["127.0.0.1".into()], fs: Some(FsAccess::AppHome), exec: vec!["/bin/sh".into()] },
        ..Default::default()
    };
    let grant = CapabilityGrant { digest: manifest.capability_digest(), granted: true };
    let settings = UserSettings { capability_grants: BTreeMap::from([("io-mod".into(), grant)]), ..Default::default() };
    let svc = ModVmServices { home: Some(home), io: Some(io), settings, shipped_verified: false, shared_store: None };
    let snap = OrbisHostSnapshot::default();
    let props = json!({ "url": format!("http://{addr}/data"), "file": note_path });

    let mut chk = ModVmInstance::mount_with_services(&mod_dir, manifest.clone(), props.clone(), true, &snap, svc.clone()).expect("mount");
    assert!(!chk.check_warnings().is_empty() && chk.pending_async_count() == 0);
    chk.shutdown();

    let mut vm = ModVmInstance::mount_with_services(&mod_dir, manifest, props, false, &snap, svc).expect("mount");
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(2) {
        let _ = vm.poll_async();
        if find_text(vm.render_if_dirty(&snap), "status:") != Some("status:loading") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(t0.elapsed() < Duration::from_millis(1500), "took {:?}", t0.elapsed());
    assert_eq!(find_text(vm.render_if_dirty(&snap), "status:"), Some("status:hi:ok:true"));
    assert_eq!(fs::read_to_string(root.join("data/note.txt")).unwrap(), "hi");
    vm.shutdown();
    let _ = fs::remove_dir_all(&root);
}
