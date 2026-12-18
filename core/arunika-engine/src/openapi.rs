use axum::{
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};

pub fn openapi_document() -> Value {
    let mut paths = serde_json::Map::new();
    let part_a = json!({
        "/api/health": { "get": { "summary": "Health check" } },
        "/api/event": { "get": { "summary": "Server-Sent Events stream" } },
        "/api/installation": { "get": { "summary": "Installation version, channel, and user-agent" } },
        "/api/session": {
            "get": { "summary": "List sessions" },
            "post": { "summary": "Create session" }
        },
        "/api/session/{id}": {
            "get": { "summary": "Get session" },
            "patch": { "summary": "Update session" },
            "delete": { "summary": "Delete session" }
        },
        "/api/session/{id}/prompt": { "post": { "summary": "Send prompt to session" } },
        "/api/session/{id}/abort": { "post": { "summary": "Abort running session" } },
        "/api/command": { "get": { "summary": "List slash commands including MCP prompts" } },
        "/api/mcp": { "get": { "summary": "List MCP server status and tools" } },
        "/api/mcp/resources": { "get": { "summary": "List MCP resources" } },
        "/api/mcp/resources/read": { "post": { "summary": "Read an MCP resource" } },
        "/api/mcp/{name}/auth": {
            "get": { "summary": "Get MCP OAuth status" },
            "delete": { "summary": "Remove MCP OAuth credentials" }
        },
        "/api/mcp/{name}/auth/start": { "post": { "summary": "Start MCP OAuth PKCE flow" } },
        "/api/mcp/{name}/auth/callback": { "post": { "summary": "Complete MCP OAuth callback" } },
        "/api/formatter": { "get": { "summary": "List formatter status" } },
        "/api/formatter/file": { "post": { "summary": "Format a file" } }
    });
    let part_b = json!({
        "/api/ide": { "get": { "summary": "List detected and installed IDEs" } },
        "/api/ide/install": { "post": { "summary": "Install IDE extension" } },
        "/api/pty": {
            "get": { "summary": "List PTY sessions" },
            "post": { "summary": "Create PTY session" }
        },
        "/api/pty/{id}": {
            "get": { "summary": "Get PTY session" },
            "put": { "summary": "Update PTY session" },
            "delete": { "summary": "Remove PTY session" }
        },
        "/api/pty/{id}/connect-token": { "post": { "summary": "Issue single-use PTY WebSocket ticket" } },
        "/api/pty/{id}/connect": { "get": { "summary": "Connect to PTY over WebSocket" } },
        "/api/worktree": {
            "get": { "summary": "List git worktrees" },
            "post": { "summary": "Create git worktree" },
            "delete": { "summary": "Remove git worktree" }
        },
        "/api/permission": { "get": { "summary": "List pending permissions" } },
        "/api/question": { "get": { "summary": "List pending questions" } },
        "/api/automation": {
            "get": { "summary": "List automation jobs" },
            "post": { "summary": "Create automation job" }
        },
        "/api/acp": { "post": { "summary": "Execute ACP JSON-RPC request" } },
        "/api/acp/events": { "get": { "summary": "Stream ACP session/update and permission notifications (SSE)" } },
        "/api/session/{id}/share": {
            "post": { "summary": "Share session (discontinued: returns 410)" },
            "delete": { "summary": "Unshare session locally" }
        },
        "/api/sync/events": { "get": { "summary": "List SyncEvent log entries since sequence number" } },
        "/api/account": { "get": { "summary": "List logged-in accounts and active organization" } },
        "/api/account/login": { "post": { "summary": "Start OAuth device-code login" } },
        "/api/account/poll": { "post": { "summary": "Poll OAuth device-code token" } },
        "/api/account/active": { "post": { "summary": "Set active account and organization" } },
        "/api/account/{id}": { "delete": { "summary": "Remove stored account" } },
        "/api/workspace": {
            "get": { "summary": "List registered workspaces" },
            "post": { "summary": "Create local or worktree workspace" }
        },
        "/api/workspace/{id}": { "delete": { "summary": "Remove workspace" } },
        "/api/workspace/{id}/warp": { "post": { "summary": "Warp session to target workspace" } },
        "/doc": { "get": { "summary": "OpenAPI 3.1 specification" } }
    });
    if let Some(obj) = part_a.as_object() {
        for (k, v) in obj {
            paths.insert(k.clone(), v.clone());
        }
    }
    if let Some(obj) = part_b.as_object() {
        for (k, v) in obj {
            paths.insert(k.clone(), v.clone());
        }
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Arunika Engine API",
            "version": crate::ENGINE_VERSION,
            "description": "Local HTTP and WebSocket API for Arunika Engine."
        },
        "paths": Value::Object(paths)
    })
}

async fn handle_openapi_doc() -> Response {
    Json(openapi_document()).into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/doc", get(handle_openapi_doc))
        .route("/api/doc", get(handle_openapi_doc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_openapi_doc_route() {
        let app = router();
        let req = axum::http::Request::builder()
            .method("GET")
            .uri("/doc")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), axum::http::StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let val: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(val["openapi"], "3.1.0");
        assert!(val["paths"]["/api/health"].is_object());
        assert!(val["paths"]["/api/pty/{id}/connect"].is_object());
        assert!(val["paths"]["/doc"].is_object());
    }
}
