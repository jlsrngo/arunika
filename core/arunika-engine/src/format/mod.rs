pub use arunika_tool_runtime::format::{
    command_exists, format_file, formatter_status, FormatterStatus,
};
use axum::{
    extract::Query,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::paths::normalize_workspace_path;

fn extract_workspace(q: &HashMap<String, String>, headers: &HeaderMap) -> String {
    let dir = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or("");
    if dir.trim().is_empty() {
        String::new()
    } else {
        normalize_workspace_path(dir)
    }
}

async fn handle_formatter_status(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let ws = extract_workspace(&q, &headers);
    Json(formatter_status(&ws)).into_response()
}

async fn handle_format_file(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let ws = extract_workspace(&q, &headers);
    let Some(file) = body.get("file").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing 'file' path" })),
        )
            .into_response();
    };
    match format_file(&ws, file) {
        Ok(formatted) => Json(json!({ "formatted": formatted })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e })),
        )
            .into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route("/api/formatter", get(handle_formatter_status))
        .route("/formatter", get(handle_formatter_status))
        .route("/api/formatter/file", post(handle_format_file))
        .route("/formatter/file", post(handle_format_file))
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
