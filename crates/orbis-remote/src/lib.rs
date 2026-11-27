mod http_guards;
pub mod https_server;
pub mod mdns_advertise;
pub mod pairing_auth;
mod pairing_crypto;
pub mod pwa_assets;
pub mod remote_core_client;
pub mod tls_cert;
pub mod tls_pin;
pub mod ws_hub;

pub use https_server::{RemoteConfig, RemoteServer, generate_self_signed_tls, generate_self_signed_tls_with_fp, load_or_create_persistent_tls};
pub use mdns_advertise::{DiscoveredHost, MdnsAdvertiser, ORBIS_MDNS_TYPE, discover_remote_hosts};
pub use pairing_auth::{MAX_PIN_ATTEMPTS, PIN_TTL_SECS, PairError, PairingManager, build_qr_matrix};
pub use remote_core_client::RemoteCoreClient;
pub use tls_cert::{GeneratedTls, sha256_hex};
pub use tls_pin::pinned_rustls_client_config;
pub use ws_hub::is_remote_command_allowed;
