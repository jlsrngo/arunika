use axum::{
    extract::Query,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::io::{BufRead, BufReader, Write};
use tokio::sync::mpsc;
use tokio_stream::wrappers::BroadcastStream;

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
        "authenticate" => rpc_ok(id, json!({})),
        "session/set_mode" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mode_id = params.get("modeId").and_then(|v| v.as_str()).unwrap_or("");
            if sid.is_empty() || mode_id.is_empty() {
                return rpc_err(id, -32602, "sessionId and modeId are required");
            }
            let updated = rt.session_state.with_store(|store| {
                let Some(s) = store.sessions.get_mut(sid) else {
                    return false;
                };
                if let Some(obj) = s.as_object_mut() {
                    obj.insert("acpMode".to_string(), json!(mode_id));
                }
                rt.session_state.save_store(store);
                true
            });
            if updated {
                rpc_ok(id, json!({}))
            } else {
                rpc_err(id, -32004, "Session not found")
            }
        }
        "session/set_model" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let model_id = params.get("modelId").and_then(|v| v.as_str()).unwrap_or("");
            if sid.is_empty() || model_id.is_empty() {
                return rpc_err(id, -32602, "sessionId and modelId are required");
            }
            let updated = rt.session_state.with_store(|store| {
                let Some(s) = store.sessions.get_mut(sid) else {
                    return false;
                };
                if let Some(obj) = s.as_object_mut() {
                    obj.insert("acpModel".to_string(), json!(model_id));
                }
                rt.session_state.save_store(store);
                true
            });
            if updated {
                rpc_ok(id, json!({}))
            } else {
                rpc_err(id, -32004, "Session not found")
            }
        }
        "session/fork" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if sid.is_empty() {
                return rpc_err(id, -32602, "sessionId is required");
            }
            let new_sid = gen_id("ses_acp");
            let now = now_ms();
            let forked = rt.session_state.with_store(|store| {
                let Some(orig) = store.sessions.get(sid).cloned() else {
                    return false;
                };
                let mut cloned = orig;
                if let Some(obj) = cloned.as_object_mut() {
                    obj.insert("id".to_string(), json!(new_sid));
                    obj.insert("parentID".to_string(), json!(sid));
                    obj.insert("time".to_string(), json!({ "created": now, "updated": now }));
                }
                store.sessions.insert(new_sid.clone(), cloned);
                if let Some(msgs) = store.messages.get(sid).cloned() {
                    store.messages.insert(new_sid.clone(), msgs);
                }
                rt.session_state.save_store(store);
                true
            });
            if forked {
                rpc_ok(id, json!({ "sessionId": new_sid }))
            } else {
                rpc_err(id, -32004, "Session not found")
            }
        }
        "session/close" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if sid.is_empty() {
                return rpc_err(id, -32602, "sessionId is required");
            }
            rt.llm.abort_session(sid);
            let removed = rt.session_state.with_store(|store| {
                let existed = store.sessions.remove(sid).is_some();
                store.messages.remove(sid);
                if existed {
                    rt.session_state.save_store(store);
                }
                existed
            });
            if removed {
                rpc_ok(id, json!({}))
            } else {
                rpc_err(id, -32004, "Session not found")
            }
        }
        "permission/reply" => {
            let req_id = params
                .get("requestId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let reply_raw = params.get("reply").and_then(|v| v.as_str()).unwrap_or("");
            let reply_norm = match reply_raw {
                "allow-once" | "once" => "once",
                "allow-always" | "always" => "always",
                "reject-once" | "reject" | "deny" => "reject",
                _ => {
                    return rpc_err(id, -32602, "Invalid permission reply");
                }
            };
            if req_id.is_empty() {
                return rpc_err(id, -32602, "requestId is required");
            }
            let message = params
                .get("message")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let resolved =
                rt.permissions
                    .resolve_reply(rt.events.as_ref(), req_id, reply_norm, message);
            rpc_ok(id, json!({ "resolved": resolved }))
        }
        _ => rpc_err(id, -32601, "Method not found"),
    }
}

fn tool_kind_for_name(name: &str) -> &'static str {
    match name {
        "read" | "list" | "glob" | "grep" => "read",
        "write" | "edit" | "apply_patch" => "edit",
        "bash" => "execute",
        "webfetch" | "websearch" => "fetch",
        _ => "other",
    }
}

pub fn map_engine_event_to_acp_notification(
    event: &Value,
    session_filter: Option<&str>,
) -> Option<Value> {
    let event_type = event.get("type").and_then(|v| v.as_str())?;
    let props = event.get("properties").unwrap_or(event);
    let sid = props
        .get("sessionID")
        .or_else(|| props.get("sessionId"))
        .and_then(|v| v.as_str())?;
    if let Some(filter) = session_filter.filter(|s| !s.is_empty()) {
        if sid != filter {
            return None;
        }
    }

    match event_type {
        "session.next.text.delta" => {
            let delta = props.get("delta").and_then(|v| v.as_str()).unwrap_or("");
            if delta.is_empty() {
                return None;
            }
            Some(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": sid,
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "messageId": props.get("messageID").cloned().unwrap_or(Value::Null),
                        "content": { "type": "text", "text": delta }
                    }
                }
            }))
        }
        "session.next.reasoning.delta" => {
            let delta = props.get("delta").and_then(|v| v.as_str()).unwrap_or("");
            if delta.is_empty() {
                return None;
            }
            Some(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": sid,
                    "update": {
                        "sessionUpdate": "agent_thought_chunk",
                        "messageId": props.get("id").cloned().unwrap_or(Value::Null),
                        "content": { "type": "text", "text": delta }
                    }
                }
            }))
        }
        "session.next.tool.called" => {
            let call_id = props.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let name = props.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
            Some(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": sid,
                    "update": {
                        "sessionUpdate": "tool_call",
                        "toolCallId": call_id,
                        "title": name,
                        "kind": tool_kind_for_name(name),
                        "status": "in_progress",
                        "rawInput": props.get("input").cloned().unwrap_or_else(|| json!({}))
                    }
                }
            }))
        }
        "session.next.tool.success" => {
            let call_id = props.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let content = props
                .get("content")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|c| json!({ "type": "content", "content": c }))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Some(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": sid,
                    "update": {
                        "sessionUpdate": "tool_call_update",
                        "toolCallId": call_id,
                        "status": "completed",
                        "content": content,
                        "rawOutput": props.get("structured").cloned().unwrap_or(Value::Null)
                    }
                }
            }))
        }
        "session.next.tool.failed" => {
            let call_id = props
                .get("id")
                .or_else(|| props.get("callID"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let content = props
                .get("content")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|c| json!({ "type": "content", "content": c }))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Some(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": sid,
                    "update": {
                        "sessionUpdate": "tool_call_update",
                        "toolCallId": call_id,
                        "status": "failed",
                        "content": content,
                        "error": props.get("error").cloned().unwrap_or(Value::Null)
                    }
                }
            }))
        }
        "session.next.step.ended" => {
            let tokens = props.get("tokens").cloned().unwrap_or_else(|| json!({}));
            let used = tokens.get("input").and_then(|v| v.as_u64()).unwrap_or(0)
                + tokens.get("output").and_then(|v| v.as_u64()).unwrap_or(0);
            let cost = props.get("cost").and_then(|v| v.as_f64()).unwrap_or(0.0);
            Some(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": sid,
                    "update": {
                        "sessionUpdate": "usage_update",
                        "used": used,
                        "cost": { "amount": cost, "currency": "USD" }
                    }
                }
            }))
        }
        "permission.asked" => {
            let req_id = props.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let perm = props
                .get("permission")
                .and_then(|v| v.as_str())
                .unwrap_or("permission");
            let call_id = props
                .get("tool")
                .and_then(|t| t.get("callID"))
                .and_then(|v| v.as_str())
                .unwrap_or(req_id);
            Some(json!({
                "jsonrpc": "2.0",
                "method": "session/request_permission",
                "params": {
                    "sessionId": sid,
                    "requestId": req_id,
                    "toolCall": {
                        "toolCallId": call_id,
                        "title": perm,
                        "kind": tool_kind_for_name(perm),
                        "status": "pending",
                        "rawInput": props.get("metadata").cloned().unwrap_or_else(|| json!({}))
                    },
                    "options": [
                        { "optionId": "allow-once", "name": "Allow once", "kind": "allow_once" },
                        { "optionId": "allow-always", "name": "Always allow", "kind": "allow_always" },
                        { "optionId": "reject-once", "name": "Reject", "kind": "reject_once" }
                    ]
                }
            }))
        }
        _ => None,
    }
}

pub async fn run_stdio_loop() {
    crate::ensure_runtime_registered();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Value>();
    let writer_handle = tokio::spawn(async move {
        let mut stdout = std::io::stdout();
        while let Some(msg) = out_rx.recv().await {
            let _ = writeln!(stdout, "{}", msg);
            let _ = stdout.flush();
        }
    });

    let (in_tx, mut in_rx) = mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let reader = BufReader::new(stdin.lock());
        for line in reader.lines().map_while(Result::ok) {
            if in_tx.send(line).is_err() {
                break;
            }
        }
    });

    while let Some(line) = in_rx.recv().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req = match serde_json::from_str::<Value>(trimmed) {
            Ok(v) => v,
            Err(_) => {
                let _ = out_tx.send(rpc_err(Value::Null, -32700, "Parse error"));
                continue;
            }
        };
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        if method == "session/prompt" {
            let tx_clone = out_tx.clone();
            tokio::spawn(async move {
                let rt = crate::EngineRuntime::shared();
                let sid = req
                    .get("params")
                    .and_then(|p| p.get("sessionId"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut rx = rt.session_state.event_sender().subscribe();
                let stream_tx = tx_clone.clone();
                let sid_filter = sid.clone();
                let fwd = tokio::spawn(async move {
                    while let Ok(evt) = rx.recv().await {
                        if let Some(notif) =
                            map_engine_event_to_acp_notification(&evt, Some(&sid_filter))
                        {
                            let _ = stream_tx.send(notif);
                        }
                    }
                });
                let resp = handle_rpc_on(rt, &req).await;
                fwd.abort();
                let _ = tx_clone.send(resp);
            });
        } else {
            let resp = handle_rpc(&req).await;
            let _ = out_tx.send(resp);
        }
    }

    drop(out_tx);
    let _ = writer_handle.await;
}

async fn handle_http_acp(Json(body): Json<Value>) -> Response {
    Json(handle_rpc(&body).await).into_response()
}

async fn handle_http_acp_events(
    Query(q): Query<HashMap<String, String>>,
    rt_opt: Option<axum::Extension<std::sync::Arc<crate::EngineRuntime>>>,
) -> Response {
    let session_filter = q
        .get("sessionId")
        .or_else(|| q.get("sessionID"))
        .cloned()
        .unwrap_or_default();
    let rx = match rt_opt {
        Some(axum::Extension(rt)) => rt.session_state.event_sender().subscribe(),
        None => crate::session::get_event_sender().subscribe(),
    };
    let stream = BroadcastStream::new(rx).filter_map(move |res| {
        let filter = session_filter.clone();
        async move {
            let evt = res.ok()?;
            let filter_opt = if filter.is_empty() {
                None
            } else {
                Some(filter.as_str())
            };
            let notif = map_engine_event_to_acp_notification(&evt, filter_opt)?;
            let data = serde_json::to_string(&notif).ok()?;
            Some(Ok::<Event, Infallible>(Event::default().data(data)))
        }
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/api/acp", post(handle_http_acp))
        .route("/acp", post(handle_http_acp))
        .route("/api/acp/events", get(handle_http_acp_events))
        .route("/acp/events", get(handle_http_acp_events))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_acp_initialize_new_list_and_unknown_method() {
        let rt = crate::EngineRuntime::in_memory();
        let init_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": 1 }
            }),
        )
        .await;
        assert_eq!(init_res["result"]["agentInfo"]["name"], "arunika");

        let new_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/new",
                "params": { "cwd": "." }
            }),
        )
        .await;
        let sid = new_res["result"]["sessionId"].as_str().unwrap().to_string();
        assert!(sid.starts_with("ses_acp"));

        let list_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "session/list",
                "params": {}
            }),
        )
        .await;
        let sessions = list_res["result"]["sessions"].as_array().unwrap();
        assert!(sessions.iter().any(|s| s["sessionId"] == sid));

        let err_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "unknown/method"
            }),
        )
        .await;
        assert_eq!(err_res["error"]["code"], -32601);
    }

    #[tokio::test]
    async fn test_acp_lifecycle_methods_and_event_mapping() {
        let rt = crate::EngineRuntime::in_memory();
        let auth_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": "authenticate",
                "params": {}
            }),
        )
        .await;
        assert!(auth_res.get("result").is_some());

        let new_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "session/new",
                "params": { "cwd": "." }
            }),
        )
        .await;
        let sid = new_res["result"]["sessionId"].as_str().unwrap().to_string();

        let mode_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 12,
                "method": "session/set_mode",
                "params": { "sessionId": sid, "modeId": "plan" }
            }),
        )
        .await;
        assert!(mode_res.get("result").is_some());

        let model_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 13,
                "method": "session/set_model",
                "params": { "sessionId": sid, "modelId": "anthropic/claude-sonnet" }
            }),
        )
        .await;
        assert!(model_res.get("result").is_some());

        let fork_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 14,
                "method": "session/fork",
                "params": { "sessionId": sid }
            }),
        )
        .await;
        let forked_sid = fork_res["result"]["sessionId"].as_str().unwrap().to_string();
        assert_ne!(forked_sid, sid);

        let close_res = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 15,
                "method": "session/close",
                "params": { "sessionId": forked_sid }
            }),
        )
        .await;
        assert!(close_res.get("result").is_some());

        let load_closed = handle_rpc_on(
            &rt,
            &json!({
                "jsonrpc": "2.0",
                "id": 16,
                "method": "session/load",
                "params": { "sessionId": forked_sid }
            }),
        )
        .await;
        assert_eq!(load_closed["error"]["code"], -32004);

        let text_notif = map_engine_event_to_acp_notification(
            &json!({
                "type": "session.next.text.delta",
                "properties": { "sessionID": sid, "messageID": "msg_1", "delta": "hi" }
            }),
            Some(&sid),
        )
        .unwrap();
        assert_eq!(text_notif["method"], "session/update");
        assert_eq!(
            text_notif["params"]["update"]["sessionUpdate"],
            "agent_message_chunk"
        );
        assert_eq!(text_notif["params"]["update"]["content"]["text"], "hi");

        let tool_notif = map_engine_event_to_acp_notification(
            &json!({
                "type": "session.next.tool.called",
                "properties": { "sessionID": sid, "id": "call_1", "name": "bash", "input": { "command": "ls" } }
            }),
            Some(&sid),
        )
        .unwrap();
        assert_eq!(tool_notif["params"]["update"]["sessionUpdate"], "tool_call");
        assert_eq!(tool_notif["params"]["update"]["kind"], "execute");

        let usage_notif = map_engine_event_to_acp_notification(
            &json!({
                "type": "session.next.step.ended",
                "properties": { "sessionID": sid, "cost": 0.012, "tokens": { "input": 100, "output": 50 } }
            }),
            Some(&sid),
        )
        .unwrap();
        assert_eq!(
            usage_notif["params"]["update"]["sessionUpdate"],
            "usage_update"
        );
        assert_eq!(usage_notif["params"]["update"]["used"], 150);

        let perm_notif = map_engine_event_to_acp_notification(
            &json!({
                "type": "permission.asked",
                "properties": {
                    "id": "perm_1",
                    "sessionID": sid,
                    "permission": "bash",
                    "tool": { "callID": "call_1" },
                    "metadata": { "command": "rm -rf" }
                }
            }),
            Some(&sid),
        )
        .unwrap();
        assert_eq!(perm_notif["method"], "session/request_permission");
        assert_eq!(perm_notif["params"]["requestId"], "perm_1");
    }
}
