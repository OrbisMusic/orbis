use crate::mdns_advertise::MdnsAdvertiser;
use crate::pairing_auth::{PairError, PairingManager};
use crate::pwa_assets::{APP_JS, INDEX_HTML, MANIFEST_JSON, STYLES_CSS};
pub use crate::tls_cert::{generate_self_signed_tls, generate_self_signed_tls_with_fp, load_or_create_persistent_tls};
use crate::tls_cert::build_tls_sans;
use crate::ws_hub::{handle_ws_session, is_remote_command_allowed};
use anyhow::Result;
use axum::extract::{Query, Request, State, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::{get, post};
use axum::Router;
use orbis_control::{CoreHandle, TokioRuntimeHost};
use orbis_types::{OrbisCommand, OrbisResponse};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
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
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            bind_addr: "0.0.0.0:47675".parse().unwrap(),
            instance_name: "Orbis Music".into(),
            advertise_mdns: true,
            enable_tls: true,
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
            let tls_bundle = generate_self_signed_tls_with_fp(sans)?;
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
            builder.http1().header_read_timeout(Duration::from_secs(10));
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
        .layer(middleware::from_fn_with_state(state.clone(), security_guard_layer))
        .with_state(state)
}

async fn security_guard_layer(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    if headers.get_all(header::HOST).iter().count() > 1 || headers.get_all(header::ORIGIN).iter().count() > 1 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(host_val) = headers.get(header::HOST) {
        let Ok(host_str) = host_val.to_str() else { return StatusCode::FORBIDDEN.into_response() };
        if !is_allowed_authority(host_str, &st.allowed_hosts) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    if let Some(orig_val) = headers.get(header::ORIGIN) {
        let Ok(orig_str) = orig_val.to_str() else { return StatusCode::FORBIDDEN.into_response() };
        if !is_allowed_origin(orig_str, &st.allowed_hosts) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
        "default-src 'self'; img-src 'self' blob:; connect-src 'self' ws: wss:; frame-ancestors 'none'",
    ));
    resp
}

fn is_allowed_authority(raw: &str, allowed: &[String]) -> bool {
    let h = raw.trim().to_ascii_lowercase();
    if h.is_empty() || h.contains('@') || h.contains('/') || h.contains('?') { return false; }
    let host_only = if let Some(rest) = h.strip_prefix('[') {
        let Some((ip, tail)) = rest.split_once(']') else { return false };
        if !tail.is_empty() && !tail.strip_prefix(':').is_some_and(|p| p.parse::<u16>().is_ok()) { return false; }
        ip
    } else if let Some((host, port)) = h.rsplit_once(':') {
        if port.parse::<u16>().is_err() { return false; }
        host
    } else { h.as_str() };
    allowed.iter().any(|a| a.eq_ignore_ascii_case(host_only))
}

fn is_allowed_origin(origin: &str, allowed: &[String]) -> bool {
    let trimmed = origin.trim();
    let Some(rest) = trimmed.strip_prefix("https://").or_else(|| trimmed.strip_prefix("http://")) else { return false };
    if rest.contains('/') || rest.contains('?') || rest.contains('#') { return false; }
    is_allowed_authority(rest, allowed)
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
        Ok(Err(PairError::InvalidPin { remaining_attempts })) => (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":"Invalid PIN","remaining":remaining_attempts}))),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error":"pairing worker error"}))),
    }
}

fn extract_bearer_header(headers: &HeaderMap) -> Option<String> {
    let auth_val = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let tok = auth_val.strip_prefix("Bearer ")?.trim();
    if tok.is_empty() { None } else { Some(tok.to_string()) }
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

fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) { Some("image/png") }
    else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) { Some("image/jpeg") }
    else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" { Some("image/webp") }
    else { None }
}

async fn api_cover(State(st): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(tok) = extract_bearer_header(&headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    if st.auth.verify_bearer(&tok).is_none() { return StatusCode::UNAUTHORIZED.into_response() }
    let OrbisResponse::Snapshot(snap) = st.core.send(OrbisCommand::GetSnapshot).await else { return StatusCode::NOT_FOUND.into_response() };
    let Some(path) = snap.current_track.and_then(|t| t.cover_path) else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(meta) = tokio::fs::symlink_metadata(&path).await else { return StatusCode::NOT_FOUND.into_response() };
    if !meta.file_type().is_file() || meta.len() > MAX_COVER_BYTES { return StatusCode::NOT_FOUND.into_response() }
    let Ok(file) = tokio::fs::File::open(&path).await else { return StatusCode::NOT_FOUND.into_response() };
    let mut bytes = Vec::with_capacity(meta.len().min(MAX_COVER_BYTES) as usize);
    if file.take(MAX_COVER_BYTES + 1).read_to_end(&mut bytes).await.is_err() || bytes.len() as u64 > MAX_COVER_BYTES {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(mime) = detect_image_mime(&bytes) else { return StatusCode::NOT_FOUND.into_response() };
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

#[allow(dead_code)]
const _DEFAULT_PEER: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
