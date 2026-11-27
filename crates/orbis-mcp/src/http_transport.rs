use crate::mcp_server::OrbisMcpServer;
use anyhow::Result;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::post;
use axum::Router;
use serde_json::{Value, json};
use std::net::SocketAddr;
use tokio::net::TcpListener;

/// Runs optional localhost Streamable HTTP MCP transport (`127.0.0.1:47674/mcp`).
pub async fn serve_http_mcp(server: OrbisMcpServer, bind_addr: SocketAddr) -> Result<SocketAddr> {
    let app = Router::new()
        .route("/mcp", post(handle_http_mcp))
        .with_state(server);
    let listener = TcpListener::bind(bind_addr).await?;
    let local = listener.local_addr()?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(local)
}

async fn handle_http_mcp(
    State(server): State<OrbisMcpServer>,
    Json(req): Json<Value>,
) -> (StatusCode, Json<Value>) {
    match server.handle_rpc(req).await {
        Some(resp) => (StatusCode::OK, Json(resp)),
        None => (StatusCode::ACCEPTED, Json(json!({ "ok": true }))),
    }
}
