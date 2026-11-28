use crate::http_guards::{detect_image_mime, extract_bearer_header, security_guard_layer};
use crate::mdns_advertise::MdnsAdvertiser;
use crate::pairing_auth::{PairError, PairingManager};
use crate::pwa_assets::{APP_JS, INDEX_HTML, MANIFEST_JSON, STYLES_CSS};
pub use crate::tls_cert::{generate_self_signed_tls_with_fp, load_or_create_persistent_tls};
use crate::tls_cert::build_tls_sans;
use crate::ws_hub::{handle_ws_session, is_remote_command_allowed};
use anyhow::Result;
use axum::extract::{Query, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware;
use axum::response::{Html, IntoResponse, Json};
use axum::routing::{get, post};
use axum::Router;
use orbis_control::{CoreHandle, TokioRuntimeHost};
use orbis_types::{OrbisCommand, OrbisResponse};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

const MAX_TCP_CONNS: usize = 64;
const MAX_WS_CONNS: usize = 16;
const MAX_COVER_BYTES: u64 = 8 * 1024 * 1024;
const MAX_WS_MSG_BYTES: usize = 256 * 1024;
const MAX_WS_FRAME_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy)]
struct PeerIp(IpAddr);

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
        Self {
            bind_addr: "0.0.0.0:47675".parse().unwrap(),
            instance_name: "Orbis Music".into(),
            advertise_mdns: true,
            enable_tls: true,
            tls_dir: None,
        }
    }
}

#[derive(Clone)]
struct AppState {
    core: CoreHandle,
    auth: Arc<PairingManager>,
    allowed_hosts: Arc<Vec<String>>,
    ws_sem: Arc<Semaphore>,
}

#[derive(Deserialize)]
struct PairRequest { pin: String, #[serde(default)] device_name: String }

#[derive(Serialize)]
struct PairResponse { device_id: String, token: String }

#[derive(Deserialize)]
struct WsQuery { ticket: Option<String> }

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
        let state = AppState {
            core,
            auth: Arc::clone(&auth),
            allowed_hosts: Arc::new(sans.clone()),
            ws_sem: Arc::new(Semaphore::new(MAX_WS_CONNS)),
        };
        let app = build_router(state);
        let mdns = if cfg.advertise_mdns && !local_addr.ip().is_loopback() {
            MdnsAdvertiser::start(&cfg.instance_name, local_addr.port()).ok()
        } else {
            None
        };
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
    fn drop(&mut self) { self.task.abort(); }
}

async fn serve_connections(listener: TcpListener, acceptor: Option<TlsAcceptor>, app: Router) {
    use hyper_util::rt::TokioIo;
    use hyper_util::server::conn::auto::Builder;
    use hyper_util::service::TowerToHyperService;
    use tower::ServiceExt;

    const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
    let sem = Arc::new(Semaphore::new(MAX_TCP_CONNS));
    loop {
        let (tcp, peer) = match listener.accept().await {
            Ok(pair) => pair,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let Ok(permit) = Arc::clone(&sem).try_acquire_owned() else { continue };
        let acc = acceptor.clone();
        let router = app.clone();
        let peer_ip = PeerIp(peer.ip());
        tokio::spawn(async move {
            let _permit = permit;
            let svc = TowerToHyperService::new(
                router.into_service().map_request(move |mut r: axum::http::Request<hyper::body::Incoming>| {
                    r.extensions_mut().insert(peer_ip);
                    r.map(axum::body::Body::new)
                }),
            );
            let mut builder = Builder::new(hyper_util::rt::TokioExecutor::new());
            builder
                .http1()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10));
            if let Some(tls_acc) = acc {
                let Ok(Ok(tls)) = tokio::time::timeout(HANDSHAKE_TIMEOUT, tls_acc.accept(tcp)).await else { return };
                let _ = builder.serve_connection_with_upgrades(TokioIo::new(tls), svc).await;
            } else {
                let _ = builder.serve_connection_with_upgrades(TokioIo::new(tcp), svc).await;
            }
        });
    }
}

fn build_router(state: AppState) -> Router {
    let hosts = Arc::clone(&state.allowed_hosts);
    Router::new()
        .route("/", get(|| async { Html(INDEX_HTML) }))
        .route("/styles.css", get(|| async { ([(header::CONTENT_TYPE, "text/css")], STYLES_CSS) }))
        .route("/app.js", get(|| async { ([(header::CONTENT_TYPE, "application/javascript")], APP_JS) }))
        .route("/manifest.json", get(|| async { ([(header::CONTENT_TYPE, "application/manifest+json")], MANIFEST_JSON) }))
        .route("/api/pair", post(api_pair))
        .route("/api/ctl", post(api_ctl))
        .route("/api/ws-ticket", post(api_ws_ticket))
        .route("/api/cover", get(api_cover))
        .route("/ws", get(ws_upgrade))
        .layer(middleware::from_fn_with_state(hosts, security_guard_layer))
        .with_state(state)
}

async fn api_pair(State(st): State<AppState>, req_ext: axum::extract::Extension<PeerIp>, Json(req): Json<PairRequest>) -> impl IntoResponse {
    let auth = Arc::clone(&st.auth);
    let ip = req_ext.0.0;
    let res = tokio::task::spawn_blocking(move || auth.pair_with_pin_for_ip(ip, &req.pin, &req.device_name)).await;
    match res {
        Ok(Ok((dev, token))) => (StatusCode::OK, Json(serde_json::json!(PairResponse { device_id: dev.id, token }))),
        Ok(Err(PairError::Expired)) => (StatusCode::GONE, Json(serde_json::json!({"error":"PIN expired"}))),
        Ok(Err(PairError::LockedOutRotated { .. })) => (StatusCode::TOO_MANY_REQUESTS, Json(serde_json::json!({"error":"Too many attempts; pairing locked"}))),
        Ok(Err(PairError::RateLimited)) => (StatusCode::TOO_MANY_REQUESTS, Json(serde_json::json!({"error":"Rate limited; try again later"}))),
        Ok(Err(PairError::Storage)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error":"failed to persist paired device"}))),
        Ok(Err(PairError::InvalidPin { remaining_attempts })) => (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":"Invalid PIN","remaining":remaining_attempts}))),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error":"pairing worker error"}))),
    }
}

async fn api_ws_ticket(State(st): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(tok) = extract_bearer_header(&headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    let Some(ticket) = st.auth.issue_ws_ticket(&tok) else { return StatusCode::UNAUTHORIZED.into_response() };
    (StatusCode::OK, Json(serde_json::json!({ "ticket": ticket }))).into_response()
}

async fn api_ctl(State(st): State<AppState>, headers: HeaderMap, Json(cmd): Json<OrbisCommand>) -> impl IntoResponse {
    let Some(tok) = extract_bearer_header(&headers) else {
        return (StatusCode::UNAUTHORIZED, Json(OrbisResponse::Error { code: "unauthorized".into(), message: "missing bearer token".into() }));
    };
    if st.auth.verify_bearer(&tok).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(OrbisResponse::Error { code: "unauthorized".into(), message: "invalid or revoked token".into() }));
    }
    if !is_remote_command_allowed(&cmd) {
        return (StatusCode::FORBIDDEN, Json(OrbisResponse::Error { code: "forbidden_remote_command".into(), message: "command is restricted to local desktop control".into() }));
    }
    (StatusCode::OK, Json(st.core.send(cmd).await))
}

async fn api_cover(State(st): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(tok) = extract_bearer_header(&headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    if st.auth.verify_bearer(&tok).is_none() { return StatusCode::UNAUTHORIZED.into_response() }
    let OrbisResponse::Snapshot(snap) = st.core.send(OrbisCommand::GetSnapshot).await else { return StatusCode::NOT_FOUND.into_response() };
    let Some(path) = snap.current_track.and_then(|t| t.cover_path) else { return StatusCode::NOT_FOUND.into_response() };
    let loaded = tokio::task::spawn_blocking(move || -> Option<(&'static str, Vec<u8>)> {
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.file_type().is_file() || meta.len() > MAX_COVER_BYTES { return None; }
        let file = std::fs::File::open(&path).ok()?;
        let mut bytes = Vec::with_capacity(meta.len().min(MAX_COVER_BYTES) as usize);
        file.take(MAX_COVER_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_COVER_BYTES { return None; }
        let mime = detect_image_mime(&bytes)?;
        Some((mime, bytes))
    })
    .await
    .ok()
    .flatten();
    let Some((mime, bytes)) = loaded else { return StatusCode::NOT_FOUND.into_response() };
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "no-store")], bytes).into_response()
}

async fn ws_upgrade(State(st): State<AppState>, headers: HeaderMap, Query(q): Query<WsQuery>, ws: WebSocketUpgrade) -> impl IntoResponse {
    let dev = extract_bearer_header(&headers)
        .and_then(|tok| st.auth.verify_bearer(&tok))
        .or_else(|| q.ticket.as_deref().and_then(|t| st.auth.consume_ws_ticket(t)));
    let Some(dev) = dev else { return StatusCode::UNAUTHORIZED.into_response() };
    let Ok(permit) = Arc::clone(&st.ws_sem).try_acquire_owned() else { return StatusCode::SERVICE_UNAVAILABLE.into_response() };
    let (core, auth, device_id) = (st.core.clone(), Arc::clone(&st.auth), dev.id);
    ws.max_message_size(MAX_WS_MSG_BYTES)
        .max_frame_size(MAX_WS_FRAME_BYTES)
        .on_upgrade(move |socket| handle_ws_session(socket, core, auth, device_id, permit))
}
