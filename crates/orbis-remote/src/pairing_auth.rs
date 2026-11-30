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
const LOCKOUT_BASE_SECS: u64 = 60;
/// A client with no failed attempt for this long starts over at lockout level 0.
const LOCKOUT_DECAY_SECS: u64 = 15 * 60;
const MAX_TRACKED_CLIENTS: usize = 256;
const WS_TICKET_TTL_SECS: u64 = 15;
const MAX_WS_TICKETS: usize = 64;

#[derive(Debug, Clone)]
pub struct ActivePin {
    pub code: String,
    pub expires_at: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairError {
    Expired,
    /// This client made `MAX_PIN_ATTEMPTS` wrong guesses and is locked out (other clients are unaffected).
    LockedOut,
    InvalidPin { remaining_attempts: u8 },
    RateLimited,
    Storage,
}

/// Per-client wrong-PIN state; one client's lockout never blocks another.
#[derive(Debug, Clone, Copy)]
struct ClientLockout {
    failed_attempts: u8,
    locked_until: Option<Instant>,
    lockout_level: u32,
    last_failure: Instant,
}

struct RateState {
    per_ip: HashMap<IpAddr, VecDeque<Instant>>,
}

/// QR / 6-digit PIN pairing & revocable bearer token manager with per-client lockout backoff,
/// per-IP rate limiting, atomic single-use PIN consumption, and short-lived WS tickets.
/// Pairing is closed until `rotate_pin` / `current_pin` opens a `PIN_TTL_SECS` window.
pub struct PairingManager {
    db: Option<OrbisDb>,
    pin: Mutex<ActivePin>,
    rate: Mutex<RateState>,
    lockouts: Mutex<HashMap<IpAddr, ClientLockout>>,
    tokens: Mutex<HashMap<String, PairedDevice>>,
    ws_tickets: Mutex<HashMap<String, (String, Instant)>>,
    revoked_tx: broadcast::Sender<String>,
}

/// IPv6 clients are keyed by their /64 so privacy-address rotation can't multiply a host's attempts.
fn client_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6((u128::from(v6) & !((1_u128 << 64) - 1)).into()),
        },
        v4 => v4,
    }
}

/// Key for callers without a peer address (local / tests).
const LOCAL_CLIENT: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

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
        Self {
            db,
            // Starts expired: pairing opens only on demand.
            pin: Mutex::new(ActivePin { code: random_six_digit_pin(), expires_at: Instant::now() }),
            rate: Mutex::new(RateState { per_ip: HashMap::new() }),
            lockouts: Mutex::new(HashMap::new()),
            tokens: Mutex::new(tokens),
            ws_tickets: Mutex::new(HashMap::new()),
            revoked_tx,
        }
    }

    pub fn rotate_pin(&self) -> String {
        let code = random_six_digit_pin();
        let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
        // Lockouts live per client, so rotating (UI redraw / manual rotate) cannot lift one.
        g.code = code.clone();
        g.expires_at = Instant::now() + Duration::from_secs(PIN_TTL_SECS);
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
        let ip = client_key(ip);
        let now = Instant::now();
        let window = Duration::from_secs(RATE_WINDOW_SECS);
        {
            let mut r = self.rate.lock().unwrap_or_else(|e| e.into_inner());
            let q = r.per_ip.entry(ip).or_default();
            while q.front().is_some_and(|&t| now.saturating_duration_since(t) >= window) {
                q.pop_front();
            }
            if q.len() >= MAX_ATTEMPTS_PER_IP {
                return Err(PairError::RateLimited);
            }
            q.push_back(now);
            if r.per_ip.len() > MAX_TRACKED_CLIENTS {
                r.per_ip.retain(|_, v| v.back().is_some_and(|&t| now.saturating_duration_since(t) < window));
            }
        }
        self.pair_as(ip, pin, device_name)
    }

    /// Pairs without a peer address; lockout is tracked under the loopback client.
    pub fn pair_with_pin(&self, pin: &str, device_name: &str) -> Result<(PairedDevice, String), PairError> {
        self.pair_as(LOCAL_CLIENT, pin, device_name)
    }

    fn pair_as(&self, client: IpAddr, pin: &str, device_name: &str) -> Result<(PairedDevice, String), PairError> {
        let now = Instant::now();
        {
            let mut locks = self.lockouts.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(l) = locks.get(&client)
                && l.locked_until.is_none_or(|until| now >= until)
                && now.saturating_duration_since(l.last_failure) >= Duration::from_secs(LOCKOUT_DECAY_SECS)
            {
                locks.remove(&client);
            }
            let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
            if now >= g.expires_at {
                return Err(PairError::Expired);
            }
            if locks.get(&client).is_some_and(|l| l.locked_until.is_some_and(|until| now < until)) {
                return Err(PairError::RateLimited);
            }
            if !ct_eq(pin.trim().as_bytes(), g.code.as_bytes()) {
                if locks.len() >= MAX_TRACKED_CLIENTS {
                    locks.retain(|_, l| l.locked_until.is_some_and(|until| now < until));
                }
                let l = locks.entry(client).or_insert(ClientLockout {
                    failed_attempts: 0,
                    locked_until: None,
                    lockout_level: 0,
                    last_failure: now,
                });
                l.last_failure = now;
                l.failed_attempts = l.failed_attempts.saturating_add(1);
                if l.failed_attempts >= MAX_PIN_ATTEMPTS {
                    let backoff = LOCKOUT_BASE_SECS.saturating_mul(1_u64 << l.lockout_level.min(3)).min(300);
                    l.lockout_level = l.lockout_level.saturating_add(1);
                    l.locked_until = Some(now + Duration::from_secs(backoff));
                    l.failed_attempts = 0;
                    return Err(PairError::LockedOut);
                }
                return Err(PairError::InvalidPin { remaining_attempts: MAX_PIN_ATTEMPTS - l.failed_attempts });
            }
            // Atomic single-use consumption inside the same critical section.
            g.expires_at = now - Duration::from_secs(1);
            g.code = random_six_digit_pin();
            locks.remove(&client);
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
