use std::path::Path;

/// 64-bit FNV-1a; stable across releases because track/work ids are derived from it.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The id a scanned file gets: the same path always maps to the same track.
pub fn track_id_for_path(path: &Path) -> String {
    format!("local-{:x}", fnv1a(path.to_string_lossy().as_bytes()))
}
