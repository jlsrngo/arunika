use axum::{
    extract::Query,
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use crate::paths::normalize_workspace_path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatterStatus {
    pub name: String,
    pub extensions: Vec<String>,
    pub enabled: bool,
}

struct FormatterSpec {
    name: &'static str,
    bin: &'static str,
    args: &'static [&'static str],
    extensions: &'static [&'static str],
}

const FORMATTERS: &[FormatterSpec] = &[
    FormatterSpec {
        name: "rustfmt",
        bin: "rustfmt",
        args: &["--edition", "2021"],
        extensions: &[".rs"],
    },
    FormatterSpec {
        name: "prettier",
        bin: "prettier",
        args: &["--write"],
        extensions: &[".ts", ".tsx", ".js", ".jsx", ".json", ".md", ".css"],
    },
    FormatterSpec {
        name: "gofmt",
        bin: "gofmt",
        args: &["-w"],
        extensions: &[".go"],
    },
    FormatterSpec {
        name: "ruff",
        bin: "ruff",
        args: &["format"],
        extensions: &[".py"],
    },
];

pub fn command_exists(bin: &str) -> bool {
    let checker = if cfg!(windows) { "where" } else { "which" };
    let mut cmd = Command::new(checker);
    cmd.arg(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

pub fn formatter_status(_workspace_dir: &str) -> Vec<FormatterStatus> {
    FORMATTERS
        .iter()
        .map(|spec| FormatterStatus {
            name: spec.name.to_string(),
            extensions: spec.extensions.iter().map(|s| s.to_string()).collect(),
            enabled: command_exists(spec.bin),
        })
        .collect()
}

pub fn format_file(workspace_dir: &str, filepath: &str) -> Result<bool, String> {
    let path = Path::new(filepath);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_lowercase()))
        .unwrap_or_default();
    if ext.is_empty() {
        return Ok(false);
    }

    let mut formatted = false;
    for spec in FORMATTERS {
        if !spec.extensions.contains(&ext.as_str()) {
            continue;
        }
        if !command_exists(spec.bin) {
            continue;
        }
        let mut cmd = Command::new(spec.bin);
        cmd.args(spec.args).arg(filepath);
        if !workspace_dir.trim().is_empty() {
            cmd.current_dir(workspace_dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to run {}: {}", spec.name, e))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        formatted = true;
    }
    Ok(formatted)
}

async fn handle_formatter_status(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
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
        normalize_workspace_path(dir)
    };
    Json(formatter_status(&ws)).into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/api/formatter", get(handle_formatter_status))
        .route("/formatter", get(handle_formatter_status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_formatter_status_lists_builtin_specs() {
        let list = formatter_status("");
        let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"rustfmt"));
        assert!(names.contains(&"prettier"));
        assert!(names.contains(&"gofmt"));
        assert!(names.contains(&"ruff"));
    }
}
