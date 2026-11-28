pub(crate) use crate::pairing_crypto::{ct_eq, random_hex, random_six_digit_pin};
pub use crate::pairing_crypto::{build_qr_matrix, hash_token};
use orbis_db::OrbisDb;
use orbis_types::PairedDevice;
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

pub const PIN_TTL_SECS: u64 = 30;
pub const MAX_PIN_ATTEMPTS: u8 = 5;
const RATE_WINDOW_SECS: u64 = 60;
const MAX_ATTEMPTS_PER_IP: usize = 5;
const MAX_ATTEMPTS_GLOBAL: usize = 15;
const LOCKOUT_BASE_SECS: u64 = 60;
const WS_TICKET_TTL_SECS: u64 = 15;
const MAX_WS_TICKETS: usize = 64;

#[derive(Debug, Clone)]
pub struct ActivePin {
    pub code: String,
    pub expires_at: Instant,
    pub failed_attempts: u8,
    pub locked_until: Option<Instant>,
    pub lockout_level: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairError {
    Expired,
    LockedOutRotated { new_pin: String },
    InvalidPin { remaining_attempts: u8 },
    RateLimited,
    Storage,
}

struct RateState {
    per_ip: HashMap<IpAddr, VecDeque<Instant>>,
    global: VecDeque<Instant>,
}

/// QR / 6-digit PIN pairing & revocable bearer token manager with lockout backoff,
/// per-IP/global rate limiting, atomic single-use PIN consumption, and short-lived WS tickets.
pub struct PairingManager {
    db: Option<OrbisDb>,
    pin: Mutex<ActivePin>,
    rate: Mutex<RateState>,
    tokens: Mutex<HashMap<String, PairedDevice>>,
    ws_tickets: Mutex<HashMap<String, (String, Instant)>>,
    revoked_tx: broadcast::Sender<String>,
}

impl PairingManager {
    pub fn new(db: Option<OrbisDb>) -> Self {
        let mut tokens = HashMap::new();
        if let Some(ref d) = db
            && let Ok(rows) = d.list_remote_devices()
        {
            for (dev, hash) in rows {
                tokens.insert(hash, dev);
            }
        }
        let (revoked_tx, _) = broadcast::channel(64);
        let mgr = Self {
            db,
            pin: Mutex::new(ActivePin {
                code: String::new(),
                expires_at: Instant::now(),
                failed_attempts: 0,
                locked_until: None,
                lockout_level: 0,
            }),
            rate: Mutex::new(RateState { per_ip: HashMap::new(), global: VecDeque::new() }),
            tokens: Mutex::new(tokens),
            ws_tickets: Mutex::new(HashMap::new()),
            revoked_tx,
        };
        let _ = mgr.rotate_pin();
        mgr
    }

    pub fn rotate_pin(&self) -> String {
        let code = random_six_digit_pin();
        let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
        // Lockout state survives rotation so a UI redraw / manual rotate cannot lift an active lockout.
        g.code = code.clone();
        g.expires_at = Instant::now() + Duration::from_secs(PIN_TTL_SECS);
        g.failed_attempts = 0;
        code
    }

    pub fn current_pin(&self) -> String {
        let g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
        if Instant::now() >= g.expires_at {
            drop(g);
            return self.rotate_pin();
        }
        g.code.clone()
    }

    /// Forces the active PIN to expire immediately (modal close / cancel / tests).
    pub fn expire_pin_now(&self) {
        let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
        g.expires_at = Instant::now() - Duration::from_secs(1);
    }

    pub fn pair_with_pin_for_ip(&self, ip: IpAddr, pin: &str, device_name: &str) -> Result<(PairedDevice, String), PairError> {
        let now = Instant::now();
        let window = Duration::from_secs(RATE_WINDOW_SECS);
        {
            let mut r = self.rate.lock().unwrap_or_else(|e| e.into_inner());
            while r.global.front().is_some_and(|&t| now.saturating_duration_since(t) >= window) {
                r.global.pop_front();
            }
            if r.global.len() >= MAX_ATTEMPTS_GLOBAL {
                return Err(PairError::RateLimited);
            }
            let q = r.per_ip.entry(ip).or_default();
            while q.front().is_some_and(|&t| now.saturating_duration_since(t) >= window) {
                q.pop_front();
            }
            if q.len() >= MAX_ATTEMPTS_PER_IP {
                return Err(PairError::RateLimited);
            }
            q.push_back(now);
            r.global.push_back(now);
            if r.per_ip.len() > 256 {
                r.per_ip.retain(|_, v| v.back().is_some_and(|&t| now.saturating_duration_since(t) < window));
            }
        }
        self.pair_with_pin(pin, device_name)
    }

    pub fn pair_with_pin(&self, pin: &str, device_name: &str) -> Result<(PairedDevice, String), PairError> {
        let now = Instant::now();
        {
            let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
            if now >= g.expires_at {
                return Err(PairError::Expired);
            }
            if g.locked_until.is_some_and(|until| now < until) {
                return Err(PairError::RateLimited);
            }
            if !ct_eq(pin.trim().as_bytes(), g.code.as_bytes()) {
                g.failed_attempts = g.failed_attempts.saturating_add(1);
                if g.failed_attempts >= MAX_PIN_ATTEMPTS {
                    // Close pairing window & apply exponential lockout — NEVER extend TTL on failed attempts.
                    let backoff = LOCKOUT_BASE_SECS.saturating_mul(1_u64 << g.lockout_level.min(3)).min(300);
                    g.lockout_level = g.lockout_level.saturating_add(1);
                    g.locked_until = Some(now + Duration::from_secs(backoff));
                    g.expires_at = now - Duration::from_secs(1);
                    g.failed_attempts = 0;
                    let new_pin = random_six_digit_pin();
                    g.code = new_pin.clone();
                    return Err(PairError::LockedOutRotated { new_pin });
                }
                return Err(PairError::InvalidPin {
                    remaining_attempts: MAX_PIN_ATTEMPTS - g.failed_attempts,
                });
            }
            // Atomic single-use consumption inside the same critical section.
            g.expires_at = now - Duration::from_secs(1);
            g.code = random_six_digit_pin();
            g.failed_attempts = 0;
            g.locked_until = None;
        }
        let token = format!("orb_{}", random_hex(32));
        let hash = hash_token(&token);
        let clean_name: String = device_name
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        let dev = PairedDevice {
            id: format!("dev-{}", random_hex(8)),
            name: if clean_name.is_empty() { "Orbis Remote".into() } else { clean_name },
            created_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            revoked: false,
        };
        if let Some(ref db) = self.db
            && db.save_remote_device(dev.clone(), hash.clone()).is_err()
        {
            return Err(PairError::Storage);
        }
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).insert(hash, dev.clone());
        Ok((dev, token))
    }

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

    pub fn subscribe_revocations(&self) -> broadcast::Receiver<String> { self.revoked_tx.subscribe() }

    pub fn list_devices(&self) -> Vec<PairedDevice> {
        let mut list: Vec<PairedDevice> = self.tokens.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        list.sort_by_key(|d| std::cmp::Reverse(d.created_at));
        list
    }

    /// Persists the revocation first; memory is only mutated once the DB write succeeded so a revoked device
    /// cannot silently come back on next launch. Returns `Ok(false)` when the id is unknown.
    pub fn revoke_device(&self, id: &str) -> anyhow::Result<bool> {
        let mut tokens = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        if !tokens.values().any(|d| d.id == id) {
            return Ok(false);
        }
        if let Some(ref db) = self.db {
            db.revoke_remote_device(id)?;
        }
        for dev in tokens.values_mut().filter(|d| d.id == id) {
            dev.revoked = true;
        }
        drop(tokens);
        let _ = self.revoked_tx.send(id.to_string());
        Ok(true)
    }
}
