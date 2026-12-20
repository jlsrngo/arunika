#[cfg(all(feature = "engine", not(feature = "no-engine")))]
mod real {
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
                        .worker_threads(4)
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
            let bridge = Self {
                runtime: EngineRuntime::shared().clone(),
                tokio_rt: shared_tokio_runtime(),
            };
            bridge.preload_background();
            bridge
        }

        pub fn in_memory() -> Self {
            Self {
                runtime: EngineRuntime::in_memory(),
                tokio_rt: shared_tokio_runtime(),
            }
        }

        pub fn preload_background(&self) {
            let rt = self.runtime.clone();
            self.tokio_rt.spawn_blocking(move || {
                rt.session_state.with_store(|_| ());
                let _ = rt.read_settings();
                let _ = rt.default_model_ref();
            });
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

        pub async fn dispatch_json(
            &self,
            method: &str,
            path: &str,
            payload: Value,
        ) -> Result<Value, String> {
            let body = if method.eq_ignore_ascii_case("GET") && payload.is_null() {
                None
            } else {
                Some(serde_json::to_vec(&payload).map_err(|e| e.to_string())?)
            };
            let headers = vec![("content-type".to_string(), "application/json".to_string())];
            let rt = self.runtime.clone();
            let m = method.to_string();
            let p = path.to_string();
            let rx = self.spawn_bg(async move { rt.dispatch_local(&m, &p, headers, body).await });
            let (status, _, bytes) = rx
                .await
                .map_err(|_| "Engine dispatch task dropped".to_string())?;
            let parsed: Value =
                serde_json::from_slice(&bytes).unwrap_or_else(|_| serde_json::json!({}));
            if (200..300).contains(&status) {
                Ok(parsed)
            } else {
                Err(parsed
                    .get("error")
                    .or_else(|| parsed.get("message"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("Engine status {}", status)))
            }
        }

        pub async fn dispatch_json_timeout(
            &self,
            method: &str,
            path: &str,
            payload: Value,
            timeout: std::time::Duration,
        ) -> Result<Value, String> {
            let body = if method.eq_ignore_ascii_case("GET") && payload.is_null() {
                None
            } else {
                Some(serde_json::to_vec(&payload).map_err(|e| e.to_string())?)
            };
            let headers = vec![("content-type".to_string(), "application/json".to_string())];
            let rt = self.runtime.clone();
            let m = method.to_string();
            let p = path.to_string();
            let rx = self.spawn_bg(async move {
                tokio::time::timeout(timeout, rt.dispatch_local(&m, &p, headers, body)).await
            });
            let timed_res = rx
                .await
                .map_err(|_| "Engine dispatch task dropped".to_string())?;
            let (status, _, bytes) = timed_res.map_err(|_| {
                format!(
                    "Request timed out after {}ms",
                    timeout.as_millis()
                )
            })?;
            let parsed: Value =
                serde_json::from_slice(&bytes).unwrap_or_else(|_| serde_json::json!({}));
            if (200..300).contains(&status) {
                Ok(parsed)
            } else {
                Err(parsed
                    .get("error")
                    .or_else(|| parsed.get("message"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("Engine status {}", status)))
            }
        }
    }
}

#[cfg(any(not(feature = "engine"), feature = "no-engine"))]
mod stub {
    use crate::engine_stub::EngineRuntime;
    use serde_json::{Value, json};
    use std::future::{Future, Ready, ready};
    use std::sync::Arc;

    pub struct StubEventReceiver;

    impl StubEventReceiver {
        pub async fn recv(&mut self) -> Result<Value, StubRecvError> {
            Err(StubRecvError::Closed)
        }
    }

    pub enum StubRecvError {
        Lagged(u64),
        Closed,
    }

    #[derive(Clone)]
    pub struct EngineBridge {
        runtime: Arc<EngineRuntime>,
    }

    impl EngineBridge {
        pub fn shared() -> Self {
            Self {
                runtime: EngineRuntime::shared(),
            }
        }

        pub fn in_memory() -> Self {
            Self {
                runtime: EngineRuntime::in_memory(),
            }
        }

        pub fn preload_background(&self) {}

        pub fn engine(&self) -> &Arc<EngineRuntime> {
            &self.runtime
        }

        pub fn subscribe_events(&self) -> StubEventReceiver {
            StubEventReceiver
        }

        pub fn spawn_bg<F, T>(&self, fut: F) -> impl Future<Output = Result<T, String>> + Send + 'static
        where
            F: Future<Output = T> + Send + 'static,
            T: Send + 'static,
        {
            async move { Ok(fut.await) }
        }

        pub fn spawn_blocking<F, T>(&self, f: F) -> Ready<Result<T, ()>>
        where
            F: FnOnce() -> T + Send + 'static,
            T: Send + 'static,
        {
            ready(Ok(f()))
        }

        pub async fn dispatch_json(
            &self,
            _method: &str,
            _path: &str,
            _payload: Value,
        ) -> Result<Value, String> {
            Ok(json!({ "data": [] }))
        }

        pub async fn dispatch_json_timeout(
            &self,
            method: &str,
            path: &str,
            payload: Value,
            _timeout: std::time::Duration,
        ) -> Result<Value, String> {
            self.dispatch_json(method, path, payload).await
        }
    }
}

#[cfg(all(feature = "engine", not(feature = "no-engine")))]
pub use real::EngineBridge;

#[cfg(any(not(feature = "engine"), feature = "no-engine"))]
pub use stub::EngineBridge;
