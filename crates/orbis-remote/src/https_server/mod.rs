use crate::mdns_advertise::MdnsAdvertiser;
use crate::pairing_auth::PairingManager;
use crate::tls_cert::build_tls_sans;
pub use crate::tls_cert::generate_self_signed_tls;
use anyhow::Result;
use axum::Router;
use orbis_control::{CoreHandle, TokioRuntimeHost};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

mod routes;
use routes::build_router;

#[derive(Debug, Clone)]
pub struct RemoteConfig {
    pub bind_addr: SocketAddr,
    pub instance_name: String,
    pub advertise_mdns: bool,
    pub enable_tls: bool,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            bind_addr: "0.0.0.0:47675".parse().unwrap(),
            instance_name: "Orbis Music".into(),
            advertise_mdns: true,
            enable_tls: true,
        }
    }
}

#[derive(Clone)]
struct AppState {
    core: CoreHandle,
    auth: Arc<PairingManager>,
}

pub struct RemoteServer {
    pub local_addr: SocketAddr,
    pub auth: Arc<PairingManager>,
    pub tls_enabled: bool,
    _mdns: Option<MdnsAdvertiser>,
    task: tokio::task::JoinHandle<()>,
}

impl RemoteServer {
    pub fn start(
        rt: &TokioRuntimeHost,
        core: CoreHandle,
        auth: Arc<PairingManager>,
        cfg: RemoteConfig,
    ) -> Result<Self> {
        let state = AppState {
            core,
            auth: Arc::clone(&auth),
        };
        let app = build_router(state);
        let listener = rt.block_on(async { TcpListener::bind(cfg.bind_addr).await })?;
        let local_addr = listener.local_addr()?;
        let mdns = if cfg.advertise_mdns {
            MdnsAdvertiser::start(&cfg.instance_name, local_addr.port()).ok()
        } else {
            None
        };
        let tls_acceptor = if cfg.enable_tls {
            let tls_cfg = generate_self_signed_tls(build_tls_sans(local_addr, &cfg.instance_name))?;
            Some(TlsAcceptor::from(tls_cfg))
        } else {
            None
        };
        let task = rt.spawn(async move {
            if let Some(acceptor) = tls_acceptor {
                serve_tls(listener, acceptor, app).await;
            } else {
                let _ = axum::serve(listener, app).await;
            }
        });
        Ok(Self {
            local_addr,
            auth,
            tls_enabled: cfg.enable_tls,
            _mdns: mdns,
            task,
        })
    }

    pub fn pairing_url(&self, host: &str) -> String {
        let scheme = if self.tls_enabled { "https" } else { "http" };
        let pin = self.auth.current_pin();
        format!("{scheme}://{host}:{}/#pin={pin}", self.local_addr.port())
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve_tls(listener: TcpListener, acceptor: TlsAcceptor, app: Router) {
    use hyper_util::rt::TokioIo;
    use hyper_util::server::conn::auto::Builder;
    use hyper_util::service::TowerToHyperService;
    use tower::ServiceExt;

    const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
    while let Ok((tcp, _)) = listener.accept().await {
        let acc = acceptor.clone();
        let router = app.clone();
        tokio::spawn(async move {
            let Ok(Ok(tls)) = tokio::time::timeout(TLS_HANDSHAKE_TIMEOUT, acc.accept(tcp)).await
            else {
                return;
            };
            let svc = TowerToHyperService::new(router.into_service().map_request(
                |r: axum::http::Request<hyper::body::Incoming>| r.map(axum::body::Body::new),
            ));
            let _ = Builder::new(hyper_util::rt::TokioExecutor::new())
                .serve_connection_with_upgrades(TokioIo::new(tls), svc)
                .await;
        });
    }
}
