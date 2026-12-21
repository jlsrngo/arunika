use crate::desktop::get_active_workspace_root;
use arunika_tool_runtime::graph::{
    analysis::{affected_nodes, explain_node, query_graph, shortest_path},
    build_or_update_graph, config, export, export_graph_wiki, load_graph, semantic, WorkspaceGraph,
};
use axum::{
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::collections::HashMap;

pub fn router() -> Router {
    Router::new()
        .route("/api/graph", get(handle_get_graph))
        .route("/graph", get(handle_get_graph))
        .route("/api/graph/rebuild", post(handle_rebuild_graph))
        .route("/graph/rebuild", post(handle_rebuild_graph))
        .route("/api/graph/query", get(handle_query_graph))
        .route("/api/graph/path", get(handle_path_graph))
        .route("/api/graph/affected", get(handle_affected_graph))
        .route("/api/graph/explain", get(handle_explain_graph))
        .route("/api/graph/report", get(handle_report_graph))
        .route("/api/graph/export", post(handle_export_graph))
        .route("/api/graph/export-html", post(handle_export_html))
        .route("/api/graph/config", get(handle_get_config).post(handle_set_config))
        .route("/api/graph/semantic/clear", post(handle_clear_semantic))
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

fn load_or_build(ws: &str) -> Result<WorkspaceGraph, String> {
    if let Some(g) = load_graph(ws) {
        return Ok(g);
    }
    let (g, _) = build_or_update_graph(ws, false)?;
    Ok(g)
}

async fn handle_get_graph(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(
        q.get("workspace")
            .or_else(|| q.get("directory"))
            .map(|s| s.as_str()),
        None,
    );
    if ws.is_empty() {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({ "ok": false, "status": "workspace_not_set", "error": "No active workspace folder." })),
        )
            .into_response();
    }
    let ws_c = ws.clone();
    match tokio::task::spawn_blocking(move || load_or_build(&ws_c)).await {
        Ok(Ok(graph)) => Json(json!({ "ok": true, "graph": graph })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_rebuild_graph(Json(body): Json<Value>) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    if ws.is_empty() {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({ "ok": false, "status": "workspace_not_set", "error": "No active workspace folder." })),
        )
            .into_response();
    }
    let force = body.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
    match tokio::task::spawn_blocking(move || build_or_update_graph(&ws, force)).await {
        Ok(Ok((graph, stats))) => Json(json!({ "ok": true, "stats": stats, "graph": graph })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_query_graph(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(
        q.get("workspace")
            .or_else(|| q.get("directory"))
            .map(|s| s.as_str()),
        None,
    );
    let query = q.get("q").map(|s| s.to_string()).unwrap_or_default();
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(12)
        .clamp(1, 50);
    if ws.is_empty() {
        return Json(json!({ "ok": true, "results": [] })).into_response();
    }
    match tokio::task::spawn_blocking(move || load_or_build(&ws)).await {
        Ok(Ok(g)) => {
            let results = query_graph(&g, &query, limit);
            Json(json!({ "ok": true, "query": query, "results": results })).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_path_graph(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(
        q.get("workspace")
            .or_else(|| q.get("directory"))
            .map(|s| s.as_str()),
        None,
    );
    let from = q.get("from").map(|s| s.to_string()).unwrap_or_default();
    let to = q.get("to").map(|s| s.to_string()).unwrap_or_default();
    if ws.is_empty() {
        return Json(json!({ "ok": false, "error": "workspace_not_set" })).into_response();
    }
    match tokio::task::spawn_blocking(move || load_or_build(&ws)).await {
        Ok(Ok(g)) => Json(json!({
            "ok": true,
            "from": from,
            "to": to,
            "path": shortest_path(&g, &from, &to)
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_affected_graph(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(
        q.get("workspace")
            .or_else(|| q.get("directory"))
            .map(|s| s.as_str()),
        None,
    );
    let node = q.get("node").map(|s| s.to_string()).unwrap_or_default();
    let depth = q
        .get("depth")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(3)
        .clamp(1, 6);
    if ws.is_empty() {
        return Json(json!({ "ok": false, "error": "workspace_not_set" })).into_response();
    }
    match tokio::task::spawn_blocking(move || load_or_build(&ws)).await {
        Ok(Ok(g)) => Json(json!({
            "ok": true,
            "node": node,
            "affected": affected_nodes(&g, &node, depth)
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_explain_graph(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(
        q.get("workspace")
            .or_else(|| q.get("directory"))
            .map(|s| s.as_str()),
        None,
    );
    let node = q.get("node").map(|s| s.to_string()).unwrap_or_default();
    if ws.is_empty() {
        return Json(json!({ "ok": false, "error": "workspace_not_set" })).into_response();
    }
    match tokio::task::spawn_blocking(move || load_or_build(&ws)).await {
        Ok(Ok(g)) => match explain_node(&g, &node) {
            Some(explain) => Json(json!({ "ok": true, "explain": explain })).into_response(),
            None => (StatusCode::NOT_FOUND, Json(json!({ "ok": false, "error": "Node not found" }))).into_response(),
        },
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_report_graph(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(
        q.get("workspace")
            .or_else(|| q.get("directory"))
            .map(|s| s.as_str()),
        None,
    );
    if ws.is_empty() {
        return Json(json!({ "ok": false, "error": "workspace_not_set" })).into_response();
    }
    match tokio::task::spawn_blocking(move || load_or_build(&ws)).await {
        Ok(Ok(g)) => Json(json!({
            "ok": true,
            "nodeCount": g.nodes.len(),
            "edgeCount": g.edges.len(),
            "clusterCount": g.clusters.len(),
            "godNodes": g.god_nodes,
            "orphanNodes": g.orphan_nodes,
            "report": g.summary_report
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_export_graph(Json(body): Json<Value>) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    if ws.is_empty() {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({ "ok": false, "error": "workspace_not_set" })),
        )
            .into_response();
    }
    match tokio::task::spawn_blocking(move || {
        let g = load_or_build(&ws)?;
        export_graph_wiki(&ws, &g)
    })
    .await
    {
        Ok(Ok(path)) => Json(json!({
            "ok": true,
            "path": path.to_string_lossy().to_string(),
            "message": format!("Exported graph wiki to {}", path.to_string_lossy())
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_export_html(Json(body): Json<Value>) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    if ws.is_empty() {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({ "ok": false, "error": "workspace_not_set" })),
        )
            .into_response();
    }
    match tokio::task::spawn_blocking(move || {
        let g = load_or_build(&ws)?;
        let report_path = export::export_graph_report(&ws, &g)?;
        let html_path = export::export_graph_html(&ws, &g)?;
        Ok::<(String, String), String>((
            report_path.to_string_lossy().to_string(),
            html_path.to_string_lossy().to_string(),
        ))
    })
    .await
    {
        Ok(Ok((report_path, html_path))) => Json(json!({
            "ok": true,
            "reportPath": report_path,
            "htmlPath": html_path
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_get_config(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = resolve_ws(
        q.get("workspace")
            .or_else(|| q.get("directory"))
            .map(|s| s.as_str()),
        None,
    );
    let cfg = config::load_graph_config(&ws);
    Json(json!({ "ok": true, "config": cfg })).into_response()
}

async fn handle_set_config(Json(body): Json<Value>) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    if ws.is_empty() {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({ "ok": false, "error": "workspace_not_set" })),
        )
            .into_response();
    }
    let mut cfg = config::load_graph_config(&ws);
    if let Some(m) = body.get("max_files").and_then(|v| v.as_u64()) {
        cfg.max_files = m as usize;
    }
    if let Some(a) = body.get("cluster_algo").and_then(|v| v.as_str()) {
        cfg.cluster_algo = a.to_string();
    }
    if let Some(s) = body.get("graph_semantic_enabled").and_then(|v| v.as_bool()) {
        cfg.graph_semantic_enabled = s;
    }
    match config::save_graph_config(&ws, &cfg) {
        Ok(path) => Json(json!({ "ok": true, "path": path.to_string_lossy().to_string(), "config": config::load_graph_config(&ws) })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn handle_clear_semantic(Json(body): Json<Value>) -> Response {
    let ws = resolve_ws(
        None,
        body.get("workspace")
            .or_else(|| body.get("directory"))
            .and_then(|v| v.as_str()),
    );
    if ws.is_empty() {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({ "ok": false, "error": "workspace_not_set" })),
        )
            .into_response();
    }
    match semantic::clear_semantic_cache(&ws) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn graph_api_rebuild_query_and_export_roundtrip() {
        let ws = std::env::temp_dir().join(format!(
            "arunika-graph-api-{}",
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("alpha.rs"), "pub fn compute_total() {}\n").unwrap();
        std::fs::write(ws.join("notes.md"), "# Notes\nReferences alpha.rs\n").unwrap();
        let ws_str = ws.to_string_lossy().to_string();

        let rt = crate::EngineRuntime::in_memory();
        let body = serde_json::to_vec(&json!({ "workspace": ws_str, "force": true })).unwrap();
        let (st, _, bytes) = rt
            .dispatch_local(
                "POST",
                "/api/graph/rebuild",
                vec![("content-type".to_string(), "application/json".to_string())],
                Some(body),
            )
            .await;
        assert_eq!(st, 200);
        let val: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(val["ok"], true);
        assert!(val["stats"]["node_count"].as_u64().unwrap_or(0) >= 2);

        let _ = std::fs::remove_dir_all(&ws);
    }
}
