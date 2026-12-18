use axum::{
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InstallMethod {
    Curl,
    Npm,
    Yarn,
    Pnpm,
    Bun,
    Brew,
    Scoop,
    Choco,
    Cargo,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallationInfo {
    pub version: String,
    pub channel: String,
    pub method: InstallMethod,
    pub user_agent: String,
    pub local: bool,
}

pub fn channel() -> String {
    std::env::var("ARUNIKA_CHANNEL")
        .ok()
        .or_else(|| std::env::var("OPENCODE_CHANNEL").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local".to_string())
}

pub fn version() -> String {
    std::env::var("ARUNIKA_VERSION")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

pub fn is_local() -> bool {
    channel() == "local"
}

pub fn user_agent(client: &str) -> String {
    let target = if client.trim().is_empty() {
        "cli"
    } else {
        client.trim()
    };
    format!("arunika/{}/{}/{}", channel(), version(), target)
}

pub fn detect_method_from_path(exe_path: &str) -> InstallMethod {
    let lower = exe_path.to_lowercase();
    if lower.contains("\\scoop\\") || lower.contains("/scoop/") {
        InstallMethod::Scoop
    } else if lower.contains("\\chocolatey\\") || lower.contains("/chocolatey/") {
        InstallMethod::Choco
    } else if lower.contains("/homebrew/") || lower.contains("/linuxbrew/") || lower.contains("/cellar/") {
        InstallMethod::Brew
    } else if lower.contains("/.bun/") || lower.contains("\\.bun\\") {
        InstallMethod::Bun
    } else if lower.contains("/pnpm/") || lower.contains("\\pnpm\\") {
        InstallMethod::Pnpm
    } else if lower.contains("/yarn/") || lower.contains("\\yarn\\") {
        InstallMethod::Yarn
    } else if lower.contains("node_modules") || lower.contains("/npm/") || lower.contains("\\npm\\") {
        InstallMethod::Npm
    } else if lower.contains("\\.cargo\\") || lower.contains("/.cargo/") {
        InstallMethod::Cargo
    } else if lower.contains("\\.arunika\\") || lower.contains("/.arunika/") {
        InstallMethod::Curl
    } else {
        InstallMethod::Unknown
    }
}

pub fn detect_method() -> InstallMethod {
    std::env::current_exe()
        .ok()
        .map(|p| detect_method_from_path(&p.to_string_lossy()))
        .unwrap_or(InstallMethod::Unknown)
}

pub fn info() -> InstallationInfo {
    InstallationInfo {
        version: version(),
        channel: channel(),
        method: detect_method(),
        user_agent: user_agent("cli"),
        local: is_local(),
    }
}

async fn handle_installation_info() -> Response {
    Json(info()).into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/api/installation", get(handle_installation_info))
        .route("/installation", get(handle_installation_info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[test]
    fn test_user_agent_and_method_detection() {
        let ua = user_agent("desktop");
        assert!(ua.starts_with("arunika/"));
        assert!(ua.ends_with("/desktop"));
        assert_eq!(
            detect_method_from_path("C:\\Users\\dev\\scoop\\apps\\arunika\\arunika.exe"),
            InstallMethod::Scoop
        );
        assert_eq!(
            detect_method_from_path("/opt/homebrew/Cellar/arunika/1.0/bin/arunika"),
            InstallMethod::Brew
        );
        assert_eq!(
            detect_method_from_path("C:\\Users\\dev\\.cargo\\bin\\arunika.exe"),
            InstallMethod::Cargo
        );
        assert_eq!(
            detect_method_from_path("C:\\build\\target\\debug\\arunika-engine.exe"),
            InstallMethod::Unknown
        );
    }

    #[tokio::test]
    async fn test_installation_route_returns_info() {
        let app = router();
        let req = axum::http::Request::builder()
            .method("GET")
            .uri("/api/installation")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), axum::http::StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(val.get("version").and_then(|v| v.as_str()).is_some());
        assert!(val.get("channel").and_then(|v| v.as_str()).is_some());
        assert!(val.get("userAgent").and_then(|v| v.as_str()).is_some());
        assert!(val.get("local").and_then(|v| v.as_bool()).is_some());
    }
}
