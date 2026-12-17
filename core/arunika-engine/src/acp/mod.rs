use axum::{
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};

use crate::paths::{gen_id, normalize_workspace_path, now_ms};

fn rpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn rpc_err(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

fn extract_prompt_text(params: &Value) -> String {
    if let Some(s) = params.get("prompt").and_then(|v| v.as_str()) {
        return s.to_string();
    }
    if let Some(arr) = params.get("prompt").and_then(|v| v.as_array()) {
        let parts: Vec<&str> = arr
            .iter()
            .filter_map(|item| {
                if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                    item.get("text").and_then(|v| v.as_str())
                } else {
                    item.get("text").and_then(|v| v.as_str())
                }
            })
            .collect();
        return parts.join("\n");
    }
    String::new()
}

pub async fn handle_rpc(req: &Value) -> Value {
    handle_rpc_on(crate::EngineRuntime::shared(), req).await
}

pub async fn handle_rpc_on(rt: &crate::EngineRuntime, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => {
            let proto = params
                .get("protocolVersion")
                .cloned()
                .unwrap_or_else(|| json!(1));
            rpc_ok(
                id,
                json!({
                    "protocolVersion": proto,
                    "agentInfo": {
                        "name": "arunika",
                        "version": crate::ENGINE_VERSION
                    },
                    "agentCapabilities": {
                        "loadSession": true,
                        "promptCapabilities": {
                            "image": false,
                            "embeddedContext": true
                        }
                    }
                }),
            )
        }
        "session/new" => {
            let cwd = params.get("cwd").and_then(|v| v.as_str()).unwrap_or(".");
            let dir = normalize_workspace_path(cwd);
            let sid = gen_id("ses_acp");
            let now = now_ms();
            rt.session_state.with_store(|store| {
                store.sessions.insert(
                    sid.clone(),
                    json!({
                        "id": sid,
                        "title": "ACP Session",
                        "directory": dir,
                        "time": { "created": now, "updated": now }
                    }),
                );
                rt.session_state.save_store(store);
            });
            rpc_ok(
                id,
                json!({
                    "sessionId": sid,
                    "modes": {
                        "currentModeId": "build",
                        "availableModes": [
                            { "id": "build", "name": "Build" },
                            { "id": "plan", "name": "Plan" }
                        ]
                    }
                }),
            )
        }
        "session/load" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let found = rt
                .session_state
                .with_store(|store| store.sessions.get(sid).cloned());
            if found.is_some() {
                rpc_ok(id, json!({ "sessionId": sid }))
            } else {
                rpc_err(id, -32004, "Session not found")
            }
        }
        "session/list" => {
            let cwd_filter = params
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(normalize_workspace_path);
            let sessions: Vec<Value> = rt.session_state.with_store(|store| {
                store
                    .sessions
                    .values()
                    .filter(|s| {
                        cwd_filter.as_ref().map_or(true, |cwd| {
                            s.get("directory")
                                .and_then(|v| v.as_str())
                                .map(|d| d.eq_ignore_ascii_case(cwd))
                                .unwrap_or(false)
                        })
                    })
                    .map(|s| {
                        json!({
                            "sessionId": s.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                            "cwd": s.get("directory").and_then(|v| v.as_str()).unwrap_or(""),
                            "title": s.get("title").and_then(|v| v.as_str()).unwrap_or("Session")
                        })
                    })
                    .collect()
            });
            rpc_ok(id, json!({ "sessions": sessions }))
        }
        "session/prompt" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let prompt_text = extract_prompt_text(&params);
            if sid.is_empty() || prompt_text.trim().is_empty() {
                return rpc_err(id, -32602, "sessionId and prompt are required");
            }
            let dir = rt.session_state.with_store(|store| {
                store
                    .sessions
                    .get(&sid)
                    .and_then(|s| s.get("directory"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            });
            let Some(workspace_dir) = dir else {
                return rpc_err(id, -32004, "Session not found");
            };
            let reply = rt
                .llm
                .run_session_prompt_sync(&sid, &workspace_dir, &prompt_text, Some("acp"))
                .await;
            rpc_ok(
                id,
                json!({
                    "stopReason": "end_turn",
                    "output": reply
                }),
            )
        }
        "session/cancel" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !sid.is_empty() {
                rt.llm.abort_session(sid);
            }
            rpc_ok(id, json!({ "cancelled": true }))
        }
        _ => rpc_err(id, -32601, "Method not found"),
    }
}

pub async fn run_stdio_loop() {
    crate::ensure_runtime_registered();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let reader = BufReader::new(stdin.lock());
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => handle_rpc(&req).await,
            Err(_) => rpc_err(Value::Null, -32700, "Parse error"),
        };
        let _ = writeln!(stdout, "{}", resp);
        let _ = stdout.flush();
    }
}

async fn handle_http_acp(Json(body): Json<Value>) -> Response {
    Json(handle_rpc(&body).await).into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/api/acp", post(handle_http_acp))
        .route("/acp", post(handle_http_acp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_acp_initialize_new_list_and_unknown_method() {
        let init_res = handle_rpc(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": 1 }
        }))
        .await;
        assert_eq!(init_res["result"]["agentInfo"]["name"], "arunika");

        let new_res = handle_rpc(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "session/new",
            "params": { "cwd": "." }
        }))
        .await;
        let sid = new_res["result"]["sessionId"].as_str().unwrap().to_string();
        assert!(sid.starts_with("ses_acp"));

        let list_res = handle_rpc(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "session/list",
            "params": {}
        }))
        .await;
        let sessions = list_res["result"]["sessions"].as_array().unwrap();
        assert!(sessions.iter().any(|s| s["sessionId"] == sid));

        let err_res = handle_rpc(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "unknown/method"
        }))
        .await;
        assert_eq!(err_res["error"]["code"], -32601);
    }
}
