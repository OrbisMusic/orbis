use crate::mdns_advertise::MdnsAdvertiser;
use crate::pairing_auth::{PairError, PairingManager};
use crate::pwa_assets::{APP_JS, INDEX_HTML, MANIFEST_JSON, STYLES_CSS};
use crate::ws_hub::handle_ws_session;
use anyhow::Result;
use axum::extract::{Query, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Json};
use axum::routing::{get, post};
use axum::Router;
use orbis_control::{CoreHandle, TokioRuntimeHost};
use orbis_types::{OrbisCommand, OrbisResponse};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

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
}

#[derive(Deserialize)]
struct PairRequest {
    pin: String,
    #[serde(default)]
    device_name: String,
}

#[derive(Serialize)]
struct PairResponse {
    device_id: String,
    token: String,
}

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

/// Self-signed TLS 1.3 (`rcgen` + `rustls`) certificate generator for LAN / Tailscale HTTPS+WSS.
pub fn generate_self_signed_tls(san_hosts: Vec<String>) -> Result<Arc<rustls::ServerConfig>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certified = rcgen::generate_simple_self_signed(san_hosts)?;
    let cert_der = CertificateDer::from(certified.cert.der().to_vec());
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der()));
    let cfg = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)?;
    Ok(Arc::new(cfg))
}

pub struct RemoteServer {
    pub local_addr: SocketAddr,
    pub auth: Arc<PairingManager>,
    pub tls_enabled: bool,
    _mdns: Option<MdnsAdvertiser>,
    task: tokio::task::JoinHandle<()>,
}

impl RemoteServer {
    pub fn start(
        rt: &TokioRuntimeHost,
        core: CoreHandle,
        auth: Arc<PairingManager>,
        cfg: RemoteConfig,
    ) -> Result<Self> {
        let state = AppState { core, auth: Arc::clone(&auth) };
        let app = build_router(state);
        let listener = rt.block_on(async { TcpListener::bind(cfg.bind_addr).await })?;
        let local_addr = listener.local_addr()?;

        let mdns = if cfg.advertise_mdns {
            MdnsAdvertiser::start(&cfg.instance_name, local_addr.port()).ok()
        } else {
            None
        };

        let tls_acceptor = if cfg.enable_tls {
            let tls_cfg = generate_self_signed_tls(build_tls_sans(local_addr, &cfg.instance_name))?;
            Some(TlsAcceptor::from(tls_cfg))
        } else {
            None
        };

        let task = rt.spawn(async move {
            if let Some(acceptor) = tls_acceptor {
                serve_tls(listener, acceptor, app).await;
            } else {
                let _ = axum::serve(listener, app).await;
            }
        });

        Ok(Self {
            local_addr,
            auth,
            tls_enabled: cfg.enable_tls,
            _mdns: mdns,
            task,
        })
    }

    pub fn pairing_url(&self, host: &str) -> String {
        let scheme = if self.tls_enabled { "https" } else { "http" };
        let pin = self.auth.current_pin();
        format!("{scheme}://{host}:{}/#pin={pin}", self.local_addr.port())
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn build_tls_sans(local_addr: SocketAddr, instance_name: &str) -> Vec<String> {
    let mut sans = vec![
        "localhost".into(),
        "127.0.0.1".into(),
        "::1".into(),
        "orbis.local".into(),
    ];
    let mdns_host: String = instance_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed = mdns_host.trim_matches('-');
    if !trimmed.is_empty() {
        let candidate = format!("{trimmed}.local");
        if !sans.contains(&candidate) {
            sans.push(candidate);
        }
    }
    if !local_addr.ip().is_unspecified() {
        let ip = local_addr.ip().to_string();
        if !sans.contains(&ip) {
            sans.push(ip);
        }
    }
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0")
        && sock.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = sock.local_addr()
    {
        let ip = addr.ip().to_string();
        if !sans.contains(&ip) {
            sans.push(ip);
        }
    }
    sans
}

async fn serve_tls(listener: TcpListener, acceptor: TlsAcceptor, app: Router) {
    use hyper_util::rt::TokioIo;
    use hyper_util::server::conn::auto::Builder;
    use hyper_util::service::TowerToHyperService;
    use tower::ServiceExt;

    const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

    while let Ok((tcp, _)) = listener.accept().await {
        let acc = acceptor.clone();
        let router = app.clone();
        tokio::spawn(async move {
            let Ok(Ok(tls)) = tokio::time::timeout(TLS_HANDSHAKE_TIMEOUT, acc.accept(tcp)).await else {
                return;
            };
            let svc = TowerToHyperService::new(
                router
                    .into_service()
                    .map_request(|r: axum::http::Request<hyper::body::Incoming>| r.map(axum::body::Body::new)),
            );
            let _ = Builder::new(hyper_util::rt::TokioExecutor::new())
                .serve_connection_with_upgrades(TokioIo::new(tls), svc)
                .await;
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
        .route("/ws", get(ws_upgrade))
        .with_state(state)
}

async fn api_pair(State(st): State<AppState>, Json(req): Json<PairRequest>) -> impl IntoResponse {
    match st.auth.pair_with_pin(&req.pin, &req.device_name) {
        Ok((dev, token)) => (StatusCode::OK, Json(serde_json::json!(PairResponse { device_id: dev.id, token }))),
        Err(PairError::Expired) => (StatusCode::GONE, Json(serde_json::json!({"error":"PIN expired"}))),
        Err(PairError::LockedOutRotated { .. }) => (StatusCode::TOO_MANY_REQUESTS, Json(serde_json::json!({"error":"Too many attempts; PIN rotated"}))),
        Err(PairError::InvalidPin { remaining_attempts }) => (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":"Invalid PIN","remaining":remaining_attempts}))),
    }
}

fn extract_bearer(headers: &HeaderMap, query_tok: Option<&str>) -> Option<String> {
    if let Some(auth_val) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
        && let Some(tok) = auth_val.strip_prefix("Bearer ")
    {
        return Some(tok.trim().to_string());
    }
    query_tok.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

async fn api_ctl(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(cmd): Json<OrbisCommand>,
) -> impl IntoResponse {
    let Some(tok) = extract_bearer(&headers, None) else {
        return (StatusCode::UNAUTHORIZED, Json(OrbisResponse::Error { code: "unauthorized".into(), message: "missing bearer token".into() }));
    };
    if st.auth.verify_bearer(&tok).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(OrbisResponse::Error { code: "unauthorized".into(), message: "invalid or revoked token".into() }));
    }
    let resp = st.core.send(cmd).await;
    (StatusCode::OK, Json(resp))
}

async fn ws_upgrade(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    let Some(tok) = extract_bearer(&headers, q.token.as_deref()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(dev) = st.auth.verify_bearer(&tok) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let core = st.core.clone();
    let auth = Arc::clone(&st.auth);
    let device_id = dev.id;
    ws.on_upgrade(move |socket| handle_ws_session(socket, core, auth, device_id))
}
