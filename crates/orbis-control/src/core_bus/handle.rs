use async_channel::{Receiver, Sender};
use orbis_dsp::MeterTap;
use orbis_types::{CoreEvent, MeterTapSnapshot, OrbisCommand, OrbisResponse};
use std::sync::{Arc, Mutex};

pub type RpcRequest = (OrbisCommand, Sender<OrbisResponse>);

/// Executor-agnostic handle (`async-channel`) shared by GPUI UI, UDS daemon, MCP server, and Remote WS.
/// Backed transparently by local `OrbisCore`, UDS `orbis.sock`, or remote Mac WebSocket (`orbis --connect`).
#[derive(Clone)]
pub struct CoreHandle {
    req_tx: Sender<RpcRequest>,
    event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
    meter_tap: Option<Arc<MeterTap>>,
}

impl CoreHandle {
    pub fn from_channel(
        req_tx: Sender<RpcRequest>,
        event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
    ) -> Self {
        Self {
            req_tx,
            event_subs,
            meter_tap: None,
        }
    }

    pub fn with_meter_tap(mut self, tap: Arc<MeterTap>) -> Self {
        self.meter_tap = Some(tap);
        self
    }

    pub fn meter_snapshot_fast(&self) -> Option<MeterTapSnapshot> {
        self.meter_tap.as_ref().map(|t| t.snapshot())
    }

    pub async fn send(&self, cmd: OrbisCommand) -> OrbisResponse {
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send((cmd, tx)).await.is_err() {
            return OrbisResponse::Error {
                code: "disconnected".into(),
                message: "OrbisCore channel closed".into(),
            };
        }
        rx.recv().await.unwrap_or_else(|_| OrbisResponse::Error {
            code: "dropped".into(),
            message: "OrbisCore dropped reply".into(),
        })
    }

    pub fn send_blocking(&self, cmd: OrbisCommand) -> OrbisResponse {
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send_blocking((cmd, tx)).is_err() {
            return OrbisResponse::Error {
                code: "disconnected".into(),
                message: "OrbisCore channel closed".into(),
            };
        }
        rx.recv_blocking().unwrap_or_else(|_| OrbisResponse::Error {
            code: "dropped".into(),
            message: "OrbisCore dropped reply".into(),
        })
    }

    pub fn subscribe_events(&self) -> Receiver<CoreEvent> {
        let (tx, rx) = async_channel::bounded(64);
        if let Ok(mut subs) = self.event_subs.lock() {
            subs.retain(|s| !s.is_closed());
            subs.push(tx);
        }
        rx
    }
}
