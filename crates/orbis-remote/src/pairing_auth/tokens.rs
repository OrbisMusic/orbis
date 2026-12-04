use crate::pairing_crypto::{hash_token, random_hex};
use orbis_types::PairedDevice;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

const WS_TICKET_TTL_SECS: u64 = 15;
const MAX_WS_TICKETS: usize = 64;

impl super::PairingManager {
    pub fn verify_bearer(&self, token: &str) -> Option<PairedDevice> {
        let hash = hash_token(token.trim());
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).get(&hash).filter(|d| !d.revoked).cloned()
    }

    /// Issues a short-lived single-use ticket (`15s`) for browser WebSocket authentication without putting the bearer token in URLs.
    pub fn issue_ws_ticket(&self, bearer_token: &str) -> Option<String> {
        let dev = self.verify_bearer(bearer_token)?;
        let ticket = format!("wst_{}", random_hex(24));
        let now = Instant::now();
        let mut g = self.ws_tickets.lock().unwrap_or_else(|e| e.into_inner());
        g.retain(|_, (_, exp)| *exp > now);
        if g.len() >= MAX_WS_TICKETS {
            return None;
        }
        g.insert(hash_token(&ticket), (dev.id, now + Duration::from_secs(WS_TICKET_TTL_SECS)));
        Some(ticket)
    }

    pub fn consume_ws_ticket(&self, ticket: &str) -> Option<PairedDevice> {
        let key = hash_token(ticket.trim());
        let now = Instant::now();
        let (dev_id, exp) = self.ws_tickets.lock().unwrap_or_else(|e| e.into_inner()).remove(&key)?;
        if now >= exp {
            return None;
        }
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).values().find(|d| d.id == dev_id && !d.revoked).cloned()
    }

    pub fn is_device_active(&self, device_id: &str) -> bool {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).values().any(|d| d.id == device_id && !d.revoked)
    }

    pub fn subscribe_revocations(&self) -> broadcast::Receiver<String> {
        self.revoked_tx.subscribe()
    }

    pub fn list_devices(&self) -> Vec<PairedDevice> {
        let mut list: Vec<PairedDevice> = self.tokens.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        list.sort_by_key(|d| std::cmp::Reverse(d.created_at));
        list
    }

    /// Persists the revocation first; memory is only mutated once the DB write succeeded so a revoked device
    /// cannot silently come back on next launch. Returns `Ok(false)` when the id is unknown.
    pub fn revoke_device(&self, id: &str) -> crate::Result<bool> {
        {
            let tokens = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
            if !tokens.values().any(|d| d.id == id) {
                return Ok(false);
            }
        }
        if let Some(ref db) = self.db {
            db.revoke_remote_device(id)?;
        }
        {
            let mut tokens = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
            for dev in tokens.values_mut().filter(|d| d.id == id) {
                dev.revoked = true;
            }
        }
        let _ = self.revoked_tx.send(id.to_string());
        Ok(true)
    }
}
