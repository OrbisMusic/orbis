use anyhow::Result;
use std::future::Future;
use std::sync::Arc;
use tokio::runtime::{Builder, Handle, Runtime};

/// Dedicated isolated 2-thread Tokio runtime so `UdsDaemon`, `rmcp`, `orbis-remote`, and `reqwest`
/// never execute on GPUI's `CFRunLoop` executor.
#[derive(Clone)]
pub struct TokioRuntimeHost {
    rt: Arc<Runtime>,
}

impl TokioRuntimeHost {
    pub fn start() -> Result<Self> {
        let rt = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("orbis-tokio")
            .enable_all()
            .build()?;
        Ok(Self { rt: Arc::new(rt) })
    }

    pub fn handle(&self) -> Handle {
        self.rt.handle().clone()
    }

    pub fn spawn<F>(&self, fut: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.rt.spawn(fut)
    }

    pub fn block_on<F: Future>(&self, fut: F) -> F::Output {
        self.rt.block_on(fut)
    }
}
