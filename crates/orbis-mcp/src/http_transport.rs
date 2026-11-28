use crate::mcp_server::OrbisMcpServer;
use anyhow::Result;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

#[derive(Clone)]
struct HttpMcpState {
    server: OrbisMcpServer,
    token: Arc<String>,
    loopback_only: bool,
}

/// Runs optional localhost Streamable HTTP MCP transport (`127.0.0.1:47674/mcp`).
/// Returns the bound address and the active Bearer token (from `ORBIS_MCP_TOKEN` or freshly generated).
pub async fn serve_http_mcp(
    server: OrbisMcpServer,
    bind_addr: SocketAddr,
) -> Result<(SocketAddr, String)> {
    let token = std::env::var("ORBIS_MCP_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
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
    let state = HttpMcpState {
        server,
        token: Arc::new(bearer_token),
        loopback_only: bind_addr.ip().is_loopback(),
    };
    let app = Router::new()
        .route("/mcp", post(handle_http_mcp))
        .route("/mcp/events", get(handle_http_sse))
        .with_state(state);
    let listener = TcpListener::bind(bind_addr).await?;
    let local = listener.local_addr()?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(local)
}

fn verify_http_guards(
    st: &HttpMcpState,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, Json<Value>)> {
    if st.loopback_only {
        let host = headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !is_loopback_host(host) {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "forbidden host header" })),
            ));
        }
        if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
            && !is_loopback_origin(origin)
        {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "forbidden origin header" })),
            ));
        }
    }
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");
    if provided.is_empty() || !ct_eq(provided.as_bytes(), st.token.as_bytes()) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "missing or invalid bearer token" })),
        ));
    }
    Ok(())
}

async fn handle_http_mcp(
    State(st): State<HttpMcpState>,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> (StatusCode, Json<Value>) {
    if let Err(err) = verify_http_guards(&st, &headers) {
        return err;
    }
    match st.server.handle_rpc(req).await {
        Some(resp) => (StatusCode::OK, Json(resp)),
        None => (StatusCode::ACCEPTED, Json(json!({ "ok": true }))),
    }
}

/// Streamable HTTP Server-Sent Events endpoint pushing live `notifications/resources/updated`.
async fn handle_http_sse(State(st): State<HttpMcpState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(err) = verify_http_guards(&st, &headers) {
        return err.into_response();
    }
    let events_rx = st.server.core().subscribe_events();
    let server = st.server.clone();
    let stream = futures_util::stream::unfold(
        (events_rx, server, Vec::new()),
        |(rx, srv, mut pending)| async move {
            loop {
                if let Some(val) = pending.pop() {
                    let data = serde_json::to_string(&val).unwrap_or_default();
                    return Some((
                        Ok::<Event, Infallible>(Event::default().event("message").data(data)),
                        (rx, srv, pending),
                    ));
                }
                let Ok(ev) = rx.recv().await else { return None };
                let mut notes = srv.notifications_for_event(&ev).await;
                notes.reverse();
                pending = notes;
            }
        },
    );
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

fn is_loopback_host(raw: &str) -> bool {
    let h = raw.trim().to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    let host_only = if let Some(rest) = h.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        h.split(':').next().unwrap_or("")
    };
    matches!(host_only, "localhost" | "127.0.0.1" | "::1")
}

fn is_loopback_origin(origin: &str) -> bool {
    let rest = origin
        .trim()
        .strip_prefix("http://")
        .or_else(|| origin.trim().strip_prefix("https://"))
        .unwrap_or("");
    let authority = rest.split('/').next().unwrap_or("");
    is_loopback_host(authority)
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
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
