use crate::arunika::background_review::{
    approve_proposal, list_pending_proposals, reject_proposal,
};
use crate::arunika::candidates::{
    list_agents_proposals, load_candidates, resolve_agents_proposal,
};
use crate::desktop::get_active_workspace_root;
use crate::session::session::EngineSessionState;
use arunika_contracts::memory::{
    append_daily_log, apply_memory_mutation, compact_memory_file, list_daily_logs,
    load_agents_md_corpus, memory_file_path, memory_status_json, read_ledger_entries,
    rollback_ledger_entry, search_memory_bm25, MemoryTarget,
};
use axum::{
    extract::{Path as AxumPath, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

pub fn router() -> Router {
    Router::new()
        .route("/api/memory", get(handle_get_memory).post(handle_mutate_memory))
        .route("/memory", get(handle_get_memory).post(handle_mutate_memory))
        .route("/api/memory/search", get(handle_search_memory))
        .route("/memory/search", get(handle_search_memory))
        .route(
            "/api/memory/proposals/:id/resolve",
            post(handle_resolve_proposal),
        )
        .route("/memory/proposals/:id/resolve", post(handle_resolve_proposal))
        .route("/api/memory/pending", get(handle_list_pending))
        .route("/memory/pending", get(handle_list_pending))
        .route(
            "/api/memory/pending/:id/resolve",
            post(handle_resolve_pending),
        )
        .route("/memory/pending/:id/resolve", post(handle_resolve_pending))
        .route("/api/memory/ledger", get(handle_get_ledger))
        .route("/memory/ledger", get(handle_get_ledger))
        .route(
            "/api/memory/ledger/:id/rollback",
            post(handle_rollback_ledger),
        )
        .route("/memory/ledger/:id/rollback", post(handle_rollback_ledger))
}

fn resolve_ws(query_ws: Option<&str>, body_ws: Option<&str>) -> String {
    query_ws
        .or(body_ws)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(get_active_workspace_root)
        .unwrap_or_default()
}

async fn handle_get_memory(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(q.get("workspace").map(|s| s.as_str()), None);
    let soul = memory_status_json(&ws, MemoryTarget::Soul);
    let user = memory_status_json(&ws, MemoryTarget::User);
    let workspace = memory_status_json(&ws, MemoryTarget::Workspace);
    let daily_logs: Vec<Value> = list_daily_logs(&ws)
        .into_iter()
        .take(30)
        .map(|(date, path)| {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            json!({
                "date": date,
                "path": path.to_string_lossy().to_string(),
                "bytes": size
            })
        })
        .collect();
    let proposals = list_agents_proposals(&ws);
    let candidates = load_candidates(&ws);
    let pending_learning = list_pending_proposals(&ws);
    let ledger = read_ledger_entries(&ws, 50);
    Json(json!({
        "ok": true,
        "workspaceRoot": ws,
        "soul": soul,
        "user": user,
        "workspace": workspace,
        "dailyLogs": daily_logs,
        "proposals": proposals,
        "candidates": candidates,
        "pendingLearning": pending_learning,
        "ledger": ledger
    }))
    .into_response()
}

async fn handle_mutate_memory(Json(body): Json<Value>) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    let action = body
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let target_raw = body
        .get("target")
        .and_then(|v| v.as_str())
        .unwrap_or("workspace");
    let Some(target) = MemoryTarget::parse(target_raw) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": format!("Invalid target: {}", target_raw) })),
        )
            .into_response();
    };

    if action == "log" {
        let content = body
            .get("content")
            .or_else(|| body.get("text"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        return match append_daily_log(&ws, content) {
            Ok(path) => Json(json!({ "ok": true, "path": path.to_string_lossy().to_string() })).into_response(),
            Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        };
    }

    let path = match memory_file_path(&ws, target) {
        Ok(p) => p,
        Err(e) => {
            return (StatusCode::PRECONDITION_FAILED, Json(json!({ "ok": false, "error": e })))
                .into_response()
        }
    };

    if action == "compact" {
        return match compact_memory_file(&path, target.budget()) {
            Ok((before, after, msg)) => Json(json!({
                "ok": true,
                "target": target.as_str(),
                "beforeChars": before,
                "afterChars": after,
                "maxChars": target.budget(),
                "message": msg
            }))
            .into_response(),
            Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        };
    }

    let content = body
        .get("content")
        .or_else(|| body.get("text"))
        .and_then(|v| v.as_str());
    let old_text = body
        .get("old_text")
        .or_else(|| body.get("oldText"))
        .and_then(|v| v.as_str());
    let agents_text = load_agents_md_corpus(&ws);

    match apply_memory_mutation(&path, target, &agents_text, &action, content, old_text) {
        Ok(res) => Json(serde_json::to_value(res).unwrap_or_else(|_| json!({ "ok": true }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn handle_search_memory(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let query = q.get("q").map(|s| s.trim()).unwrap_or("");
    if query.is_empty() {
        return Json(json!({ "ok": true, "query": "", "memoryHits": [], "sessionHits": [] }))
            .into_response();
    }
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(10)
        .clamp(1, 30);
    let ws = resolve_ws(q.get("workspace").map(|s| s.as_str()), None);
    let memory_hits = search_memory_bm25(&ws, query, limit);

    let q_lower = query.to_lowercase();
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let session_hits = state.with_store(|store| {
        let mut hits = Vec::new();
        for (sid, msgs) in &store.messages {
            let title = store
                .sessions
                .get(sid)
                .and_then(|s| s.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("Session")
                .to_string();
            for m in msgs.iter().rev() {
                let text = m
                    .get("text")
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        m.get("content")
                            .and_then(|v| v.as_array())
                            .and_then(|arr| arr.iter().find_map(|p| p.get("text").and_then(|t| t.as_str())))
                    })
                    .unwrap_or("");
                if text.to_lowercase().contains(&q_lower) {
                    let snippet: String = text.chars().take(180).collect();
                    hits.push(json!({
                        "sessionID": sid,
                        "title": title,
                        "role": m.get("role").and_then(|v| v.as_str()).unwrap_or("assistant"),
                        "snippet": snippet
                    }));
                    break;
                }
            }
            if hits.len() >= limit {
                break;
            }
        }
        hits
    });

    Json(json!({
        "ok": true,
        "query": query,
        "memoryHits": memory_hits,
        "sessionHits": session_hits
    }))
    .into_response()
}

async fn handle_resolve_proposal(
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    let approve = body
        .get("approve")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    match resolve_agents_proposal(&ws, &id, approve) {
        Ok(msg) => Json(json!({ "ok": true, "message": msg })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn handle_list_pending(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(q.get("workspace").map(|s| s.as_str()), None);
    let items = list_pending_proposals(&ws);
    Json(json!({ "ok": true, "pending": items })).into_response()
}

async fn handle_resolve_pending(
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    let approve = body
        .get("approve")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let result = if approve {
        approve_proposal(&ws, &id)
    } else {
        reject_proposal(&ws, &id)
    };
    match result {
        Ok(item) => Json(json!({ "ok": true, "proposal": item })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn handle_get_ledger(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(q.get("workspace").map(|s| s.as_str()), None);
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(50)
        .clamp(1, 500);
    let items = read_ledger_entries(&ws, limit);
    Json(json!({ "ok": true, "entries": items })).into_response()
}

async fn handle_rollback_ledger(
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    match rollback_ledger_entry(&ws, &id) {
        Ok(entry) => Json(json!({ "ok": true, "rolledBack": entry })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_api_search_and_resolve_roundtrip() {
        let rt = crate::EngineRuntime::in_memory();
        let (status, _, bytes) = rt
            .dispatch_local("GET", "/api/memory/search?q=test", vec![], None)
            .await;
        assert_eq!(status, 200);
        let val: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(val["ok"], true);
    }
}
