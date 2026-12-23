pub use arunika_llm_runtime::session::{
    agent_turn, command, compaction, doom_loop, memory, model, prompt, summary, title,
};
pub mod canvas_extractor;
pub mod event_normalizer;
pub mod message;
#[allow(clippy::module_inception)]
pub mod session;
pub mod stats;
pub mod ui_mapper;
pub mod watcher;

#[allow(unused_imports)]
pub use memory::*;
pub use message::*;
pub use session::*;
pub use title::{derive_session_title, is_emoji_char};

use crate::files::urlencoding_decode;
use crate::paths::{gen_id, normalize_workspace_path, now_ms};
use arunika_llm_runtime::LlmRuntime;
use axum::{
    extract::{Path as AxumPath, Query},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Extension, Json, Router,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub fn router() -> Router {
    Router::new()
        .route("/api/session", get(handle_list).post(handle_create))
        .route("/session", get(handle_list).post(handle_create))
        .route("/api/session/cleanup-empty", post(stats::handle_cleanup_empty))
        .route("/session/cleanup-empty", post(stats::handle_cleanup_empty))
        .route("/api/session/active", get(handle_active))
        .route("/session/status", get(handle_active))
        .route(
            "/api/session/:id",
            get(handle_get).patch(handle_patch).delete(handle_delete),
        )
        .route(
            "/session/:id",
            get(handle_get).patch(handle_patch).delete(handle_delete),
        )
        .route("/api/session/:id/abort", post(handle_abort_route))
        .route("/session/:id/abort", post(handle_abort_route))
        .route("/api/session/:id/interrupt", post(handle_abort_route))
        .route("/session/:id/interrupt", post(handle_abort_route))
        .route(
            "/api/session/:id/message",
            get(handle_messages).post(handle_prompt_route),
        )
        .route(
            "/session/:id/message",
            get(handle_messages).post(handle_prompt_route),
        )
        .route("/api/session/:id/prompt", post(handle_prompt_route))
        .route("/session/:id/prompt", post(handle_prompt_route))
        .route("/session/:id/prompt_async", post(handle_prompt_route))
        .route("/api/session/:id/model", post(handle_switch_model_route))
        .route("/session/:id/model", post(handle_switch_model_route))
        .route("/api/session/:id/todo", get(handle_todo))
        .route("/session/:id/todo", get(handle_todo))
        .route("/api/session/:id/diff", get(handle_diff))
        .route("/session/:id/diff", get(handle_diff))
        .route("/api/session/:id/children", get(handle_children))
        .route("/session/:id/children", get(handle_children))
        .route("/api/session/:id/fork", post(handle_fork))
        .route("/session/:id/fork", post(handle_fork))
        .route("/api/session/:id/revert", post(handle_revert))
        .route("/session/:id/revert", post(handle_revert))
        .route("/api/session/:id/unrevert", post(handle_unrevert))
        .route("/session/:id/unrevert", post(handle_unrevert))
        .route(
            "/api/session/:id/message/:message_id",
            delete(handle_delete_message),
        )
        .route(
            "/session/:id/message/:message_id",
            delete(handle_delete_message),
        )
        .route("/api/session/:id/canvases", get(handle_session_canvases))
        .route("/session/:id/canvases", get(handle_session_canvases))
        .route(
            "/api/session/:id/normalize-event",
            post(event_normalizer::handle_normalize_session_event),
        )
        .route(
            "/session/:id/normalize-event",
            post(event_normalizer::handle_normalize_session_event),
        )
        .route(
            "/api/session/:id/summarize",
            post(handle_summarize_route),
        )
        .route(
            "/session/:id/summarize",
            post(handle_summarize_route),
        )
        .route("/api/command", get(handle_command_list))
        .route("/command", get(handle_command_list))
        .route("/api/session/:id/context-usage", get(stats::handle_context_usage))
        .route("/session/:id/context-usage", get(stats::handle_context_usage))
        .route(
            "/api/session/:id/inbox",
            get(handle_inbox_list).post(handle_inbox_enqueue),
        )
        .route(
            "/session/:id/inbox",
            get(handle_inbox_list).post(handle_inbox_enqueue),
        )
}

async fn handle_inbox_list(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let items_opt = state.with_store(|store| {
        store.sessions.get(&id).map(|s| {
            let mut items = s
                .get("inbox")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            items.sort_by_key(|it| {
                it.get("enqueuedSeq")
                    .or_else(|| it.get("enqueued_seq"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0)
            });
            items
        })
    });
    match items_opt {
        Some(items) => Json(json!({ "data": items })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Session not found: {}", id) })),
        )
            .into_response(),
    }
}

async fn handle_inbox_enqueue(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let text = body
        .get("text")
        .or_else(|| body.pointer("/prompt/text"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Inbox text is required" })),
        )
            .into_response();
    }
    let delivery = body
        .get("delivery")
        .and_then(|v| v.as_str())
        .unwrap_or("queue")
        .to_ascii_lowercase();
    let delivery = if delivery == "steer" { "steer" } else { "queue" };

    let created = state.with_store(|store| {
        let Some(sess) = store.sessions.get_mut(&id) else {
            return None;
        };
        let next_seq = sess
            .get("nextInboxSeq")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            + 1;
        sess["nextInboxSeq"] = json!(next_seq);
        let item = json!({
            "id": gen_id("ibx"),
            "enqueuedSeq": next_seq,
            "enqueued_seq": next_seq,
            "text": text,
            "delivery": delivery,
            "createdMs": now_ms()
        });
        let arr = sess
            .as_object_mut()
            .and_then(|o| o.entry("inbox").or_insert_with(|| json!([])).as_array_mut());
        if let Some(list) = arr {
            list.push(item.clone());
        }
        state.save_store(store);
        Some(item)
    });

    match created {
        Some(item) => Json(json!({ "data": item })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Session not found: {}", id) })),
        )
            .into_response(),
    }
}

async fn handle_command_list(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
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
    let list = match rt {
        Some(Extension(r)) => {
            command::list_commands_with_mcp(r.llm.tools(), &ws).await
        }
        None => command::list_commands_for_workspace(&ws),
    };
    Json(list).into_response()
}

async fn handle_prompt_route(
    Extension(llm): Extension<Arc<LlmRuntime>>,
    axum_path: AxumPath<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    prompt::handle_prompt(&llm, axum_path, q, headers, body).await
}

async fn handle_switch_model_route(
    Extension(llm): Extension<Arc<LlmRuntime>>,
    axum_path: AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    model::handle_switch_model_with(&llm, axum_path, Json(body)).await
}

async fn handle_abort_route(
    Extension(llm): Extension<Arc<LlmRuntime>>,
    axum_path: AxumPath<String>,
) -> Response {
    model::handle_abort_with(&llm, axum_path).await
}

async fn handle_summarize_route(
    Extension(llm): Extension<Arc<LlmRuntime>>,
    axum_path: AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    summary::handle_summarize(&llm, axum_path, Json(body)).await
}

fn resolve_dir(
    q: &HashMap<String, String>,
    headers: &HeaderMap,
) -> Result<PathBuf, crate::desktop::WorkspaceNotSet> {
    if let Some(d) = q.get("directory").or_else(|| q.get("workspacePath")) {
        if !d.trim().is_empty() {
            return Ok(PathBuf::from(normalize_workspace_path(&urlencoding_decode(d))));
        }
    }
    if let Some(h) = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
    {
        if !h.trim().is_empty() {
            return Ok(PathBuf::from(normalize_workspace_path(&urlencoding_decode(h))));
        }
    }
    crate::desktop::require_workspace_root()
}

async fn handle_todo(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let todos = state.with_store(|store| {
        let mut latest = Vec::new();
        if let Some(msgs) = store.messages.get(&id) {
            for msg in msgs.iter().rev() {
                let parts = msg
                    .get("parts")
                    .or_else(|| msg.get("content"))
                    .and_then(|v| v.as_array());
                if let Some(arr) = parts {
                    for part in arr.iter().rev() {
                        let name = part.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        if name == "todowrite" || name == "todo" {
                            if let Some(items) = part
                                .pointer("/state/structured/todos")
                                .or_else(|| part.pointer("/state/input/todos"))
                                .and_then(|v| v.as_array())
                            {
                                latest = items.clone();
                                return latest;
                            }
                        }
                    }
                }
            }
        }
        latest
    });
    Json(Value::Array(todos)).into_response()
}

async fn handle_diff(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let dir = state
        .with_store(|store| {
            store
                .sessions
                .get(&id)
                .and_then(|s| s.get("directory"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| resolve_dir(&q, &headers).ok());
    let Some(dir) = dir else {
        return Json(json!({
            "data": [],
            "items": [],
            "status": "workspace_not_set"
        }))
        .into_response();
    };
    let report = crate::files::compute_workspace_diffs(&dir);
    Json(json!({
        "data": report.items,
        "items": report.items,
        "truncated": report.truncated,
        "skipped_large": report.skipped_large,
        "skipped_over_cap": report.skipped_over_cap,
        "scanned_files": report.scanned_files,
        "reason": report.reason
    }))
    .into_response()
}

async fn handle_children(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let children = state.with_store(|store| {
        let mut items: Vec<Value> = store
            .sessions
            .values()
            .filter(|s| s.get("parentID").and_then(|v| v.as_str()) == Some(id.as_str()))
            .cloned()
            .collect();
        items.sort_by(|a, b| {
            let ta = a.pointer("/time/updated").and_then(|v| v.as_u64()).unwrap_or(0);
            let tb = b.pointer("/time/updated").and_then(|v| v.as_u64()).unwrap_or(0);
            tb.cmp(&ta)
        });
        items
    });
    Json(Value::Array(children)).into_response()
}

async fn handle_fork(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
    body: Option<Json<Value>>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let message_id = body
        .as_ref()
        .and_then(|b| b.get("messageID"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let forked = state.with_store(|store| {
        let Some(orig) = store.sessions.get(&id).cloned() else {
            return None;
        };
        let new_id = gen_id("ses");
        let now = now_ms();
        let orig_title = orig.get("title").and_then(|v| v.as_str()).unwrap_or("New Chat");
        let mut new_sess = orig.clone();
        new_sess["id"] = json!(new_id);
        new_sess["parentID"] = json!(id);
        new_sess["title"] = json!(format!("{} (fork)", orig_title));
        new_sess["time"] = json!({ "created": now, "updated": now });

        let orig_msgs = store.messages.get(&id).cloned().unwrap_or_default();
        let mut forked_msgs = Vec::new();
        for m in orig_msgs {
            let m_id = m.pointer("/info/id").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(ref stop_id) = message_id {
                if m_id == stop_id {
                    break;
                }
            }
            let mut cloned_m = m;
            if let Some(info) = cloned_m.get_mut("info").and_then(|v| v.as_object_mut()) {
                info.insert("sessionID".to_string(), json!(new_id));
            }
            forked_msgs.push(cloned_m);
        }

        store.sessions.insert(new_id.clone(), new_sess.clone());
        store.messages.insert(new_id, forked_msgs);
        state.save_store(store);
        Some(new_sess)
    });

    match forked {
        Some(sess) => Json(sess).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "Session not found" }))).into_response(),
    }
}

async fn handle_revert(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let message_id = body
        .get("messageID")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if message_id.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "messageID is required" }))).into_response();
    }

    let updated = state.with_store(|store| {
        let Some(sess) = store.sessions.get(&id).cloned() else {
            return None;
        };
        let msgs = store.messages.get(&id).cloned().unwrap_or_default();
        let split_idx = msgs
            .iter()
            .position(|m| m.pointer("/info/id").and_then(|v| v.as_str()) == Some(&message_id));

        if let Some(idx) = split_idx {
            let kept = msgs[..idx].to_vec();
            let removed = msgs[idx..].to_vec();
            let mut new_sess = sess;
            new_sess["revert"] = json!({
                "messageID": message_id,
                "messages": removed
            });
            new_sess["time"]["updated"] = json!(now_ms());
            store.messages.insert(id.clone(), kept);
            store.sessions.insert(id.clone(), new_sess.clone());
            state.save_store(store);
            Some(new_sess)
        } else {
            Some(sess)
        }
    });

    match updated {
        Some(sess) => Json(sess).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "Session not found" }))).into_response(),
    }
}

async fn handle_unrevert(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let updated = state.with_store(|store| {
        let Some(mut sess) = store.sessions.get(&id).cloned() else {
            return None;
        };
        if let Some(removed) = sess.pointer("/revert/messages").and_then(|v| v.as_array()).cloned() {
            let msgs = store.messages.entry(id.clone()).or_default();
            msgs.extend(removed);
        }
        if let Some(obj) = sess.as_object_mut() {
            obj.remove("revert");
        }
        sess["time"]["updated"] = json!(now_ms());
        store.sessions.insert(id.clone(), sess.clone());
        state.save_store(store);
        Some(sess)
    });

    match updated {
        Some(sess) => Json(sess).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "Session not found" }))).into_response(),
    }
}

async fn handle_delete_message(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath((id, message_id)): AxumPath<(String, String)>,
) -> Response {
    if message_id.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "message_id is required" })),
        )
            .into_response();
    }
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let updated = state.with_store(|store| {
        let msgs = store.messages.get_mut(&id)?;
        let before = msgs.len();
        msgs.retain(|m| m.pointer("/info/id").and_then(|v| v.as_str()) != Some(&message_id));
        if msgs.len() == before {
            return None;
        }
        let sess = store.sessions.get_mut(&id)?;
        sess["time"]["updated"] = json!(now_ms());
        let cloned = sess.clone();
        state.save_store(store);
        Some(cloned)
    });
    match updated {
        Some(sess) => {
            let dir = sess
                .get("directory")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let payload = json!({
                "sessionID": id,
                "messageID": message_id,
            });
            match rt {
                Some(Extension(ref r)) => r.events.emit(dir, "session.message.deleted", payload),
                None => emit_event(dir, "session.message.deleted", payload),
            }
            Json(sess).into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Message not found" })),
        )
            .into_response(),
    }
}

async fn handle_list(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let filter_dir = q
        .get("directory")
        .map(|d| normalize_workspace_path(&urlencoding_decode(d)).to_lowercase())
        .or_else(|| {
            headers
                .get("x-arunika-directory")
                .or_else(|| headers.get("x-opencode-directory"))
                .and_then(|v| v.to_str().ok())
                .filter(|s| !s.trim().is_empty())
                .map(|d| normalize_workspace_path(&urlencoding_decode(d)).to_lowercase())
        });

    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(200)
        .clamp(1, 500);

    let list = state.with_store(|store| {
        let mut items: Vec<Value> = store
            .sessions
            .values()
            .filter(|s| {
                if let Some(ref fd) = filter_dir {
                    let s_dir = s
                        .pointer("/location/directory")
                        .or_else(|| s.get("directory"))
                        .and_then(|v| v.as_str())
                        .map(|d| normalize_workspace_path(d).to_lowercase())
                        .unwrap_or_default();
                    s_dir == *fd
                } else {
                    true
                }
            })
            .map(|s| {
                let mut obj = s.clone();
                let sid = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let (msg_count, short_preview) =
                    stats::compute_session_stats(store.messages.get(sid));
                obj["messageCount"] = json!(msg_count);
                obj["lastMessagePreview"] = Value::String(short_preview);
                obj
            })
            .collect();
        items.sort_by(|a, b| {
            let ta = a
                .pointer("/time/updated")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let tb = b
                .pointer("/time/updated")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            tb.cmp(&ta)
        });
        if items.len() > limit {
            items.truncate(limit);
        }
        items
    });

    Json(json!({ "data": list, "cursor": {} })).into_response()
}

async fn handle_create(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body_bytes: axum::body::Bytes,
) -> Response {
    let body: Value = serde_json::from_slice(&body_bytes).unwrap_or_else(|_| json!({}));
    let dir = body
        .pointer("/location/directory")
        .or_else(|| body.get("directory"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(normalize_workspace_path)
        .or_else(|| {
            resolve_dir(&q, &headers)
                .ok()
                .map(|p| p.to_string_lossy().to_string())
        })
        .unwrap_or_default();

    let id = gen_id("ses");
    let now = now_ms();
    let default_model = match rt {
        Some(Extension(ref r)) => r.llm.default_model_ref(),
        None => crate::EngineRuntime::shared().llm.default_model_ref(),
    };
    let model = body
        .get("model")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or(default_model);
    let agent = body
        .get("agent")
        .and_then(|v| v.as_str())
        .unwrap_or("default");
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("New Session");

    let session = json!({
        "id": id,
        "projectID": "proj_default",
        "agent": agent,
        "model": model,
        "cost": 0,
        "tokens": {
            "input": 0,
            "output": 0,
            "reasoning": 0,
            "cache": { "read": 0, "write": 0 }
        },
        "time": {
            "created": now,
            "updated": now
        },
        "title": title,
        "directory": dir,
        "location": {
            "directory": dir
        }
    });

    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    state.with_store(|store| {
        store.sessions.insert(id.clone(), session.clone());
        store.messages.entry(id.clone()).or_default();
        state.save_store(store);
    });

    if let Some(perms) = body.get("permissions").and_then(|v| v.as_array()) {
        let mut session_rules = Vec::new();
        for p in perms {
            let perm = p
                .get("action")
                .or_else(|| p.get("permission"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let pattern = p
                .get("resource")
                .or_else(|| p.get("pattern"))
                .and_then(|v| v.as_str())
                .unwrap_or("*");
            let action = p
                .get("effect")
                .and_then(|v| v.as_str())
                .unwrap_or("allow");
            if !perm.is_empty() {
                session_rules.push(crate::permission::PermissionRule {
                    permission: perm.to_string(),
                    pattern: pattern.to_string(),
                    action: action.to_string(),
                });
            }
        }
        if !session_rules.is_empty() {
            match rt {
                Some(Extension(ref r)) => r.permissions.grant_session_rules(&id, session_rules),
                None => crate::permission::EnginePermissionState::shared()
                    .grant_session_rules(&id, session_rules),
            }
        }
    }

    match rt {
        Some(Extension(ref r)) => r
            .events
            .emit(&dir, "session.created", json!({ "session": session })),
        None => emit_event(&dir, "session.created", json!({ "session": session })),
    }
    Json(json!({ "data": session })).into_response()
}

async fn handle_active(rt: Option<Extension<Arc<crate::EngineRuntime>>>) -> Response {
    let mut data = serde_json::Map::new();
    let ids = match rt {
        Some(Extension(r)) => r.session_state.active_run_ids(),
        None => crate::session::session::active_run_ids(),
    };
    for sid in ids {
        data.insert(sid, json!({ "type": "running" }));
    }
    Json(json!({ "data": data })).into_response()
}

async fn handle_get(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let found = state.with_store(|store| store.sessions.get(&id).cloned());
    if let Some(s) = found {
        Json(json!({ "data": s })).into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("Session not found: {}", id) })),
        )
            .into_response()
    }
}

async fn handle_patch(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let updated = state.with_store(|store| {
        if let Some(s) = store.sessions.get_mut(&id) {
            if let Some(t) = body.get("title").and_then(|v| v.as_str()) {
                s["title"] = Value::String(t.to_string());
            }
            s["time"]["updated"] = json!(now_ms());
            let cloned = s.clone();
            state.save_store(store);
            Some(cloned)
        } else {
            None
        }
    });
    if let Some(s) = updated {
        if let Some(t) = body.get("title").and_then(|v| v.as_str()) {
            let dir = s
                .get("directory")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let payload = json!({
                "sessionID": id,
                "title": t,
                "session": s,
            });
            match rt {
                Some(Extension(ref r)) => r.events.emit(dir, "session.updated", payload),
                None => emit_event(dir, "session.updated", payload),
            }
        }
        Json(json!({ "data": s })).into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        )
            .into_response()
    }
}

async fn handle_delete(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match rt {
        Some(Extension(ref r)) => {
            r.permissions.clear_session_rules(&id);
            r.session_state.with_store(|store| {
                store.sessions.remove(&id);
                store.messages.remove(&id);
                r.session_state.save_store(store);
            });
        }
        None => {
            crate::permission::clear_session_rules(&id);
            let state = EngineSessionState::shared();
            state.with_store(|store| {
                store.sessions.remove(&id);
                store.messages.remove(&id);
                state.save_store(store);
            });
        }
    }
    Json(json!({ "data": { "ok": true } })).into_response()
}

async fn handle_messages(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let mut msgs = state.with_store(|store| store.messages.get(&id).cloned().unwrap_or_default());
    let order = q.get("order").map(|s| s.as_str()).unwrap_or("desc");
    if order == "desc" {
        msgs.reverse();
    }
    let offset = q
        .get("cursor")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(200)
        .clamp(1, 500);

    let format = q.get("format").map(|s| s.as_str()).unwrap_or("");
    let (slice, total): (Vec<Value>, usize) = if format == "ui" {
        let mapped = ui_mapper::map_messages_for_ui(&msgs);
        let mapped_len = mapped.len();
        let sl = if offset < mapped_len {
            let end = (offset + limit).min(mapped_len);
            mapped[offset..end].to_vec()
        } else {
            Vec::new()
        };
        (sl, mapped_len)
    } else {
        let msgs_len = msgs.len();
        let sl = if offset < msgs_len {
            let end = (offset + limit).min(msgs_len);
            msgs[offset..end].to_vec()
        } else {
            Vec::new()
        };
        (sl, msgs_len)
    };

    let next_cursor = if !slice.is_empty() && offset + slice.len() < total {
        Some((offset + slice.len()).to_string())
    } else {
        None
    };

    Json(json!({
        "data": slice,
        "total": total,
        "cursor": { "next": next_cursor }
    }))
    .into_response()
}

async fn handle_session_canvases(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => EngineSessionState::shared(),
    };
    let (latest, recent) = state.with_store(|store| {
        let msgs = store.messages.get(&id);
        if let Some(m) = msgs {
            canvas_extractor::extract_session_canvases(m)
        } else {
            (None, Vec::new())
        }
    });

    Json(json!({
        "ok": true,
        "latestCanvasText": latest,
        "recentCanvases": recent
    }))
    .into_response()
}
