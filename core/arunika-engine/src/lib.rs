pub use arunika_contracts::perf;
pub use arunika_llm_runtime::{arunika, bridge, cred_store, provider};
pub use desktop::{
    WorkspaceNotSet, clear_active_workspace_root, fallback_current_dir_for_tool,
    require_workspace_root,
};
pub use files::WorkspaceDiffReport;
pub mod account;
pub mod acp;
pub mod api;
pub mod automation;
pub mod background;
pub mod control_plane;
pub mod desktop;
pub mod diff;
pub mod files;
pub mod format;
pub mod graph_api;
pub mod host;
pub mod ide;
pub mod installation;
pub mod knowledge;
pub mod mdns;
pub mod memory_api;
pub mod messaging;
pub mod network;
pub mod openapi;
pub mod paths;
pub mod pairing;
pub mod permission;
pub mod pty;
pub mod question;
pub mod remote_access;
pub mod session;
pub mod share;
pub mod snapshot;
pub mod storage;
pub mod sync;
pub mod tasks;
pub mod tool;
pub mod worktree;

use std::sync::{Arc, OnceLock};

pub struct EngineRuntime {
    pub session_state: Arc<session::session::EngineSessionState>,
    pub permissions: Arc<permission::EnginePermissionState>,
    pub questions: Arc<question::EngineQuestionState>,
    pub background: Arc<background::EngineBackgroundState>,
    pub events: Arc<dyn arunika_contracts::EventSink>,
    pub tools: Arc<arunika_tool_runtime::ToolRuntime>,
    pub llm: Arc<arunika_llm_runtime::LlmRuntime>,
}

impl EngineRuntime {
    pub fn with_state(session_state: Arc<session::session::EngineSessionState>) -> Arc<Self> {
        Self::with_components(
            session_state,
            Arc::new(permission::EnginePermissionState::new()),
            Arc::new(question::EngineQuestionState::new()),
        )
    }

    pub fn with_components(
        session_state: Arc<session::session::EngineSessionState>,
        permissions: Arc<permission::EnginePermissionState>,
        questions: Arc<question::EngineQuestionState>,
    ) -> Arc<Self> {
        let events: Arc<dyn arunika_contracts::EventSink> =
            Arc::new(host::EngineEventSink::with_state(session_state.clone()));
        let tool_host = Arc::new(host::EngineToolHost::with_states(
            events.clone(),
            session_state.clone(),
            permissions.clone(),
            questions.clone(),
        ));
        let tools = Arc::new(arunika_tool_runtime::ToolRuntime::new(tool_host));
        let llm_host = Arc::new(host::EngineLlmHost::with_permissions(
            events.clone(),
            tools.clone(),
            session_state.clone(),
            permissions.clone(),
        ));
        let background = Arc::new(background::EngineBackgroundState::new());
        let llm = Arc::new(arunika_llm_runtime::LlmRuntime::new(llm_host, tools.clone()));
        Arc::new(Self {
            session_state,
            permissions,
            questions,
            background,
            events,
            tools,
            llm,
        })
    }

    pub fn in_memory() -> Arc<Self> {
        Self::with_state(Arc::new(session::session::EngineSessionState::in_memory()))
    }

    pub fn shared() -> &'static Arc<Self> {
        static SHARED: OnceLock<Arc<EngineRuntime>> = OnceLock::new();
        SHARED.get_or_init(|| {
            Self::with_components(
                session::session::EngineSessionState::shared().clone(),
                permission::EnginePermissionState::shared().clone(),
                question::EngineQuestionState::shared().clone(),
            )
        })
    }
}

pub fn ensure_runtime_registered() {
    let _ = EngineRuntime::shared();
}

use crate::bridge::{start_bridge_server, LOCAL_CLI_BRIDGE_PORT};
use crate::cred_store::{harvest_all, register_local_cli_to_config};
use crate::paths::{arunika_dot_dir, gen_id, now_ms};
use crate::session::get_event_sender;
use axum::{
    body::Body,
    extract::Request,
    http::{header, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::Engine as _;
use futures_util::StreamExt;
use serde_json::json;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;

pub const ENGINE_VERSION: &str = "1.3.0-rust";

pub async fn init_engine_and_bind(
    hostname: &str,
    port: u16,
) -> (tokio::net::TcpListener, String, u16) {
    ensure_runtime_registered();
    register_local_cli_to_config(LOCAL_CLI_BRIDGE_PORT);
    if let Err(e) = start_bridge_server(LOCAL_CLI_BRIDGE_PORT).await {
        eprintln!(
            "[arunika-engine] Notice: bridge server on :{}: {}",
            LOCAL_CLI_BRIDGE_PORT, e
        );
    } else {
        println!(
            "[arunika-engine] Local-CLI Bridge listening on http://127.0.0.1:{}/v1",
            LOCAL_CLI_BRIDGE_PORT
        );
    }

    messaging::start_telegram_worker();
    session::watcher::start_folder_watcher_daemon();

    let srv_user = std::env::var("Arunika_SERVER_USERNAME")
        .or_else(|_| std::env::var("ARUNIKA_SERVER_USERNAME"))
        .unwrap_or_else(|_| "arunika".to_string());
    if std::env::var("ARUNIKA_DEV").as_deref() == Ok("1") {
        if let Ok(srv_pass) = std::env::var("Arunika_SERVER_PASSWORD")
            .or_else(|_| std::env::var("ARUNIKA_SERVER_PASSWORD"))
        {
            if !srv_pass.is_empty() {
                let pw_file = arunika_dot_dir().join("dev-server-password");
                if std::fs::write(&pw_file, format!("{}:{}", srv_user, srv_pass)).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(&pw_file, std::fs::Permissions::from_mode(0o600));
                    }
                }
            }
        }
    }

    let bind_addr = format!("{}:{}", hostname, port);
    let listener = match tokio::net::TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(_) => tokio::net::TcpListener::bind(format!("{}:0", hostname))
            .await
            .expect("Failed to bind arunika-engine"),
    };

    let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    let url = format!("http://{}:{}", hostname, actual_port);
    mdns::spawn_mdns_advertiser(actual_port, hostname);

    let info_path = arunika_dot_dir().join("engine-info.json");
    let _ = std::fs::write(
        info_path,
        serde_json::to_string_pretty(&json!({
            "port": actual_port,
            "hostname": hostname,
            "url": url,
            "bridgePort": LOCAL_CLI_BRIDGE_PORT,
            "pid": std::process::id(),
            "runtime": "Native Rust Hybrid",
            "version": ENGINE_VERSION,
            "engine": "Axum v0.7 + Tokio v1.40",
            "desktop": "Tauri v2 + WebView2",
            "docs": "Native Win32 COM Sidecar (arunika-docs)",
            "os": format!("{}_{} {}", std::env::consts::OS, std::env::consts::ARCH, std::env::consts::FAMILY)
        }))
        .unwrap_or_default(),
    );

    (listener, url, actual_port)
}

pub async fn run_axum_server(listener: tokio::net::TcpListener, _actual_port: u16) {
    let rt = EngineRuntime::shared().clone();
    automation::spawn_scheduler_for(rt.clone());
    snapshot::start_cleanup_task();
    let pending_recoveries = rt.llm.snapshot_inflight_recoveries();
    if !pending_recoveries.is_empty() {
        let rt_rec = rt.clone();
        tokio::spawn(async move {
            for _ in 0..80 {
                if rt_rec.session_state.event_sender().receiver_count() > 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
            rt_rec.llm.execute_inflight_recoveries(pending_recoveries).await;
        });
    }
    axum::serve(listener, build_router_with_runtime(rt)).await.unwrap();
}

pub fn build_router() -> Router {
    build_router_with_runtime(EngineRuntime::shared().clone())
}

pub fn build_router_with_runtime(rt: Arc<EngineRuntime>) -> Router {
    let app = Router::new()
        .route("/api/health", get(handle_health))
        .route("/global/health", get(handle_health))
        .route("/health", get(handle_health))
        .route("/api/event", get(handle_sse_events))
        .route("/global/event", get(handle_sse_events))
        .route("/event", get(handle_sse_events))
        .route("/api/tool/format-step-label", post(tool::step_formatter::handle_format_step_label))
        .route("/tool/format-step-label", post(tool::step_formatter::handle_format_step_label))
        .route("/api/mcp", get(handle_mcp_status))
        .route("/mcp", get(handle_mcp_status))
        .route("/api/mcp/resources", get(handle_mcp_resources))
        .route("/mcp/resources", get(handle_mcp_resources))
        .route("/api/mcp/resources/read", post(handle_mcp_resource_read))
        .route("/mcp/resources/read", post(handle_mcp_resource_read))
        .route(
            "/api/mcp/:name/auth",
            get(handle_mcp_auth_status).delete(handle_mcp_auth_remove),
        )
        .route(
            "/mcp/:name/auth",
            get(handle_mcp_auth_status).delete(handle_mcp_auth_remove),
        )
        .route("/api/mcp/:name/auth/start", post(handle_mcp_auth_start))
        .route("/mcp/:name/auth/start", post(handle_mcp_auth_start))
        .route(
            "/api/mcp/:name/auth/callback",
            post(handle_mcp_auth_callback),
        )
        .route("/mcp/:name/auth/callback", post(handle_mcp_auth_callback))
        .merge(desktop::router())
        .merge(diff::router())
        .merge(knowledge::router())
        .merge(graph_api::router())
        .merge(memory_api::router())
        .merge(files::router())
        .merge(provider::router())
        .merge(messaging::router())
        .merge(network::router())
        .merge(session::router())
        .merge(tasks::router())
        .merge(question::router())
        .merge(permission::router())
        .merge(worktree::router())
        .merge(format::router())
        .merge(ide::router())
        .merge(installation::router())
        .merge(openapi::router())
        .merge(automation::router())
        .merge(acp::router())
        .merge(pty::router())
        .merge(pairing::router())
        .merge(remote_access::router())
        .merge(share::router())
        .merge(sync::router())
        .merge(account::router())
        .merge(control_plane::router())
        .fallback(handle_fallback);

    #[cfg(feature = "doc-routes")]
    let app = app.merge(arunika_doc_routes::router(std::sync::Arc::new(
        desktop::get_active_workspace_root,
    )));

    app
        .layer(axum::Extension(rt.llm.clone()))
        .layer(axum::Extension(rt))
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024))
        .layer(middleware::from_fn(cors_and_auth_middleware))
}

fn shared_router() -> &'static Router {
    static ROUTER: std::sync::OnceLock<Router> = std::sync::OnceLock::new();
    ROUTER.get_or_init(build_router)
}

pub async fn handle_local_request(
    method: &str,
    path: &str,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    dispatch_router(shared_router().clone(), method, path, headers, body).await
}

pub(crate) async fn dispatch_router(
    router: Router,
    method: &str,
    path: &str,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    use tower::ServiceExt;

    let m = Method::from_bytes(method.as_bytes()).unwrap_or(Method::GET);
    let mut builder = Request::builder().method(m).uri(path);
    if let Some(hs) = builder.headers_mut() {
        for (k, v) in headers {
            if let (Ok(name), Ok(val)) = (
                header::HeaderName::from_bytes(k.as_bytes()),
                header::HeaderValue::from_str(&v),
            ) {
                hs.append(name, val);
            }
        }
    }
    let req = builder.body(Body::from(body.unwrap_or_default()));
    let req = match req {
        Ok(r) => r,
        Err(e) => return (400, vec![], format!("Bad request: {e}").into_bytes()),
    };

    match router.oneshot(req).await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let headers: Vec<(String, String)> = resp
                .headers()
                .iter()
                .filter_map(|(k, v)| v.to_str().ok().map(|v| (k.to_string(), v.to_string())))
                .collect();
            let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024 * 1024)
                .await
                .map(|b| b.to_vec())
                .unwrap_or_default();
            (status, headers, bytes)
        }
        Err(e) => (500, vec![], format!("Engine dispatch failed: {e}").into_bytes()),
    }
}

pub async fn handle_health() -> impl IntoResponse {
    Json(json!({
        "healthy": true,
        "version": ENGINE_VERSION,
        "runtime": "rust"
    }))
}

pub async fn handle_mcp_status(
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let dir = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or("");
    let ws = if dir.trim().is_empty() {
        String::new()
    } else {
        paths::normalize_workspace_path(dir)
    };
    let (servers, tools) = arunika_tool_runtime::mcp::discover_mcp_tools(&ws).await;
    Json(json!({
        "servers": servers,
        "tools": tools
    }))
}

pub async fn handle_mcp_resources(
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let dir = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or("");
    let ws = if dir.trim().is_empty() {
        String::new()
    } else {
        paths::normalize_workspace_path(dir)
    };
    let resources = arunika_tool_runtime::mcp::list_mcp_resources(&ws).await;
    Json(json!({ "resources": resources }))
}

pub async fn handle_mcp_resource_read(
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let dir = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or("");
    let ws = if dir.trim().is_empty() {
        String::new()
    } else {
        paths::normalize_workspace_path(dir)
    };
    let Some(server) = body
        .get("server")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing 'server'" })),
        )
            .into_response();
    };
    let Some(uri) = body
        .get("uri")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing 'uri'" })),
        )
            .into_response();
    };
    match arunika_tool_runtime::mcp::read_mcp_resource(&ws, server, uri).await {
        Ok(val) => Json(val).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

pub async fn handle_mcp_auth_status(
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    let entry = arunika_tool_runtime::mcp::get_mcp_auth(&name);
    let authenticated = entry
        .as_ref()
        .and_then(|e| e.tokens.as_ref())
        .map(|t| !t.access_token.trim().is_empty())
        .unwrap_or(false);
    Json(json!({
        "server": name,
        "authenticated": authenticated,
        "serverUrl": entry.and_then(|e| e.server_url)
    }))
    .into_response()
}

pub async fn handle_mcp_auth_remove(
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    match arunika_tool_runtime::mcp::remove_mcp_auth(&name) {
        Ok(()) => Json(json!({ "removed": true })).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": err })),
        )
            .into_response(),
    }
}

pub async fn handle_mcp_auth_start(
    axum::extract::Path(name): axum::extract::Path<String>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let dir = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or("");
    let ws = if dir.trim().is_empty() {
        String::new()
    } else {
        paths::normalize_workspace_path(dir)
    };
    let redirect_uri = body
        .get("redirectUri")
        .or_else(|| body.get("redirect_uri"))
        .and_then(|v| v.as_str())
        .unwrap_or("http://127.0.0.1:4096/mcp/oauth/callback");
    let client_id = body
        .get("clientId")
        .or_else(|| body.get("client_id"))
        .and_then(|v| v.as_str());
    let scope = body.get("scope").and_then(|v| v.as_str());
    match arunika_tool_runtime::mcp::start_mcp_oauth(&ws, &name, redirect_uri, client_id, scope)
        .await
    {
        Ok(val) => Json(val).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

pub async fn handle_mcp_auth_callback(
    axum::extract::Path(name): axum::extract::Path<String>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let dir = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or("");
    let ws = if dir.trim().is_empty() {
        String::new()
    } else {
        paths::normalize_workspace_path(dir)
    };
    let Some(code) = body.get("code").and_then(|v| v.as_str()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing 'code'" })),
        )
            .into_response();
    };
    let Some(state) = body.get("state").and_then(|v| v.as_str()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing 'state'" })),
        )
            .into_response();
    };
    let redirect_uri = body
        .get("redirectUri")
        .or_else(|| body.get("redirect_uri"))
        .and_then(|v| v.as_str())
        .unwrap_or("http://127.0.0.1:4096/mcp/oauth/callback");
    match arunika_tool_runtime::mcp::finish_mcp_oauth(&ws, &name, code, state, redirect_uri).await
    {
        Ok(_) => Json(json!({ "authenticated": true })).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

pub async fn handle_sse_events(
    rt_opt: Option<axum::Extension<Arc<EngineRuntime>>>,
) -> Response {
    let rx = match rt_opt {
        Some(axum::Extension(rt)) => rt.session_state.event_sender().subscribe(),
        None => get_event_sender().subscribe(),
    };
    let initial = futures_util::stream::once(async move {
        let init_evt = json!({
            "directory": "global",
            "payload": {
                "id": gen_id("evt"),
                "type": "server.connected",
                "time": now_ms(),
                "properties": {}
            }
        });
        Ok::<_, std::convert::Infallible>(format!("data: {}\n\n", init_evt))
    });

    let bstream = BroadcastStream::new(rx).filter_map(|res| async move {
        match res {
            Ok(val) => Some(Ok::<_, std::convert::Infallible>(format!(
                "data: {}\n\n",
                val
            ))),
            Err(_) => None,
        }
    });

    let combined = initial.chain(bstream);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::CONNECTION, "keep-alive")
        .body(Body::from_stream(combined))
        .unwrap()
}

pub async fn handle_fallback(req: Request) -> Response {
    let uri_path = req.uri().path().to_string();
    if req.method() == Method::GET {
        if let Some(static_resp) = desktop::try_serve_static_asset(&uri_path) {
            return static_resp;
        }
    }

    if let Ok(upstream) = std::env::var("ARUNIKA_TS_UPSTREAM") {
        let upstream = upstream.trim_end_matches('/');
        if !upstream.is_empty() {
            let method = req.method().clone();
            let pq = req
                .uri()
                .path_and_query()
                .map(|x| x.as_str())
                .unwrap_or("/");
            let target_url = format!("{}{}", upstream, pq);
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .unwrap();
            if let Ok(body_bytes) =
                axum::body::to_bytes(req.into_body(), 16 * 1024 * 1024).await
            {
                let req_method = reqwest::Method::from_bytes(method.as_str().as_bytes())
                    .unwrap_or(reqwest::Method::GET);
                if let Ok(r) = client
                    .request(req_method, &target_url)
                    .body(body_bytes.to_vec())
                    .send()
                    .await
                {
                    let status =
                        StatusCode::from_u16(r.status().as_u16()).unwrap_or(StatusCode::OK);
                    let bytes = r.bytes().await.unwrap_or_default();
                    return (status, bytes).into_response();
                }
            }
        }
    }

    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": "Endpoint not found" })),
    )
        .into_response()
}

pub fn is_allowed_origin(origin: &str) -> bool {
    origin.starts_with("tauri://")
        || origin == "http://tauri.localhost"
        || origin == "https://tauri.localhost"
        || origin == "http://localhost"
        || origin == "https://localhost"
        || origin.starts_with("http://localhost:")
        || origin.starts_with("https://localhost:")
        || origin == "http://127.0.0.1"
        || origin.starts_with("http://127.0.0.1:")
}

pub fn is_loopback_host(host: &str) -> bool {
    let trimmed = host.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return true;
    }
    let host_only = if trimmed.starts_with('[') {
        trimmed
            .split(']')
            .next()
            .map(|s| format!("{}]", s))
            .unwrap_or(trimmed.clone())
    } else {
        trimmed
            .split(':')
            .next()
            .unwrap_or(&trimmed)
            .to_string()
    };
    matches!(
        host_only.as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "::1" | "tauri.localhost"
    )
}

fn extract_bearer_or_query_token(req: &Request) -> Option<String> {
    if let Some(auth) = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(token) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            return Some(token.trim().to_string());
        }
    }
    if let Some(query) = req.uri().query() {
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if (k == "auth_token" || k == "token") && v.starts_with("ark_pair_") {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn is_pairing_complete_path(path: &str) -> bool {
    matches!(
        path,
        "/api/pairing/complete" | "/pairing/complete" | "/api/pairing/verify" | "/pairing/verify"
    )
}

pub async fn cors_and_auth_middleware(req: Request, next: Next) -> Response {
    let origin_hdr = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let mut allowed_remote_origin: Option<String> = None;
    if let Some(origin) = origin_hdr.as_deref() {
        if is_allowed_origin(origin) {
            allowed_remote_origin = None;
        } else if remote_access::is_remote_origin_allowed(origin) {
            allowed_remote_origin = Some(origin.to_string());
        } else {
            return Response::builder()
                .status(StatusCode::FORBIDDEN)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"error":"Forbidden: cross-site browser access to the local engine is blocked"}"#,
                ))
                .unwrap();
        }
    }

    let allow_origin_value = allowed_remote_origin.as_deref().unwrap_or("*");

    if req.method() == Method::OPTIONS {
        return Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, allow_origin_value)
            .header(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                "GET, POST, PUT, PATCH, DELETE, OPTIONS",
            )
            .header(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                "Content-Type, Authorization, x-arunika-directory, x-opencode-directory, x-arunika-workspace, x-arunika-ticket, x-opencode-ticket",
            )
            .body(Body::empty())
            .unwrap();
    }

    let host_hdr = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let is_remote_request =
        allowed_remote_origin.is_some() || (!host_hdr.is_empty() && !is_loopback_host(host_hdr));

    let expected_pass = std::env::var("Arunika_SERVER_PASSWORD")
        .or_else(|_| std::env::var("ARUNIKA_SERVER_PASSWORD"))
        .unwrap_or_default();
    let has_password = !expected_pass.is_empty();
    let remote_pairing_required =
        is_remote_request && remote_access::is_enabled() && remote_access::requires_pairing();

    if has_password || remote_pairing_required {
        let allow_pairing_exchange =
            req.method() == Method::POST && is_pairing_complete_path(req.uri().path());

        let mut authorized = allow_pairing_exchange;

        if !authorized && has_password {
            let expected_user = std::env::var("Arunika_SERVER_USERNAME")
                .or_else(|_| std::env::var("ARUNIKA_SERVER_USERNAME"))
                .unwrap_or_else(|_| "arunika".to_string());
            let expected_b64 = base64::engine::general_purpose::STANDARD
                .encode(format!("{}:{}", expected_user, expected_pass));
            let expected_hdr = format!("Basic {}", expected_b64);

            let provided = req
                .headers()
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");

            authorized = provided == expected_hdr;
            if !authorized {
                if let Some(query) = req.uri().query() {
                    for pair in query.split('&') {
                        if let Some((k, v)) = pair.split_once('=') {
                            if k == "auth_token" || k == "token" {
                                if let Ok(decoded) = base64::engine::general_purpose::STANDARD
                                    .decode(v)
                                    .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(v))
                                    .or_else(|_| {
                                        base64::engine::general_purpose::STANDARD_NO_PAD.decode(v)
                                    })
                                {
                                    if let Ok(s) = String::from_utf8(decoded) {
                                        if s == format!("{}:{}", expected_user, expected_pass) {
                                            authorized = true;
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if !authorized {
            if let Some(bearer) = extract_bearer_or_query_token(&req) {
                if pairing::verify_bearer_token(&bearer).is_some() {
                    authorized = true;
                }
            }
        }

        if !authorized && pty::is_connect_ticket_uri(req.uri()) {
            authorized = true;
        }

        if !authorized {
            return Response::builder()
                .status(StatusCode::UNAUTHORIZED)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, allow_origin_value)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"error":"Unauthorized"}"#))
                .unwrap();
        }
    }

    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    if let Ok(val) = header::HeaderValue::from_str(allow_origin_value) {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
    }
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        header::HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        header::HeaderValue::from_static(
            "Content-Type, Authorization, x-arunika-directory, x-opencode-directory, x-arunika-workspace, x-arunika-ticket, x-opencode-ticket",
        ),
    );
    resp
}

#[cfg(test)]
mod origin_tests {
    use super::is_allowed_origin;

    #[test]
    fn allows_own_ui_and_local_dev_origins() {
        for origin in [
            "tauri://localhost",
            "http://tauri.localhost",
            "https://tauri.localhost",
            "http://localhost",
            "http://localhost:5173",
            "http://127.0.0.1:4173",
        ] {
            assert!(is_allowed_origin(origin), "{origin} should be allowed");
        }
    }

    #[test]
    fn blocks_arbitrary_web_origins() {
        for origin in [
            "https://evil.com",
            "null",
            "http://localhost.evil.com",
            "http://127.0.0.1.evil.com",
            "https://tauri.localhost.evil.com",
        ] {
            assert!(!is_allowed_origin(origin), "{origin} should be blocked");
        }
    }

    #[tokio::test]
    async fn local_dispatch_reaches_router_without_socket() {
        let (status, _, body) = super::handle_local_request("GET", "/api/health", vec![], None).await;
        assert_eq!(status, 200);
        assert!(String::from_utf8_lossy(&body).contains("\"healthy\":true"));
    }

    #[tokio::test]
    async fn local_dispatch_still_blocks_web_origins() {
        let (status, _, _) = super::handle_local_request(
            "GET",
            "/api/health",
            vec![("origin".to_string(), "https://evil.com".to_string())],
            None,
        )
        .await;
        assert_eq!(status, 403);
    }

    #[tokio::test]
    async fn local_dispatch_accepts_large_multimodal_image_payload() {
        let rt = super::EngineRuntime::in_memory();
        let (create_status, _, create_body) = rt
            .dispatch_local(
                "POST",
                "/api/session",
                vec![("content-type".to_string(), "application/json".to_string())],
                Some(
                    serde_json::to_vec(&serde_json::json!({
                        "model": { "providerID": "local-cli", "id": "gemini-3.8-flash-low" }
                    }))
                    .unwrap(),
                ),
            )
            .await;
        assert_eq!(create_status, 200);
        let sess_json: serde_json::Value = serde_json::from_slice(&create_body).unwrap();
        let sid = sess_json["data"]["id"].as_str().unwrap().to_string();

        let large_b64 = format!("data:image/png;base64,{}", "A".repeat(5 * 1024 * 1024));
        let prompt_payload = serde_json::json!({
            "prompt": {
                "text": "Analyze this screenshot",
                "files": [{
                    "name": "screenshot.png",
                    "uri": large_b64,
                    "mime": "image/png"
                }]
            }
        });
        let (prompt_status, _, resp_body) = rt
            .dispatch_local(
                "POST",
                &format!("/api/session/{}/prompt", sid),
                vec![("content-type".to_string(), "application/json".to_string())],
                Some(serde_json::to_vec(&prompt_payload).unwrap()),
            )
            .await;
        let _ = rt
            .dispatch_local("POST", &format!("/api/session/{}/abort", sid), vec![], None)
            .await;
        let _ = rt
            .dispatch_local("DELETE", &format!("/api/session/{}", sid), vec![], None)
            .await;
        assert_ne!(prompt_status, 413, "Should NOT reject with 413 Payload Too Large");
        assert_eq!(prompt_status, 200, "Should accept 5MB image prompt: {}", String::from_utf8_lossy(&resp_body));
    }

    #[test]
    fn loopback_host_detection_distinguishes_local_from_remote() {
        assert!(super::is_loopback_host("127.0.0.1:4096"));
        assert!(super::is_loopback_host("localhost:5173"));
        assert!(super::is_loopback_host("[::1]:4096"));
        assert!(super::is_loopback_host("tauri.localhost"));
        assert!(!super::is_loopback_host("192.168.1.50:4096"));
        assert!(!super::is_loopback_host("my-device.ts.net"));
        assert!(!super::is_loopback_host("127.0.0.1.evil.com"));
    }

    #[tokio::test]
    async fn local_dispatch_serves_remote_access_status() {
        let (status, _, body) =
            super::handle_local_request("GET", "/api/remote-access", vec![], None).await;
        assert_eq!(status, 200);
        let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(parsed.get("enabled").is_some());
        assert!(parsed.get("requirePairing").is_some());
    }

    #[test]
    fn pairing_complete_paths_and_bearer_extraction_work() {
        assert!(super::is_pairing_complete_path("/api/pairing/complete"));
        assert!(super::is_pairing_complete_path("/pairing/complete"));
        assert!(!super::is_pairing_complete_path("/api/pairing/create"));

        let req = axum::http::Request::builder()
            .uri("/api/session")
            .header(axum::http::header::AUTHORIZATION, "Bearer ark_pair_abc123")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(
            super::extract_bearer_or_query_token(&req).as_deref(),
            Some("ark_pair_abc123")
        );

        let q_req = axum::http::Request::builder()
            .uri("/api/event?token=ark_pair_xyz789")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(
            super::extract_bearer_or_query_token(&q_req).as_deref(),
            Some("ark_pair_xyz789")
        );
    }
}
