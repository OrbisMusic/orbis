mod core_au;
pub mod core_bus;
mod core_dispatch;
#[cfg(any(test, feature = "test-support"))]
mod core_fake;
mod core_loop;
mod core_ops;
mod device_profiles;
mod error;
pub mod gear_profiles;
mod graph_dispatch;
mod local_catalog;
mod local_work;
mod preview;
mod queue_ops;
mod scan_job;
pub mod slash_parser;
pub mod tokio_bridge;
pub mod uds_client;
pub mod uds_server;

pub use core_bus::{CoreHandle, OrbisCore, RpcRequest};
#[cfg(any(test, feature = "test-support"))]
pub use core_fake::{CoreFake, detached};
pub use error::{Error, Result};
pub use gear_profiles::{GearProfileStore, enforce_safe_headroom, required_headroom_db};
pub use local_catalog::{CatalogReads, LocalCatalog};
pub use local_work::serve_local_work;
pub use orbis_db::set_user_initiated_qos;
// The engine crates the UI reaches only through here (rule R24: `orbis-ui` never depends on them directly).
pub use slash_parser::{parse_lens_args, parse_slash_command};
pub use tokio_bridge::TokioRuntimeHost;
pub use uds_client::{UdsClient, connect_uds_handle, ui_sock_request};
pub use uds_server::{UdsDaemon, default_socket_path, response_json};
pub use {orbis_analysis as analysis, orbis_audio as audio, orbis_db as db, orbis_dsp as dsp, orbis_library as library};
