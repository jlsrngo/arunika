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
        .route("/api/graph/semantic/preview", post(handle_semantic_preview))
        .route("/api/graph/semantic/run", post(handle_semantic_run))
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

fn collect_semantic_docs(workspace_dir: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(workspace_dir);
    let mut docs = Vec::new();
    let ignore = arunika_contracts::ignore::WorkspaceIgnore::load(root);
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if docs.len() >= semantic::MAX_SEMANTIC_DOCS {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<std::path::PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if docs.len() >= semantic::MAX_SEMANTIC_DOCS {
                break;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if !arunika_contracts::ignore::WorkspaceIgnore::is_ignored_dir_name(name)
                    && !ignore.is_ignored(&rel, name, true)
                {
                    stack.push(path);
                }
                continue;
            }
            if !path.is_file()
                || ignore.is_ignored(&rel, name, false)
                || !semantic::is_valid_semantic_doc(std::path::Path::new(&rel))
            {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let p_str = path.to_string_lossy();
            let text = match ext.as_str() {
                "md" | "txt" | "csv" => std::fs::read_to_string(&path).unwrap_or_default(),
                "docx" => arunika_docs::build_word_map(&p_str).unwrap_or_default(),
                "xlsx" => arunika_docs::build_excel_map(&p_str).unwrap_or_default(),
                "pptx" => arunika_docs::build_ppt_map(&p_str).unwrap_or_default(),
                "pdf" => arunika_docs::build_pdf_map(&p_str, Some(8)).unwrap_or_default(),
                _ => continue,
            };
            if !text.trim().is_empty() {
                docs.push((format!("file:{rel}"), text));
            }
        }
    }
    docs
}

fn resolve_default_llm_endpoint() -> (String, String, String) {
    let cfg = crate::provider::read_arunika_config();
    let model_raw = cfg
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let (provider_id, model_id) = if let Some((p, m)) = model_raw.split_once('/') {
        (p.to_string(), m.to_string())
    } else {
        (String::new(), model_raw.to_string())
    };
    let base_url = if !provider_id.is_empty() {
        cfg.pointer(&format!("/provider/{}/options/baseURL", provider_id))
            .or_else(|| cfg.pointer(&format!("/provider/{}/api/url", provider_id)))
            .or_else(|| cfg.pointer(&format!("/provider/{}/api", provider_id)))
            .and_then(|v| v.as_str())
            .map(|s| s.trim_end_matches('/').to_string())
            .unwrap_or_else(crate::bridge::get_bridge_base_url)
    } else {
        crate::bridge::get_bridge_base_url()
    };
    let api_key = if !provider_id.is_empty() {
        cfg.pointer(&format!("/provider/{}/options/apiKey", provider_id))
            .or_else(|| cfg.pointer(&format!("/provider/{}/api/key", provider_id)))
            .and_then(|v| v.as_str())
            .unwrap_or("local-cli-bridge")
            .to_string()
    } else {
        "local-cli-bridge".to_string()
    };
    (base_url, api_key, model_id)
}

async fn handle_semantic_preview(Json(body): Json<Value>) -> Response {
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
    let cfg = config::load_graph_config(&ws);
    match tokio::task::spawn_blocking(move || {
        let docs = collect_semantic_docs(&ws);
        semantic::preview_semantic_scope(&docs)
    })
    .await
    {
        Ok((file_count, char_count)) => Json(json!({
            "ok": true,
            "enabled": cfg.graph_semantic_enabled,
            "fileCount": file_count,
            "charCount": char_count
        }))
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn handle_semantic_run(Json(body): Json<Value>) -> Response {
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
    let cfg = config::load_graph_config(&ws);
    if !cfg.graph_semantic_enabled {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": "semantic_disabled", "sentBytes": 0 })),
        )
            .into_response();
    }
    let (base_url, api_key, model_id) = resolve_default_llm_endpoint();
    if model_id.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "default_model_not_configured" })),
        )
            .into_response();
    }

    let res = tokio::task::spawn_blocking(move || {
        let docs = collect_semantic_docs(&ws);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(45))
            .build()
            .map_err(|e| e.to_string())?;
        let system_prompt = "Extract entities and relations as strict JSON matching {\"entities\":[{\"type\":\"vendor|party|document_no|account|period|other\",\"name\":\"...\",\"evidence\":\"exact substring\"}],\"relations\":[{\"from\":\"...\",\"to\":\"...\",\"relation\":\"...\",\"evidence\":\"exact substring\"}]}. Return JSON only.";

        let merged = semantic::run_semantic_extraction(&ws, true, &docs, |chunk| {
            let req = json!({
                "model": model_id,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": chunk }
                ],
                "temperature": 0.0
            });
            rt.block_on(async {
                let resp = client
                    .post(format!("{}/chat/completions", base_url))
                    .header("Content-Type", "application/json")
                    .header("Authorization", format!("Bearer {}", api_key))
                    .json(&req)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                if !resp.status().is_success() {
                    return Err(format!("llm_http_{}", resp.status()));
                }
                let data: Value = resp.json().await.map_err(|e| e.to_string())?;
                data.pointer("/choices/0/message/content")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .ok_or_else(|| "empty_llm_response".to_string())
            })
        });

        let mut graph = load_or_build(&ws)?;
        graph.nodes.retain(|n| n.kind != "entity");
        graph.edges.retain(|e| e.origin != arunika_tool_runtime::graph::EdgeOrigin::Llm);
        graph.nodes.extend(merged.nodes);
        graph.edges.extend(merged.edges);
        let mut algo_used = String::new();
        let (clusters, god_nodes, orphan_nodes, report) =
            arunika_tool_runtime::graph::analysis::finalize_graph_analysis_with_algo(
                &mut graph.nodes,
                &mut graph.edges,
                &ws,
                &cfg.cluster_algo,
                graph.meta.truncated,
                &graph.meta.skipped_files,
                graph.meta.ambiguous_calls,
                &mut algo_used,
            )?;
        graph.clusters = clusters;
        graph.god_nodes = god_nodes;
        graph.orphan_nodes = orphan_nodes;
        graph.summary_report = report;
        graph.meta.cluster_algo = algo_used;
        graph.meta.orphan_count = graph.nodes.iter().filter(|n| n.degree == 0).count();
        graph.meta.orphan_pct = if graph.nodes.is_empty() {
            0
        } else {
            ((graph.meta.orphan_count * 100) / graph.nodes.len()) as u32
        };
        let _ = arunika_tool_runtime::graph::save_graph(&ws, &graph);
        let _ = export::export_graph_report(&ws, &graph);
        let _ = export::export_graph_html(&ws, &graph);
        Ok::<Value, String>(json!({
            "ok": true,
            "stats": {
                "docsProcessed": merged.stats.docs_processed,
                "docsCached": merged.stats.docs_cached,
                "totalCharsSent": merged.stats.total_chars_sent,
                "entitiesKept": merged.stats.entities_kept,
                "entitiesDroppedEvidence": merged.stats.entities_dropped_evidence,
                "relationsKept": merged.stats.relations_kept,
                "relationsDroppedEvidence": merged.stats.relations_dropped_evidence,
                "truncated": merged.stats.truncated
            }
        }))
    })
    .await;

    match res {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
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

        let sem_body = serde_json::to_vec(&json!({ "workspace": ws_str })).unwrap();
        let (st_sem, _, bytes_sem) = rt
            .dispatch_local(
                "POST",
                "/api/graph/semantic/run",
                vec![("content-type".to_string(), "application/json".to_string())],
                Some(sem_body),
            )
            .await;
        assert_eq!(st_sem, 403);
        let sem_val: Value = serde_json::from_slice(&bytes_sem).unwrap();
        assert_eq!(sem_val["error"], "semantic_disabled");
        assert_eq!(sem_val["sentBytes"], 0);

        let prev_body = serde_json::to_vec(&json!({ "workspace": ws_str })).unwrap();
        let (st_prev, _, bytes_prev) = rt
            .dispatch_local(
                "POST",
                "/api/graph/semantic/preview",
                vec![("content-type".to_string(), "application/json".to_string())],
                Some(prev_body),
            )
            .await;
        assert_eq!(st_prev, 200);
        let prev_val: Value = serde_json::from_slice(&bytes_prev).unwrap();
        assert_eq!(prev_val["enabled"], false);
        assert!(prev_val["fileCount"].as_u64().unwrap_or(0) >= 1);

        let _ = std::fs::remove_dir_all(&ws);
    }
}
