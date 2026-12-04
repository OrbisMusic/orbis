/// Focus filters attached to a library list location (persisted in bookmark routes).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NavFocus {
    pub format: Option<String>,
    pub genre: Option<String>,
    pub min_rating: u8,
    pub lossless: bool,
    pub hires: bool,
}

impl NavFocus {
    pub fn is_empty(&self) -> bool {
        self.format.is_none() && self.genre.is_none() && self.min_rating == 0 && !self.lossless && !self.hires
    }

    pub fn to_query(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let mut parts = Vec::new();
        if let Some(f) = &self.format {
            parts.push(format!("fmt={}", pct_encode(f)));
        }
        if let Some(g) = &self.genre {
            parts.push(format!("gen={}", pct_encode(g)));
        }
        if self.min_rating > 0 {
            parts.push(format!("min={}", self.min_rating));
        }
        if self.lossless {
            parts.push("ll=1".into());
        }
        if self.hires {
            parts.push("hr=1".into());
        }
        Some(parts.join("&"))
    }

    pub fn from_query(qs: &str) -> Self {
        let mut out = Self::default();
        for pair in qs.split('&') {
            let Some((k, v)) = pair.split_once('=') else { continue };
            match k {
                "fmt" if !v.is_empty() => out.format = Some(pct_decode(v)),
                "gen" if !v.is_empty() => out.genre = Some(pct_decode(v)),
                "min" => out.min_rating = v.parse::<u8>().unwrap_or(0).min(5),
                "ll" => out.lossless = v == "1",
                "hr" => out.hires = v == "1",
                _ => {}
            }
        }
        out
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.lossless {
            parts.push("Lossless".to_string());
        }
        if self.hires {
            parts.push("Hi-Res".to_string());
        }
        if let Some(f) = &self.format {
            parts.push(f.clone());
        }
        if let Some(g) = &self.genre {
            parts.push(g.clone());
        }
        if self.min_rating > 0 {
            parts.push(format!("★{}+", self.min_rating));
        }
        parts.join(" · ")
    }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(pair) = bytes.get(i + 1..i + 3)
            && let Ok(hex) = std::str::from_utf8(pair)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
