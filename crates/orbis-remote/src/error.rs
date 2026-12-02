/// Errors from starting the remote server, its TLS identity and mDNS advert, and connecting as a remote client.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Cert(#[from] rcgen::Error),
    #[error(transparent)]
    Tls(#[from] rustls::Error),
    #[error(transparent)]
    Mdns(#[from] mdns_sd::Error),
    #[error(transparent)]
    Db(#[from] orbis_db::Error),
    #[error("remote WebSocket URL must start with wss:// or ws://")]
    BadWsUrl,
}

pub type Result<T> = std::result::Result<T, Error>;
