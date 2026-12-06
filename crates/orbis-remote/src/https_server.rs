use crate::error::Result;
use crate::http_routes::{AppState, PeerIp, build_router};
use crate::mdns_advertise::MdnsAdvertiser;
use crate::pairing_auth::PairingManager;
use crate::tls_cert::build_tls_sans;
pub use crate::tls_cert::{generate_self_signed_tls_with_fp, load_or_create_persistent_tls};
use axum::Router;
use orbis_control::{CoreHandle, TokioRuntimeHost};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

const MAX_TCP_CONNS: usize = 64;
const MAX_WS_CONNS: usize = 16;
/// Open connections one peer address may hold, so a single LAN host cannot take every slot.
const MAX_CONNS_PER_IP: u8 = 8;

/// One peer's claim on the per-address table; released when its connection task ends, however it ends.
struct PeerSlot {
    table: Arc<std::sync::Mutex<std::collections::HashMap<std::net::IpAddr, u8>>>,
    ip: std::net::IpAddr,
}

impl PeerSlot {
    fn claim(table: &Arc<std::sync::Mutex<std::collections::HashMap<std::net::IpAddr, u8>>>, ip: std::net::IpAddr) -> Option<Self> {
        let mut t = table.lock().unwrap_or_else(|e| e.into_inner());
        let n = t.entry(ip).or_insert(0);
        (*n < MAX_CONNS_PER_IP).then(|| {
            *n += 1;
            Self { table: Arc::clone(table), ip }
        })
    }
}

impl Drop for PeerSlot {
    fn drop(&mut self) {
        let mut t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = t.get_mut(&self.ip) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                t.remove(&self.ip);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct RemoteConfig {
    pub bind_addr: SocketAddr,
    pub instance_name: String,
    pub advertise_mdns: bool,
    pub enable_tls: bool,
    /// When set, the self-signed TLS identity is persisted here so the pinned fingerprint survives restarts.
    pub tls_dir: Option<PathBuf>,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self { bind_addr: SocketAddr::from(([0, 0, 0, 0], 47675)), instance_name: "Orbis Music".into(), advertise_mdns: true, enable_tls: true, tls_dir: None }
    }
}

pub struct RemoteServer {
    pub local_addr: SocketAddr,
    pub auth: Arc<PairingManager>,
    pub tls_enabled: bool,
    pub cert_fingerprint_sha256: Option<String>,
    _mdns: Option<MdnsAdvertiser>,
    task: tokio::task::JoinHandle<()>,
}

impl RemoteServer {
    pub fn start(rt: &TokioRuntimeHost, core: CoreHandle, auth: Arc<PairingManager>, cfg: RemoteConfig) -> Result<Self> {
        let listener = rt.block_on(async { TcpListener::bind(cfg.bind_addr).await })?;
        let local_addr = listener.local_addr()?;
        let sans = build_tls_sans(local_addr, &cfg.instance_name);
        let state = AppState { core, auth: Arc::clone(&auth), allowed_hosts: Arc::new(sans.clone()), ws_sem: Arc::new(Semaphore::new(MAX_WS_CONNS)) };
        let app = build_router(state);
        let mdns = if cfg.advertise_mdns && !local_addr.ip().is_loopback() { MdnsAdvertiser::start(&cfg.instance_name, local_addr.port()).ok() } else { None };
        let (tls_acceptor, cert_fp) = if cfg.enable_tls {
            let tls_bundle = match &cfg.tls_dir {
                Some(dir) => load_or_create_persistent_tls(dir, sans)?,
                None => generate_self_signed_tls_with_fp(sans)?,
            };
            (Some(TlsAcceptor::from(tls_bundle.server_config)), Some(tls_bundle.cert_fingerprint_sha256))
        } else {
            (None, None)
        };
        let task = rt.spawn(async move { serve_connections(listener, tls_acceptor, app).await });
        Ok(Self { local_addr, auth, tls_enabled: cfg.enable_tls, cert_fingerprint_sha256: cert_fp, _mdns: mdns, task })
    }

    pub fn pairing_url(&self, host: &str) -> String {
        let scheme = if self.tls_enabled { "https" } else { "http" };
        let pin = self.auth.current_pin();
        match &self.cert_fingerprint_sha256 {
            Some(fp) => format!("{scheme}://{host}:{}/#pin={pin}&fp={fp}", self.local_addr.port()),
            None => format!("{scheme}://{host}:{}/#pin={pin}", self.local_addr.port()),
        }
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve_connections(listener: TcpListener, acceptor: Option<TlsAcceptor>, app: Router) {
    use hyper_util::rt::TokioIo;
    use hyper_util::server::conn::auto::Builder;
    use hyper_util::service::TowerToHyperService;
    use tower::ServiceExt;

    const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
    let sem = Arc::new(Semaphore::new(MAX_TCP_CONNS));
    let per_ip = Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
    loop {
        let (tcp, peer) = match listener.accept().await {
            Ok(pair) => pair,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let Some(slot) = PeerSlot::claim(&per_ip, peer.ip()) else { continue };
        let Ok(permit) = Arc::clone(&sem).try_acquire_owned() else { continue };
        let acc = acceptor.clone();
        let router = app.clone();
        let peer_ip = PeerIp(peer.ip());
        tokio::spawn(async move {
            let (_permit, _slot) = (permit, slot);
            let svc = TowerToHyperService::new(router.into_service().map_request(move |mut r: axum::http::Request<hyper::body::Incoming>| {
                r.extensions_mut().insert(peer_ip);
                r.map(axum::body::Body::new)
            }));
            // HTTP/1 only (the PWA and the WebSocket need no h2): its header timeout then also frees a silent peer's slot.
            let mut builder = Builder::new(hyper_util::rt::TokioExecutor::new()).http1_only();
            builder.http1().timer(hyper_util::rt::TokioTimer::new()).header_read_timeout(Duration::from_secs(10));
            if let Some(tls_acc) = acc {
                let Ok(Ok(tls)) = tokio::time::timeout(HANDSHAKE_TIMEOUT, tls_acc.accept(tcp)).await else { return };
                let _ = builder.serve_connection_with_upgrades(TokioIo::new(tls), svc).await;
            } else {
                let _ = builder.serve_connection_with_upgrades(TokioIo::new(tcp), svc).await;
            }
        });
    }
}
