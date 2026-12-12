use reqwest::StatusCode;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Errors from the AI engine, metadata generation, the updater, Keychain, voice input and the MCP transports.
/// The texts are shown to the user (toasts, AI replies) and stay exactly as they were.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
    #[error(transparent)]
    Control(#[from] orbis_control::Error),
    #[error(transparent)]
    Catalog(#[from] orbis_catalog::Error),
    #[error("async worker panicked")]
    WorkerPanicked,
    #[error("OS CSPRNG unavailable: {0}")]
    Entropy(getrandom::Error),

    // AI endpoints and backends.
    #[error("Invalid API endpoint URL")]
    InvalidEndpoint,
    #[error("Remote API endpoints must use https://")]
    InsecureEndpoint,
    #[error("{provider} requires https://{host} (use Custom provider for other endpoints)")]
    ProviderHost { provider: &'static str, host: &'static str },
    #[error("Missing Anthropic API key")]
    MissingAnthropicKey,
    #[error("API key cannot be empty")]
    EmptyApiKey,
    #[error("Configure {0} API key first")]
    NeedsApiKey(&'static str),
    #[error("Network error: {0}")]
    Network(#[source] reqwest::Error),
    #[error("Stream error: {0}")]
    Stream(#[source] reqwest::Error),
    #[error("{provider} HTTP {status}: {detail}")]
    ApiStatus { provider: &'static str, status: u16, detail: String },
    #[error("Invalid API response: {0}")]
    InvalidApiResponse(#[source] serde_json::Error),
    #[error("Invalid API JSON: {0}")]
    InvalidApiJson(#[source] serde_json::Error),
    #[error("{0} returned empty text")]
    EmptyText(&'static str),
    #[error("{0} answer is too long (over 512 KiB)")]
    AnswerTooLong(&'static str),
    #[error("No installed CLI or API key configured")]
    NoBackend,
    #[error("{0} binary not found")]
    CliNotFound(&'static str),
    #[error("{0} did not respond")]
    CliSilent(&'static str),
    #[error("{provider} rejected API key (HTTP {status})")]
    KeyRejected { provider: &'static str, status: u16 },
    #[error("{provider} returned HTTP {status}")]
    ProbeStatus { provider: &'static str, status: u16 },
    #[error("No models returned by {0}")]
    NoModels(&'static str),

    // Local AI CLIs.
    #[error("{0} does not expose an automated MCP registration CLI")]
    NoMcpRegistration(&'static str),
    #[error("{cli} MCP register failed: {detail}")]
    McpRegister { cli: &'static str, detail: String },
    #[error("Failed to start {}: {source}", .bin.display())]
    Spawn { bin: PathBuf, source: std::io::Error },
    #[error("Command timed out")]
    CommandTimeout,
    #[error("{cli} error: {detail}")]
    CliFailed { cli: &'static str, detail: String },
    #[error("{0} returned empty response")]
    CliEmpty(&'static str),
    #[error("{cli} timed out after {secs}s")]
    CliTimeout { cli: &'static str, secs: u64 },

    // Metadata generation.
    #[error("Failed to parse {what} JSON from {backend}: {source}")]
    ParseMetadata { what: &'static str, backend: String, source: serde_json::Error },
    #[error("{backend}: {source}")]
    Backend { backend: String, source: Box<Error> },
    #[error("Album has no tracks")]
    NoAlbumTracks,
    #[error("No AI engine or online data available for this artist")]
    NoArtistData,
    #[error("Pinned release {catalog} {id} not found")]
    PinnedReleaseGone { catalog: String, id: String },

    // MCP.
    #[error("{0:?}")]
    UnexpectedResponse(Box<orbis_types::OrbisResponse>),
    #[error("unknown resource uri: {0}")]
    UnknownResource(String),
    #[error("MCP HTTP transport only binds to loopback, got {0}")]
    NotLoopback(SocketAddr),

    // Updater.
    #[error("Invalid release JSON: {0}")]
    InvalidReleaseJson(#[source] serde_json::Error),
    #[error("Update check failed: {0}")]
    UpdateCheck(#[source] reqwest::Error),
    #[error("Update server returned {0}")]
    UpdateServer(StatusCode),
    #[error("Read release failed: {0}")]
    ReadRelease(#[source] reqwest::Error),
    #[error("no update signing key configured")]
    NoSigningKey,
    #[error("bad public key: {0}")]
    BadPublicKey(#[source] minisign_verify::Error),
    #[error("bad signature file: {0}")]
    BadSignatureFile(#[source] minisign_verify::Error),
    #[error("signature mismatch: {0}")]
    SignatureMismatch(#[source] minisign_verify::Error),
    #[error("signature is not for v{0}")]
    SignatureVersion(String),
    #[error("signature file is not text")]
    SignatureNotText,
    #[error("Download failed: {0}")]
    Download(#[source] reqwest::Error),
    #[error("Download failed: HTTP {0}")]
    DownloadStatus(StatusCode),
    #[error("Blocked untrusted update download host")]
    UntrustedHost,
    #[error("Update v{0} could not be verified (no signing key) — opened release page")]
    Unsigned(String),
    #[error("Update v{version} could not be verified ({source}) — opened release page")]
    Unverified { version: String, source: Box<Error> },
    #[error("Could not install v{version} into {} ({source}; permission needed?) — opened release page", .dst.display())]
    InstallFailed { version: String, dst: PathBuf, source: Box<Error> },
    #[error("invalid install target")]
    InvalidInstallTarget,
    #[error("invalid bundle name")]
    InvalidBundleName,
    #[error("failed to stage new app bundle")]
    StageFailed,
    #[error("cannot replace existing app bundle")]
    CannotReplace,
    #[error("swap failed: {0}")]
    Swap(#[source] std::io::Error),

    // Keychain.
    #[error("{0} too long")]
    KeychainFieldTooLong(&'static str),
    #[error("macOS Keychain {op} failed (OSStatus {status})")]
    Keychain { op: &'static str, status: i32 },
    #[error("Keychain storage is only supported on macOS")]
    KeychainUnsupported,

    // Voice input.
    #[error("No isolated non-Bluetooth microphone found (Bluetooth HFP inputs are blocked to protect DAC/A2DP)")]
    NoIsolatedMic,
    #[error("Unsupported microphone sample format: {0:?}")]
    UnsupportedSampleFormat(cpal::SampleFormat),
    #[error(transparent)]
    Devices(#[from] cpal::DevicesError),
    #[error(transparent)]
    InputConfig(#[from] cpal::DefaultStreamConfigError),
    #[error(transparent)]
    BuildStream(#[from] cpal::BuildStreamError),
    #[error(transparent)]
    PlayStream(#[from] cpal::PlayStreamError),
    #[error("LocalWhisperHttp only allows localhost endpoints (127.0.0.1 / localhost / [::1])")]
    WhisperNotLocal,
    #[error("No local Whisper server ({0}) or whisper-cli available")]
    NoWhisper(String),
    #[error("Cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;
