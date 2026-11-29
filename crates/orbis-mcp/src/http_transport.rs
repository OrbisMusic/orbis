use crate::mcp_server::OrbisMcpServer;
use anyhow::Result;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

const MAX_HTTP_MCP_BODY_BYTES: usize = 256 * 1024;
const MAX_SSE_CONNECTIONS: usize = 16;

#[derive(Clone)]
struct HttpMcpState {
    server: OrbisMcpServer,
    token: Arc<String>,
    sse_slots: Arc<Semaphore>,
}

/// Runs optional localhost Streamable HTTP MCP transport (`127.0.0.1:47674/mcp`).
/// Returns the bound address and the active Bearer token (from `ORBIS_MCP_TOKEN` >= 16 bytes or freshly generated).
pub async fn serve_http_mcp(
    server: OrbisMcpServer,
    bind_addr: SocketAddr,
) -> Result<(SocketAddr, String)> {
    let token = std::env::var("ORBIS_MCP_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() >= 16)
        .unwrap_or_else(generate_mcp_token);
    let local = serve_http_mcp_with_token(server, bind_addr, token.clone()).await?;
    Ok((local, token))
}

/// Runs Streamable HTTP MCP transport secured with an explicit Bearer token and DNS-rebinding/Origin guards.
pub async fn serve_http_mcp_with_token(
    server: OrbisMcpServer,
    bind_addr: SocketAddr,
    bearer_token: String,
) -> Result<SocketAddr> {
    // Plain HTTP with a bearer token: on a LAN address anyone sniffing one request gets full control.
    anyhow::ensure!(bind_addr.ip().is_loopback(), "MCP HTTP transport only binds to loopback, got {bind_addr}");
    let state = HttpMcpState {
        server,
        token: Arc::new(bearer_token),
        sse_slots: Arc::new(Semaphore::new(MAX_SSE_CONNECTIONS)),
    };
    let app = Router::new()
        .route("/mcp", post(handle_http_mcp))
        .route("/mcp/events", get(handle_http_sse))
        .layer(middleware::from_fn_with_state(state.clone(), http_guard_middleware))
        .layer(DefaultBodyLimit::max(MAX_HTTP_MCP_BODY_BYTES))
        .with_state(state);
    let listener = TcpListener::bind(bind_addr).await?;
    let local = listener.local_addr()?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(local)
}

async fn http_guard_middleware(
    State(st): State<HttpMcpState>,
    req: Request,
    next: Next,
) -> Response {
    if let Err(err) = verify_http_guards(&st, req.headers()) {
        return err.into_response();
    }
    next.run(req).await
}

fn verify_http_guards(st: &HttpMcpState, headers: &HeaderMap) -> Result<(), (StatusCode, Json<Value>)> {
    if headers.get_all(header::HOST).iter().count() != 1 {
        return Err((StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden host header" }))));
    }
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !is_loopback_host(host) {
        return Err((StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden host header" }))));
    }
    let origin_count = headers.get_all(header::ORIGIN).iter().count();
    if origin_count > 1 {
        return Err((StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden origin header" }))));
    }
    if let Some(raw_origin) = headers.get(header::ORIGIN) {
        let Ok(origin) = raw_origin.to_str() else {
            return Err((StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden origin header" }))));
        };
        if !is_loopback_origin(origin) {
            return Err((StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden origin header" }))));
        }
    }
    if headers.get_all(header::AUTHORIZATION).iter().count() != 1 {
        return Err((StatusCode::UNAUTHORIZED, Json(json!({ "error": "missing or invalid bearer token" }))));
    }
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");
    if provided.is_empty() || !ct_eq(provided.as_bytes(), st.token.as_bytes()) {
        return Err((StatusCode::UNAUTHORIZED, Json(json!({ "error": "missing or invalid bearer token" }))));
    }
    Ok(())
}

async fn handle_http_mcp(
    State(st): State<HttpMcpState>,
    Json(req): Json<Value>,
) -> (StatusCode, Json<Value>) {
    match st.server.handle_rpc(req).await {
        Some(resp) => (StatusCode::OK, Json(resp)),
        None => (StatusCode::ACCEPTED, Json(json!({ "ok": true }))),
    }
}

/// Streamable HTTP Server-Sent Events endpoint pushing live `notifications/resources/updated`.
async fn handle_http_sse(State(st): State<HttpMcpState>) -> impl IntoResponse {
    let Ok(permit) = Arc::clone(&st.sse_slots).try_acquire_owned() else {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "too many SSE connections" }))).into_response();
    };
    let events_rx = st.server.core().subscribe_events();
    let server = st.server.clone();
    let stream = futures_util::stream::unfold(
        (events_rx, server, Vec::new(), permit),
        |(rx, srv, mut pending, permit)| async move {
            loop {
                if let Some(val) = pending.pop() {
                    let data = serde_json::to_string(&val).unwrap_or_default();
                    return Some((Ok::<Event, Infallible>(Event::default().event("message").data(data)), (rx, srv, pending, permit)));
                }
                let Ok(ev) = rx.recv().await else { return None };
                let mut notes = srv.notifications_for_event(&ev).await;
                notes.reverse();
                pending = notes;
            }
        },
    );
    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

pub fn is_loopback_host(raw: &str) -> bool {
    let h = raw.trim().to_ascii_lowercase();
    if h.is_empty() || h.bytes().any(|b| b.is_ascii_control() || matches!(b, b'@' | b'/' | b'?' | b'#' | b'\\' | b' ')) {
        return false;
    }
    if let Some(rest) = h.strip_prefix('[') {
        let Some((inner, after)) = rest.split_once(']') else { return false };
        if inner != "::1" { return false; }
        return after.is_empty() || after.strip_prefix(':').is_some_and(|p| p.parse::<u16>().is_ok());
    }
    let (host_only, port) = match h.split_once(':') {
        Some((host, p)) => (host, Some(p)),
        None => (h.as_str(), None),
    };
    if let Some(p) = port && p.parse::<u16>().is_err() {
        return false;
    }
    matches!(host_only, "localhost" | "127.0.0.1")
}

pub fn is_loopback_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    let Some(rest) = trimmed.strip_prefix("http://").or_else(|| trimmed.strip_prefix("https://")) else {
        return false;
    };
    if rest.contains('/') || rest.contains('?') || rest.contains('#') || rest.contains('@') {
        return false;
    }
    is_loopback_host(rest)
}

fn generate_mcp_token() -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("OS CSPRNG unavailable");
    let mut out = String::with_capacity(72);
    out.push_str("orb_mcp_");
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff = (a.len() ^ b.len()) as u64;
    for i in 0..max_len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= u64::from(std::hint::black_box(x ^ y));
    }
    std::hint::black_box(diff) == 0
}
