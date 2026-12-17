use axum::{
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::format::command_exists;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdeEntry {
    pub name: String,
    pub cmd: String,
    pub installed: bool,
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

async fn handle_ide_info() -> Response {
    Json(json!({
        "active": detect_active_ide(),
        "ides": list_installed_ides()
    }))
    .into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/api/ide", get(handle_ide_info))
        .route("/ide", get(handle_ide_info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_installed_ides_returns_supported_entries() {
        let ides = list_installed_ides();
        assert_eq!(ides.len(), 5);
        assert!(ides.iter().any(|i| i.cmd == "code"));
        assert!(ides.iter().any(|i| i.cmd == "cursor"));
    }
}
