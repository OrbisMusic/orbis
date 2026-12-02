use crate::http_guards::{detect_image_mime, extract_bearer_header, security_guard_layer};
use crate::pairing_auth::{PairError, PairingManager};
use crate::pwa_assets::{APP_JS, INDEX_HTML, MANIFEST_JSON, STYLES_CSS};
use crate::ws_hub::{forward_remote_command, handle_ws_session, is_remote_command_allowed};
use axum::Router;
use axum::extract::{DefaultBodyLimit, Query, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware;
use axum::response::{Html, IntoResponse, Json};
use axum::routing::{get, post};
use orbis_control::CoreHandle;
use orbis_types::{OrbisCommand, OrbisResponse};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::net::IpAddr;
use std::sync::Arc;
use tokio::sync::Semaphore;

const MAX_COVER_BYTES: u64 = 8 * 1024 * 1024;
const MAX_WS_MSG_BYTES: usize = 256 * 1024;
const MAX_WS_FRAME_BYTES: usize = 64 * 1024;
/// Only JSON commands / PIN posts arrive as bodies.
const MAX_BODY_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy)]
pub(crate) struct PeerIp(pub(crate) IpAddr);

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) core: CoreHandle,
    pub(crate) auth: Arc<PairingManager>,
    pub(crate) allowed_hosts: Arc<Vec<String>>,
    pub(crate) ws_sem: Arc<Semaphore>,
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
    ticket: Option<String>,
}

pub(crate) fn build_router(state: AppState) -> Router {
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
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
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
        Ok(Err(PairError::LockedOut)) => (StatusCode::TOO_MANY_REQUESTS, Json(serde_json::json!({"error":"Too many attempts; pairing locked"}))),
        Ok(Err(PairError::RateLimited)) => (StatusCode::TOO_MANY_REQUESTS, Json(serde_json::json!({"error":"Rate limited; try again later"}))),
        Ok(Err(PairError::Storage)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error":"failed to persist paired device"}))),
        Ok(Err(PairError::InvalidPin { .. })) => (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":"Invalid PIN"}))),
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
        return (
            StatusCode::UNAUTHORIZED,
            Json(orbis_control::response_json(&OrbisResponse::Error { code: "unauthorized".into(), message: "missing bearer token".into() })),
        );
    };
    if st.auth.verify_bearer(&tok).is_none() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(orbis_control::response_json(&OrbisResponse::Error { code: "unauthorized".into(), message: "invalid or revoked token".into() })),
        );
    }
    if !is_remote_command_allowed(&cmd) {
        return (
            StatusCode::FORBIDDEN,
            Json(orbis_control::response_json(&OrbisResponse::Error {
                code: "forbidden_remote_command".into(),
                message: "command is restricted to local desktop control".into(),
            })),
        );
    }
    let resp = forward_remote_command(&st.core, cmd).await;
    (StatusCode::OK, Json(orbis_control::response_json(&resp)))
}

async fn api_cover(State(st): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(tok) = extract_bearer_header(&headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    if st.auth.verify_bearer(&tok).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let OrbisResponse::Snapshot(snap) = st.core.send(OrbisCommand::GetSnapshot).await else { return StatusCode::NOT_FOUND.into_response() };
    let Some(path) = snap.current_track.and_then(|t| t.cover_path) else { return StatusCode::NOT_FOUND.into_response() };
    let loaded = tokio::task::spawn_blocking(move || -> Option<(&'static str, Vec<u8>)> {
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.file_type().is_file() || meta.len() > MAX_COVER_BYTES {
            return None;
        }
        let file = std::fs::File::open(&path).ok()?;
        let mut bytes = Vec::with_capacity(meta.len().min(MAX_COVER_BYTES) as usize);
        file.take(MAX_COVER_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_COVER_BYTES {
            return None;
        }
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
    let dev =
        extract_bearer_header(&headers).and_then(|tok| st.auth.verify_bearer(&tok)).or_else(|| q.ticket.as_deref().and_then(|t| st.auth.consume_ws_ticket(t)));
    let Some(dev) = dev else { return StatusCode::UNAUTHORIZED.into_response() };
    let Ok(permit) = Arc::clone(&st.ws_sem).try_acquire_owned() else { return StatusCode::SERVICE_UNAVAILABLE.into_response() };
    let (core, auth, device_id) = (st.core.clone(), Arc::clone(&st.auth), dev.id);
    ws.max_message_size(MAX_WS_MSG_BYTES).max_frame_size(MAX_WS_FRAME_BYTES).on_upgrade(move |socket| handle_ws_session(socket, core, auth, device_id, permit))
}
