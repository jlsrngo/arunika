use axum::{
    extract::{Path, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInfo {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub directory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
}

pub fn create_workspace(
    root_dir: &str,
    kind: &str,
    name: Option<&str>,
    branch: Option<&str>,
    extra: Option<Value>,
) -> Result<WorkspaceInfo, String> {
    let id = crate::paths::gen_id("wrk");
    let ws = match kind {
        "worktree" => {
            let created = crate::worktree::create_worktree(root_dir, name)
                .map_err(|e| format!("Failed to create worktree workspace: {}", e))?;
            WorkspaceInfo {
                id: id.clone(),
                kind: "worktree".to_string(),
                branch: created.branch,
                name: Some(created.name),
                directory: created.directory,
                extra,
            }
        }
        _ => WorkspaceInfo {
            id: id.clone(),
            kind: "local".to_string(),
            branch: branch.map(|s| s.to_string()),
            name: name.map(|s| s.to_string()),
            directory: crate::paths::normalize_workspace_path(root_dir),
            extra,
        },
    };
    crate::storage::write(&["workspace", &id], &ws).map_err(|e| e.to_string())?;
    Ok(ws)
}

pub fn list_workspaces() -> Vec<WorkspaceInfo> {
    let Ok(keys) = crate::storage::list(&["workspace"]) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in keys {
        let refs: Vec<&str> = key.iter().map(|s| s.as_str()).collect();
        if let Ok(ws) = crate::storage::read::<WorkspaceInfo>(&refs) {
            out.push(ws);
        }
    }
    out
}

pub fn get_workspace(id: &str) -> Option<WorkspaceInfo> {
    crate::storage::read::<WorkspaceInfo>(&["workspace", id]).ok()
}

pub fn remove_workspace(root_dir: &str, id: &str) -> Result<bool, String> {
    let Some(ws) = get_workspace(id) else {
        return Ok(false);
    };
    if ws.kind == "worktree" && !root_dir.trim().is_empty() {
        let _ = crate::worktree::remove_worktree(root_dir, &ws.directory);
    }
    crate::storage::remove(&["workspace", id]).map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn session_warp(
    rt: &crate::EngineRuntime,
    session_id: &str,
    workspace_id: &str,
) -> Result<WorkspaceInfo, String> {
    let Some(ws) = get_workspace(workspace_id) else {
        return Err(format!("Workspace '{}' not found", workspace_id));
    };
    let updated = rt.session_state.with_store(|store| {
        let Some(sess) = store.sessions.get_mut(session_id) else {
            return false;
        };
        if let Some(obj) = sess.as_object_mut() {
            obj.insert("directory".to_string(), json!(ws.directory));
            obj.insert("workspaceID".to_string(), json!(ws.id));
        }
        rt.session_state.save_store(store);
        true
    });
    if !updated {
        return Err(format!("Session '{}' not found", session_id));
    }
    rt.events.emit(
        &ws.directory,
        "workspace.warped",
        json!({
            "sessionID": session_id,
            "workspaceID": ws.id,
            "directory": ws.directory
        }),
    );
    Ok(ws)
}

async fn handle_list_workspaces() -> Response {
    Json(json!({ "workspaces": list_workspaces() })).into_response()
}

async fn handle_create_workspace(
    Query(q): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> Response {
    let root = body
        .get("directory")
        .and_then(|v| v.as_str())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or(".");
    let kind = body
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("local");
    let name = body.get("name").and_then(|v| v.as_str());
    let branch = body.get("branch").and_then(|v| v.as_str());
    let extra = body.get("extra").cloned();
    match create_workspace(root, kind, name, branch, extra) {
        Ok(ws) => Json(ws).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

async fn handle_remove_workspace(
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let root = q.get("directory").map(|s| s.as_str()).unwrap_or("");
    match remove_workspace(root, &id) {
        Ok(removed) => Json(json!({ "removed": removed })).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

async fn handle_warp_workspace(
    Path(id): Path<String>,
    rt_opt: Option<Extension<Arc<crate::EngineRuntime>>>,
    Json(body): Json<Value>,
) -> Response {
    let Some(sid) = body
        .get("sessionId")
        .or_else(|| body.get("sessionID"))
        .and_then(|v| v.as_str())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing sessionId" })),
        )
            .into_response();
    };
    let rt = rt_opt
        .map(|Extension(r)| r)
        .unwrap_or_else(|| Arc::clone(crate::EngineRuntime::shared()));
    match session_warp(&rt, sid, &id) {
        Ok(ws) => Json(ws).into_response(),
        Err(err) => (StatusCode::NOT_FOUND, Json(json!({ "error": err }))).into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route(
            "/api/workspace",
            get(handle_list_workspaces).post(handle_create_workspace),
        )
        .route(
            "/workspace",
            get(handle_list_workspaces).post(handle_create_workspace),
        )
        .route("/api/workspace/:id", delete(handle_remove_workspace))
        .route("/workspace/:id", delete(handle_remove_workspace))
        .route("/api/workspace/:id/warp", post(handle_warp_workspace))
        .route("/workspace/:id/warp", post(handle_warp_workspace))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workspace_crud_adapter_and_session_warp() {
        let storage_dir = std::env::temp_dir().join(format!(
            "arunika_cp_storage_{}",
            crate::paths::now_ms()
        ));
        std::env::set_var("ARUNIKA_STORAGE_DIR", &storage_dir);

        let ws = create_workspace(".", "local", Some("main-ws"), Some("main"), None).unwrap();
        assert!(list_workspaces().iter().any(|w| w.id == ws.id));

        let rt = crate::EngineRuntime::with_state(Arc::new(
            crate::session::session::EngineSessionState::in_memory(),
        ));
        let sid = crate::paths::gen_id("ses_cp");
        rt.session_state.with_store(|store| {
            store.sessions.insert(
                sid.clone(),
                json!({ "id": sid, "directory": "/old/dir" }),
            );
            rt.session_state.save_store(store);
        });

        let warped = session_warp(&rt, &sid, &ws.id).unwrap();
        assert_eq!(warped.id, ws.id);
        let new_dir = rt.session_state.with_store(|store| {
            store.sessions.get(&sid).unwrap()["directory"]
                .as_str()
                .unwrap()
                .to_string()
        });
        assert_eq!(new_dir, ws.directory);

        assert!(remove_workspace("", &ws.id).unwrap());
        assert!(get_workspace(&ws.id).is_none());

        std::env::remove_var("ARUNIKA_STORAGE_DIR");
        let _ = std::fs::remove_dir_all(&storage_dir);
    }
}
