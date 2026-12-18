use arunika_engine::EngineRuntime;
use serde_json::Value;
use std::future::Future;
use std::sync::{Arc, OnceLock};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct EngineBridge {
    runtime: Arc<EngineRuntime>,
    tokio_rt: Arc<Runtime>,
}

fn shared_tokio_runtime() -> Arc<Runtime> {
    static TOKIO: OnceLock<Arc<Runtime>> = OnceLock::new();
    TOKIO
        .get_or_init(|| {
            Arc::new(
                Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("arunika-ui-engine")
                    .enable_all()
                    .build()
                    .expect("build shared tokio runtime for arunika-ui"),
            )
        })
        .clone()
}

impl EngineBridge {
    pub fn shared() -> Self {
        Self {
            runtime: EngineRuntime::shared().clone(),
            tokio_rt: shared_tokio_runtime(),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            runtime: EngineRuntime::in_memory(),
            tokio_rt: shared_tokio_runtime(),
        }
    }

    pub fn engine(&self) -> &Arc<EngineRuntime> {
        &self.runtime
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<Value> {
        self.runtime.subscribe_events()
    }

    pub fn spawn_bg<F, T>(&self, fut: F) -> tokio::sync::oneshot::Receiver<T>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.tokio_rt.spawn(async move {
            let result = fut.await;
            let _ = tx.send(result);
        });
        rx
    }

    pub fn spawn_blocking<F, T>(&self, f: F) -> tokio::sync::oneshot::Receiver<T>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.tokio_rt.spawn_blocking(move || {
            let result = f();
            let _ = tx.send(result);
        });
        rx
    }
}
