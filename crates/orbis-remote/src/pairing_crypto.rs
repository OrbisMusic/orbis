use qrcode::QrCode;

fn fill_random(buf: &mut [u8]) {
    // Without OS entropy every PIN and token would be guessable; there is no safe value to fall back to.
    if let Err(e) = getrandom::fill(buf) {
        panic!("OS CSPRNG unavailable: {e}");
    }
}

pub(crate) fn random_six_digit_pin() -> String {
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

pub(crate) fn random_hex(n_bytes: usize) -> String {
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

pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff = (a.len() ^ b.len()) as u64;
    for i in 0..max_len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= u64::from(std::hint::black_box(x ^ y));
    }
    std::hint::black_box(diff) == 0
}

pub fn hash_token(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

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
