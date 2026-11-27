use orbis_db::OrbisDb;
use orbis_types::PairedDevice;
use qrcode::QrCode;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    rng_seed: Mutex<u64>,
}

impl PairingManager {
    pub fn new(db: Option<OrbisDb>) -> Self {
        let now_seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x517C_C1B7_2722_0A95);
        let mut tokens = HashMap::new();
        if let Some(ref d) = db && let Ok(rows) = d.list_remote_devices() {
            for (dev, hash) in rows {
                tokens.insert(hash, dev);
            }
        }
        let mgr = Self {
            db,
            pin: Mutex::new(ActivePin {
                code: String::new(),
                expires_at: Instant::now(),
                failed_attempts: 0,
            }),
            tokens: Mutex::new(tokens),
            rng_seed: Mutex::new(now_seed ^ 0x9E37_79B9_7F4A_7C15),
        };
        let _ = mgr.rotate_pin();
        mgr
    }

    fn next_u64(&self) -> u64 {
        let mut g = self.rng_seed.lock().unwrap();
        *g = g.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *g;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn rotate_pin(&self) -> String {
        let code = format!("{:06}", self.next_u64() % 1_000_000);
        let mut g = self.pin.lock().unwrap();
        *g = ActivePin {
            code: code.clone(),
            expires_at: Instant::now() + Duration::from_secs(PIN_TTL_SECS),
            failed_attempts: 0,
        };
        code
    }

    pub fn current_pin(&self) -> String {
        let mut g = self.pin.lock().unwrap();
        if Instant::now() >= g.expires_at {
            drop(g);
            return self.rotate_pin();
        }
        g.code.clone()
    }

    /// Forces the active PIN to expire immediately (used in tests & manual cancel).
    pub fn expire_pin_now(&self) {
        let mut g = self.pin.lock().unwrap();
        g.expires_at = Instant::now() - Duration::from_secs(1);
    }

    pub fn pair_with_pin(&self, pin: &str, device_name: &str) -> Result<(PairedDevice, String), PairError> {
        let mut g = self.pin.lock().unwrap();
        if Instant::now() >= g.expires_at {
            return Err(PairError::Expired);
        }
        if pin.trim() != g.code {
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
        let token = format!("orb_{:016x}{:016x}", self.next_u64(), self.next_u64());
        let hash = hash_token(&token);
        let dev = PairedDevice {
            id: format!("dev-{:08x}", self.next_u64() as u32),
            name: if device_name.trim().is_empty() { "Orbis Remote".into() } else { device_name.trim().to_string() },
            created_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            revoked: false,
        };
        if let Some(ref db) = self.db {
            let _ = db.save_remote_device(dev.clone(), hash.clone());
        }
        self.tokens.lock().unwrap().insert(hash, dev.clone());
        Ok((dev, token))
    }

    pub fn verify_bearer(&self, token: &str) -> Option<PairedDevice> {
        let hash = hash_token(token.trim());
        self.tokens
            .lock()
            .unwrap()
            .get(&hash)
            .filter(|d| !d.revoked)
            .cloned()
    }

    pub fn list_devices(&self) -> Vec<PairedDevice> {
        let mut list: Vec<PairedDevice> = self.tokens.lock().unwrap().values().cloned().collect();
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        list
    }

    pub fn revoke_device(&self, id: &str) -> bool {
        let mut found = false;
        for dev in self.tokens.lock().unwrap().values_mut() {
            if dev.id == id {
                dev.revoked = true;
                found = true;
            }
        }
        if found && let Some(ref db) = self.db {
            let _ = db.revoke_remote_device(id);
        }
        found
    }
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
