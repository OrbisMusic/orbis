use serde_json::Value;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub(super) const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = orbis_types::MAX_COVER_IMAGE_BYTES;
/// First pause after a host refuses (403/429); it doubles with each refusal in a row, up to `MAX_PAUSE`.
const FIRST_PAUSE: Duration = Duration::from_secs(5);
const MAX_PAUSE: Duration = Duration::from_secs(600);

fn host_allowed(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    let exact = [
        "itunes.apple.com",
        "musicbrainz.org",
        "coverartarchive.org",
        "archive.org",
        "www.wikidata.org",
        "api.acoustid.org",
        "api.discogs.com",
        "i.discogs.com",
        "lrclib.net",
    ];
    exact.contains(&h.as_str()) || [".mzstatic.com", ".archive.org", ".wikipedia.org", ".wikimedia.org"].iter().any(|s| h.ends_with(s))
}

pub(super) fn url_allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(host_allowed)
}

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    crate::ai_http::ensure_tls_provider();
    // Cover Art Archive and Commons answer with redirects to their storage hosts; only follow known hosts.
    let policy = reqwest::redirect::Policy::custom(|a| if a.previous().len() >= 5 || !url_allowed(a.url()) { a.stop() } else { a.follow() });
    reqwest::Client::builder()
        .user_agent(orbis_catalog::USER_AGENT)
        .redirect(policy)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

tokio::task_local! {
    /// Set inside [`in_background`]: whether a request could not be answered so far.
    static UNANSWERED: Cell<bool>;
}

/// Runs a lookup nobody waits for: its requests let everyone else's go first. The flag says whether one of them
/// could not be answered (host unreachable, busy or refusing), so finding nothing proves nothing.
pub async fn in_background<T>(lookup: impl Future<Output = T>) -> (T, bool) {
    UNANSWERED
        .scope(Cell::new(false), async {
            let out = lookup.await;
            (out, UNANSWERED.with(Cell::get))
        })
        .await
}

fn note_failure() {
    let _ = UNANSWERED.try_with(|f| f.set(true));
}

/// The request rate one catalog allows, shared by everything that asks it.
struct Pace {
    host: &'static str,
    interval: Duration,
    state: Mutex<PaceState>,
}

struct PaceState {
    next: Option<Instant>,
    paused_until: Option<Instant>,
    refusals: u32,
}

impl Pace {
    const fn new(host: &'static str, interval_ms: u64) -> Self {
        Self { host, interval: Duration::from_millis(interval_ms), state: Mutex::new(PaceState { next: None, paused_until: None, refusals: 0 }) }
    }

    /// How long to wait before asking; `None` while the host is paused, so callers fail at once instead of hanging.
    /// A `background` caller told to wait holds no place: it asks again after the wait.
    fn reserve(&self, now: Instant, background: bool) -> Option<Duration> {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.paused_until.is_some_and(|t| now < t) {
            return None;
        }
        let slot = s.next.map_or(now, |t| t.max(now));
        if !background || slot == now {
            s.next = Some(slot + self.interval);
        }
        Some(slot - now)
    }

    fn refused(&self, now: Instant) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        // Requests already in flight when the pause began do not lengthen it.
        if s.paused_until.is_some_and(|t| now < t) {
            return;
        }
        s.paused_until = Some(now + (FIRST_PAUSE * 2_u32.pow(s.refusals.min(7))).min(MAX_PAUSE));
        s.refusals += 1;
    }

    fn accepted(&self) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).refusals = 0;
    }
}

static PACES: [Pace; 5] = [
    // Apple documents about 20 calls a minute.
    Pace::new("itunes.apple.com", 3_000),
    // At most one request per second per client.
    Pace::new("musicbrainz.org", 1_050),
    Pace::new("api.acoustid.org", 334),
    Pace::new("api.discogs.com", 1_050),
    // Four at a time get refused, three a second do not.
    Pace::new("lrclib.net", 334),
];

/// Waits for the caller's turn at `p`; `None` while the host is paused.
async fn turn(p: &Pace) -> Option<()> {
    let background = UNANSWERED.try_with(|_| ()).is_ok();
    loop {
        let wait = p.reserve(Instant::now(), background)?;
        tokio::time::sleep(wait).await;
        if !background || wait.is_zero() {
            return Some(());
        }
    }
}

/// Statuses that say "not now" rather than "I do not have it".
fn is_no_answer(status: reqwest::StatusCode) -> bool {
    status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS
}

/// Sends one GET at its host's pace. `None`: the host is paused, refused (403/429) or could not be reached.
async fn send(url: reqwest::Url, headers: &[(&str, &str)]) -> Option<reqwest::Response> {
    let answer = try_send(url, headers).await;
    // 503 is judged by the caller, which may try again.
    if answer.as_ref().is_none_or(|r| is_no_answer(r.status()) && r.status() != reqwest::StatusCode::SERVICE_UNAVAILABLE) {
        note_failure();
    }
    answer
}

async fn try_send(url: reqwest::Url, headers: &[(&str, &str)]) -> Option<reqwest::Response> {
    let pace = PACES.iter().find(|p| url.host_str() == Some(p.host));
    if let Some(p) = pace {
        turn(p).await?;
    }
    let req = headers.iter().fold(CLIENT.get(url), |r, (k, v)| r.header(*k, *v));
    let resp = req.send().await.ok()?;
    if let Some(p) = pace {
        // AcoustID limits with 429 alone; a 403 there would be about the key, which the caller reads in the body.
        let limited = resp.status() == reqwest::StatusCode::FORBIDDEN && p.host != "api.acoustid.org";
        if limited || resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            p.refused(Instant::now());
            return None;
        }
        if resp.status().is_success() {
            p.accepted();
        }
    }
    Some(resp)
}

pub(super) async fn get_bytes(url: reqwest::Url, max: usize) -> Option<Vec<u8>> {
    if !url_allowed(&url) {
        return None;
    }
    let is_mb = url.host_str() == Some("musicbrainz.org");
    // MusicBrainz answers 503 when it is busy or throttling; spaced retries usually get through.
    for attempt in 0..if is_mb { 3 } else { 1 } {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(2_000)).await;
        }
        match fetch_once(url.clone(), max).await {
            Err(true) => continue,
            Err(false) => return None,
            Ok(bytes) => return Some(bytes),
        }
    }
    note_failure();
    None
}

/// `Err(true)` = retryable (503), `Err(false)` = give up.
async fn fetch_once(url: reqwest::Url, max: usize) -> Result<Vec<u8>, bool> {
    let resp = send(url, &[]).await.ok_or(false)?;
    if resp.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE {
        return Err(true);
    }
    if !resp.status().is_success() {
        return Err(false);
    }
    orbis_catalog::read_body_bounded(resp, max).await.map_err(|e| {
        if !matches!(e, orbis_catalog::Error::ResponseTooLarge(_)) {
            note_failure();
        }
        false
    })
}

pub(crate) async fn get_json(base: &str, query: &[(&str, &str)]) -> Option<Value> {
    let url = reqwest::Url::parse_with_params(base, query).ok()?;
    serde_json::from_slice(&get_bytes(url, MAX_JSON_BYTES).await?).ok()
}

pub(super) async fn discogs_get_json(base: &str, query: &[(&str, &str)], token: Option<&str>) -> Option<Value> {
    let url = reqwest::Url::parse_with_params(base, query).ok()?;
    if !url_allowed(&url) {
        return None;
    }
    let auth = token.map(str::trim).filter(|t| !t.is_empty() && !t.contains(['\r', '\n'])).map(|tok| format!("Discogs token={tok}"));
    let headers: Vec<(&str, &str)> = auth.iter().map(|a| ("Authorization", a.as_str())).collect();
    let resp = send(url, &headers).await?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = orbis_catalog::read_body_bounded(resp, MAX_JSON_BYTES).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

static ACOUSTID_REFUSED: AtomicBool = AtomicBool::new(false);

/// Whether AcoustID turned down the saved keys on the last lookup (Settings says so).
pub fn acoustid_refused() -> bool {
    ACOUSTID_REFUSED.load(Ordering::Relaxed)
}

/// AcoustID error codes about the keys themselves: 4 and 6 wrong application/user key, 21 no user key.
fn is_key_error(answer: &Value) -> bool {
    matches!(answer.pointer("/error/code").and_then(Value::as_u64), Some(4 | 6 | 21))
}

/// One AcoustID lookup. The keys travel as headers, so they stay out of URLs and logs.
pub(super) async fn acoustid_lookup(keys: &crate::keychain::AcoustIdKeys, query: &[(&str, &str)]) -> Option<Value> {
    let url = reqwest::Url::parse_with_params("https://api.acoustid.org/v2/lookup", query).ok()?;
    let resp = send(url, &[("Acoustid-App-Key", &keys.app), ("Acoustid-User-Key", &keys.user)]).await?;
    if is_no_answer(resp.status()) {
        note_failure();
    }
    let ok = resp.status().is_success();
    // A refused key answers 400 with the reason in the body.
    let answer: Value = serde_json::from_slice(&orbis_catalog::read_body_bounded(resp, MAX_JSON_BYTES).await.ok()?).ok()?;
    if ok || is_key_error(&answer) {
        ACOUSTID_REFUSED.store(!ok, Ordering::Relaxed);
    }
    ok.then_some(answer)
}

pub async fn download_image_bytes(url: &str) -> Option<(Vec<u8>, String)> {
    let bytes = get_bytes(reqwest::Url::parse(url).ok()?, MAX_IMAGE_BYTES).await?;
    let mime = match image_ext(&bytes)? {
        "png" => "image/png",
        _ => "image/jpeg",
    };
    Some((bytes, mime.into()))
}

fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else {
        None
    }
}

/// Downloads a JPEG/PNG into `dir` (content-addressed, so re-runs reuse the file). Returns the saved path.
pub async fn download_image(url: &str, dir: &Path) -> Option<PathBuf> {
    let bytes = get_bytes(reqwest::Url::parse(url).ok()?, MAX_IMAGE_BYTES).await?;
    let ext = image_ext(&bytes)?;
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || save_content_addressed(&bytes, ext, &dir)).await.ok().flatten()
}

pub(super) fn save_content_addressed(bytes: &[u8], ext: &str, dir: &Path) -> Option<PathBuf> {
    static PART_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::fs::create_dir_all(dir).ok()?;
    let hash = blake3::hash(bytes).to_hex();
    let path = dir.join(format!("{hash}.{ext}"));
    if !path.exists() {
        let seq = PART_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = dir.join(format!(".{hash}.{}.{seq}.part", std::process::id()));
        std::fs::write(&tmp, bytes).ok()?;
        std::fs::rename(&tmp, &path).ok()?;
    }
    Some(path)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_spaced_and_a_refusal_pauses_the_host() {
        let (p, t0) = (Pace::new("x", 3_000), Instant::now());
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert_eq!(p.reserve(t0, false), Some(Duration::ZERO));
        assert_eq!(p.reserve(t0, false), Some(Duration::from_secs(3)));
        p.refused(at(10));
        p.refused(at(11)); // still in flight when the pause began
        assert_eq!(p.reserve(at(14), false), None);
        assert_eq!(p.reserve(at(15), false), Some(Duration::ZERO), "5 s later it is asked again");
        p.refused(at(20));
        assert_eq!((p.reserve(at(29), false), p.reserve(at(30), false)), (None, Some(Duration::ZERO)), "a second refusal waits twice as long");
        p.accepted();
        p.refused(at(40));
        assert_eq!(p.reserve(at(45), false), Some(Duration::ZERO), "an answer resets the pause");
        for i in 1..40 {
            p.refused(at(1_000 * i));
        }
        assert!(p.reserve(at(39_000 + 600), false).is_some(), "never longer than ten minutes");
    }

    #[test]
    fn a_background_caller_holds_no_place_ahead_of_a_click() {
        let (p, t0) = (Pace::new("x", 3_000), Instant::now());
        assert_eq!(p.reserve(t0, true), Some(Duration::ZERO), "a free slot is taken");
        assert_eq!(p.reserve(t0, true), Some(Duration::from_secs(3)));
        assert_eq!(p.reserve(t0, true), Some(Duration::from_secs(3)), "waiting booked nothing");
        assert_eq!(p.reserve(t0, false), Some(Duration::from_secs(3)), "so a click gets the next slot");
        assert_eq!(p.reserve(t0 + Duration::from_secs(3), true), Some(Duration::from_secs(3)), "and the background the one after");
    }

    #[tokio::test]
    async fn only_the_background_lookup_that_failed_says_so() {
        note_failure();
        assert_eq!(in_background(async { 1 }).await, (1, false));
        let (inner, failed) = in_background(async { tokio::join!(async { note_failure() }, async { 2 }).1 }).await;
        assert_eq!((inner, failed), (2, true));
    }

    #[test]
    fn a_busy_host_is_asked_again_and_a_missing_page_is_not() {
        let no_answer = |code: u16| is_no_answer(reqwest::StatusCode::from_u16(code).unwrap());
        assert!(no_answer(429) && no_answer(500) && no_answer(503));
        assert!(!no_answer(200) && !no_answer(404) && !no_answer(403));
    }

    #[test]
    fn acoustid_refusal_codes() {
        let e = |code: u64| is_key_error(&serde_json::json!({"status": "error", "error": {"code": code}}));
        assert!(e(4) && e(6) && e(21));
        assert!(!e(14), "too many requests says nothing about the keys");
        assert!(!is_key_error(&serde_json::json!({"status": "ok", "results": []})));
    }
}
