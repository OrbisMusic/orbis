use orbis_db::OrbisDb;
use orbis_types::PairedDevice;
use qrcode::QrCode;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

pub const PIN_TTL_SECS: u64 = 30;
pub const MAX_PIN_ATTEMPTS: u8 = 5;

#[derive(Debug, Clone)]
pub struct ActivePin {
    pub code: String,
    pub expires_at: Instant,
    pub failed_attempts: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairError {
    Expired,
    LockedOutRotated { new_pin: String },
    InvalidPin { remaining_attempts: u8 },
}

/// QR / 6-digit PIN pairing & revocable bearer token manager (`30s` TTL, `5`-attempt brute-force lockout).
pub struct PairingManager {
    db: Option<OrbisDb>,
    pin: Mutex<ActivePin>,
    tokens: Mutex<HashMap<String, PairedDevice>>,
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
            }),
            tokens: Mutex::new(tokens),
            revoked_tx,
        };
        let _ = mgr.rotate_pin();
        mgr
    }

    pub fn rotate_pin(&self) -> String {
        let code = random_six_digit_pin();
        let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
        *g = ActivePin {
            code: code.clone(),
            expires_at: Instant::now() + Duration::from_secs(PIN_TTL_SECS),
            failed_attempts: 0,
        };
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

    /// Forces the active PIN to expire immediately (used in tests & manual cancel).
    pub fn expire_pin_now(&self) {
        let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
        g.expires_at = Instant::now() - Duration::from_secs(1);
    }

    pub fn pair_with_pin(
        &self,
        pin: &str,
        device_name: &str,
    ) -> Result<(PairedDevice, String), PairError> {
        let mut g = self.pin.lock().unwrap_or_else(|e| e.into_inner());
        if Instant::now() >= g.expires_at {
            return Err(PairError::Expired);
        }
        if !ct_eq(pin.trim().as_bytes(), g.code.as_bytes()) {
            g.failed_attempts = g.failed_attempts.saturating_add(1);
            if g.failed_attempts >= MAX_PIN_ATTEMPTS {
                drop(g);
                let new_pin = self.rotate_pin();
                return Err(PairError::LockedOutRotated { new_pin });
            }
            return Err(PairError::InvalidPin {
                remaining_attempts: MAX_PIN_ATTEMPTS - g.failed_attempts,
            });
        }
        drop(g);
        let _ = self.rotate_pin();
        // Full 256-bit cryptographically secure random bearer token.
        let token = format!("orb_{}", random_hex(32));
        let hash = hash_token(&token);
        let dev = PairedDevice {
            id: format!("dev-{}", random_hex(8)),
            name: if device_name.trim().is_empty() {
                "Orbis Remote".into()
            } else {
                device_name.trim().to_string()
            },
            created_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            revoked: false,
        };
        if let Some(ref db) = self.db {
            let _ = db.save_remote_device(dev.clone(), hash.clone());
        }
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(hash, dev.clone());
        Ok((dev, token))
    }

    pub fn verify_bearer(&self, token: &str) -> Option<PairedDevice> {
        let hash = hash_token(token.trim());
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&hash)
            .filter(|d| !d.revoked)
            .cloned()
    }

    pub fn is_device_active(&self, device_id: &str) -> bool {
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .any(|d| d.id == device_id && !d.revoked)
    }

    pub fn subscribe_revocations(&self) -> broadcast::Receiver<String> {
        self.revoked_tx.subscribe()
    }

    pub fn list_devices(&self) -> Vec<PairedDevice> {
        let mut list: Vec<PairedDevice> = self
            .tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect();
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        list
    }

    pub fn revoke_device(&self, id: &str) -> bool {
        let mut found = false;
        for dev in self
            .tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values_mut()
        {
            if dev.id == id {
                dev.revoked = true;
                found = true;
            }
        }
        if found {
            if let Some(ref db) = self.db {
                let _ = db.revoke_remote_device(id);
            }
            let _ = self.revoked_tx.send(id.to_string());
        }
        found
    }
}

fn fill_random(buf: &mut [u8]) {
    getrandom::fill(buf).expect("OS CSPRNG unavailable");
}

fn random_six_digit_pin() -> String {
    const LIMIT: u32 = u32::MAX - (u32::MAX % 1_000_000);
    let mut bytes = [0u8; 4];
    loop {
        fill_random(&mut bytes);
        let n = u32::from_le_bytes(bytes);
        if n < LIMIT {
            return format!("{:06}", n % 1_000_000);
        }
    }
}

fn random_hex(n_bytes: usize) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = vec![0u8; n_bytes];
    fill_random(&mut bytes);
    let mut out = String::with_capacity(n_bytes * 2);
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

pub fn hash_token(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

/// Builds a scannable QR code boolean grid (`width x width`) for the native GPUI pairing modal.
pub fn build_qr_matrix(pairing_url: &str) -> Option<(usize, Vec<bool>)> {
    let code = QrCode::new(pairing_url.as_bytes()).ok()?;
    let w = code.width();
    let mut cells = Vec::with_capacity(w * w);
    for y in 0..w {
        for x in 0..w {
            cells.push(code[(x, y)] == qrcode::Color::Dark);
        }
    }
    Some((w, cells))
}
