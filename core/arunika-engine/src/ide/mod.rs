use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::process::Command;

use crate::format::command_exists;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdeEntry {
    pub name: String,
    pub cmd: String,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IdeInstallOutcome {
    Installed,
    AlreadyInstalled,
}

const SUPPORTED_IDES: &[(&str, &str)] = &[
    ("Windsurf", "windsurf"),
    ("Visual Studio Code - Insiders", "code-insiders"),
    ("Visual Studio Code", "code"),
    ("Cursor", "cursor"),
    ("VSCodium", "codium"),
];

pub fn detect_active_ide() -> String {
    if std::env::var("TERM_PROGRAM").ok().as_deref() == Some("vscode") {
        if let Ok(askpass) = std::env::var("GIT_ASKPASS") {
            for (name, _) in SUPPORTED_IDES {
                if askpass.contains(name) {
                    return (*name).to_string();
                }
            }
        }
    }
    "unknown".to_string()
}

pub fn already_installed() -> bool {
    matches!(
        std::env::var("ARUNIKA_CALLER")
            .ok()
            .or_else(|| std::env::var("OPENCODE_CALLER").ok())
            .as_deref(),
        Some("vscode") | Some("vscode-insiders")
    )
}

pub fn list_installed_ides() -> Vec<IdeEntry> {
    SUPPORTED_IDES
        .iter()
        .map(|(name, cmd)| IdeEntry {
            name: (*name).to_string(),
            cmd: (*cmd).to_string(),
            installed: command_exists(cmd),
        })
        .collect()
}

fn find_ide_cmd(ide_name: &str) -> Option<&'static str> {
    SUPPORTED_IDES
        .iter()
        .find(|(name, cmd)| name.eq_ignore_ascii_case(ide_name) || cmd.eq_ignore_ascii_case(ide_name))
        .map(|(_, cmd)| *cmd)
}

pub fn install_extension_with_cmd(cmd_bin: &str) -> Result<IdeInstallOutcome, String> {
    let mut cmd = Command::new(cmd_bin);
    cmd.args(["--install-extension", "sst-dev.opencode"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to run {}: {}", cmd_bin, e))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(stderr.trim().to_string());
    }
    if stdout.contains("already installed") {
        return Ok(IdeInstallOutcome::AlreadyInstalled);
    }
    Ok(IdeInstallOutcome::Installed)
}

pub fn install_extension(ide_name: &str) -> Result<IdeInstallOutcome, String> {
    let Some(cmd_bin) = find_ide_cmd(ide_name.trim()) else {
        return Err(format!("Unknown IDE: {}", ide_name));
    };
    install_extension_with_cmd(cmd_bin)
}

async fn handle_ide_info() -> Response {
    Json(json!({
        "active": detect_active_ide(),
        "alreadyInstalled": already_installed(),
        "ides": list_installed_ides()
    }))
    .into_response()
}

async fn handle_ide_install(Json(body): Json<Value>) -> Response {
    let target = body
        .get("ide")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(detect_active_ide);
    if target == "unknown" || target.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "No target IDE specified or detected" })),
        )
            .into_response();
    }
    match install_extension(&target) {
        Ok(outcome) => Json(json!({
            "ok": true,
            "ide": target,
            "status": outcome
        }))
        .into_response(),
        Err(err) => {
            let status = if err.starts_with("Unknown IDE:") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (status, Json(json!({ "ok": false, "error": err }))).into_response()
        }
    }
}

pub fn router() -> Router {
    Router::new()
        .route("/api/ide", get(handle_ide_info))
        .route("/ide", get(handle_ide_info))
        .route("/api/ide/install", post(handle_ide_install))
        .route("/ide/install", post(handle_ide_install))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[test]
    fn test_list_installed_ides_returns_supported_entries() {
        let ides = list_installed_ides();
        assert_eq!(ides.len(), 5);
        assert!(ides.iter().any(|i| i.cmd == "code"));
        assert!(ides.iter().any(|i| i.cmd == "cursor"));
        assert_eq!(find_ide_cmd("Cursor"), Some("cursor"));
        assert_eq!(find_ide_cmd("code"), Some("code"));
        assert_eq!(find_ide_cmd("notepad"), None);
    }

    #[test]
    fn test_install_extension_rejects_unknown_ide() {
        let err = install_extension("UnknownEditor").unwrap_err();
        assert!(err.contains("Unknown IDE"));
    }

    #[tokio::test]
    async fn test_ide_info_and_install_routes() {
        let app = router();
        let req = axum::http::Request::builder()
            .method("GET")
            .uri("/api/ide")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let val: Value = serde_json::from_slice(&body).unwrap();
        assert!(val.get("active").is_some());
        assert!(val.get("alreadyInstalled").is_some());
        assert_eq!(val["ides"].as_array().map(|a| a.len()), Some(5));

        let req = axum::http::Request::builder()
            .method("POST")
            .uri("/api/ide/install")
            .header("content-type", "application/json")
            .body(axum::body::Body::from(r#"{"ide":"Nope"}"#))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }
}
