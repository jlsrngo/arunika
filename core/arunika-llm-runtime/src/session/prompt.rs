
pub use super::agent_turn::run_agent_turn;
pub use super::model::{default_model_ref_with, handle_abort_with, handle_switch_model_with};
pub use super::title::{derive_session_title, is_emoji_char};

use crate::LlmRuntime;
use arunika_contracts::paths::urlencoding_decode;
use arunika_contracts::paths::{gen_id, normalize_workspace_path, now_ms};
use axum::{
    extract::Path as AxumPath,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

pub async fn handle_prompt(
    rt: &Arc<LlmRuntime>,
    AxumPath(session_id): AxumPath<String>,
    q: HashMap<String, String>,
    headers: HeaderMap,
    body: Value,
) -> Response {
    let raw_dir = q
        .get("directory")
        .map(|s| s.to_string())
        .or_else(|| {
            headers
                .get("x-arunika-directory")
                .and_then(|h| h.to_str().ok())
                .map(|s| s.to_string())
        })
        .or_else(|| {
            body.get("directory")
                .or_else(|| body.pointer("/location/directory"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_default();
    let mut workspace_dir = normalize_workspace_path(&urlencoding_decode(&raw_dir));

    let mut prompt_text = body
        .get("prompt")
        .and_then(|p| p.get("text").or(Some(p)))
        .and_then(|v| v.as_str())
        .or_else(|| body.get("text").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();

    let files_val = body
        .get("prompt")
        .and_then(|p| p.get("files"))
        .or_else(|| body.get("files"))
        .cloned();

    let requested_agent = body
        .get("agent")
        .or_else(|| body.pointer("/prompt/agent"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let delivery_override = body
        .get("delivery")
        .or_else(|| body.pointer("/prompt/delivery"))
        .and_then(|v| v.as_str());

    let session_val = rt.with_store(|store| store.sessions.get(&session_id).cloned());
    let Some(session) = session_val else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        )
            .into_response();
    };

    if workspace_dir.is_empty() {
        if let Some(s_dir) = session
            .get("directory")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                session
                    .pointer("/location/directory")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
            })
        {
            workspace_dir = normalize_workspace_path(s_dir);
        }
    }

    let mut cmd_agent: Option<String> = None;
    if let Some((cmd_info, expanded_prompt)) = super::command::resolve_slash_command_async(
        rt.tools(),
        &workspace_dir,
        &prompt_text,
    )
    .await
    {
        prompt_text = expanded_prompt;
        cmd_agent = cmd_info.agent.clone();
        rt.emit_event(
            &workspace_dir,
            "command.executed",
            json!({
                "sessionID": session_id,
                "name": cmd_info.name,
                "source": cmd_info.source
            }),
        );
    }

    let agent_name = super::agent::resolve_agent(
        &workspace_dir,
        requested_agent
            .as_deref()
            .or(cmd_agent.as_deref())
            .or_else(|| session.get("agent").and_then(|v| v.as_str()))
            .unwrap_or("build"),
    )
    .name;

    let model_val = session.get("model").cloned().unwrap_or_else(|| default_model_ref_with(rt));
    let provider_id = model_val
        .get("providerID")
        .and_then(|v| v.as_str())
        .unwrap_or("local-cli")
        .to_string();
    let model_id = model_val
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("kiro/auto")
        .to_string();

    let user_msg_id = gen_id("msg");
    let chat_msg_out = rt
        .tools()
        .run_plugin_hook(
            &workspace_dir,
            "chat.message",
            json!({
                "sessionID": session_id,
                "agent": agent_name,
                "model": { "providerID": provider_id, "modelID": model_id },
                "messageID": user_msg_id
            }),
            json!({ "text": prompt_text }),
        )
        .await;
    if let Some(new_text) = chat_msg_out.get("text").and_then(|v| v.as_str()) {
        prompt_text = new_text.to_string();
    }
    let created_ms = now_ms();
    let mut user_msg = json!({
        "id": user_msg_id,
        "type": "user",
        "role": "user",
        "agent": agent_name,
        "model": {
            "providerID": provider_id,
            "id": model_id
        },
        "text": prompt_text,
        "content": [{ "type": "text", "text": prompt_text }],
        "time": { "created": created_ms }
    });
    if let Some(ref f) = files_val {
        user_msg["files"] = sanitize_files_for_store(f);
    }

    let mut updated_title: Option<String> = None;
    let history = rt.with_store(|store| {
        if let Some(sess) = store.sessions.get_mut(&session_id) {
            let current_title = sess.get("title").and_then(|v| v.as_str()).unwrap_or("");
            if current_title.is_empty()
                || current_title.eq_ignore_ascii_case("New Session")
                || current_title.eq_ignore_ascii_case("Chat")
                || current_title.starts_with("New session -")
                || current_title.starts_with("New Session -")
            {
                let auto_title = derive_session_title(&prompt_text);
                if auto_title != "New Session" {
                    sess["title"] = json!(&auto_title);
                    sess["time"]["updated"] = json!(created_ms);
                    updated_title = Some(auto_title);
                }
            }
        }
        let msgs = store.messages.entry(session_id.clone()).or_default();
        let hist = msgs.clone();
        msgs.push(user_msg.clone());
        rt.save_store(store);
        hist
    });

    if let Some(ref title) = updated_title {
        rt.emit_event(
            &workspace_dir,
            "session.updated",
            json!({
                "sessionID": session_id,
                "title": title
            }),
        );
    }

    if let Some(fallback_title) = updated_title.clone() {
        let rt_title = rt.clone();
        let sid_title = session_id.clone();
        let ws_title = workspace_dir.clone();
        let pid_title = provider_id.clone();
        let mid_title = model_id.clone();
        let prompt_title = prompt_text.clone();
        tokio::spawn(async move {
            if let Some(title) = crate::session::title::generate_title_with_agent(
                &pid_title,
                &mid_title,
                &ws_title,
                &prompt_title,
            )
            .await
            {
                if title != fallback_title {
                    let changed = rt_title.with_store(|store| {
                        let matched = if let Some(s) = store.sessions.get_mut(&sid_title) {
                            let current = s.get("title").and_then(|v| v.as_str()).unwrap_or("");
                            if current == fallback_title {
                                s["title"] = json!(&title);
                                s["time"]["updated"] = json!(now_ms());
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if matched {
                            rt_title.save_store(store);
                        }
                        matched
                    });
                    if changed {
                        rt_title.emit_event(
                            &ws_title,
                            "session.updated",
                            json!({
                                "sessionID": sid_title,
                                "title": title
                            }),
                        );
                    }
                }
            }
        });
    }

    rt.emit_event(
        &workspace_dir,
        "session.prompt.started",
        json!({
            "sessionID": session_id,
            "messageID": user_msg_id,
            "prompt": prompt_text
        }),
    );

    let sid_c = session_id.clone();
    let ws_c = workspace_dir.clone();
    let pid_c = provider_id.clone();
    let mid_c = model_id.clone();
    let ptxt_c = prompt_text.clone();

    let p_preview: String = if prompt_text.chars().count() > 60 {
        format!("{}...", prompt_text.chars().take(60).collect::<String>())
    } else {
        prompt_text.clone()
    };
    arunika_contracts::paths::log_engine(
        "chat",
        &format!("📥 User prompt [{}]: \"{}\"", session_id, p_preview),
    );
    arunika_contracts::paths::log_engine(
        "chat",
        &format!("🎯 Routing request to Model: '{}' (Provider: '{}')", model_id, provider_id),
    );

    let files_c = files_val.clone();
    let agent_c = agent_name.clone();
    if rt.is_active_run(&sid_c) {
        let policy = crate::session::agent_turn::recovery::resolve_busy_turn_policy(
            &ws_c,
            delivery_override,
        );
        if policy == "interrupt" {
            rt.abort_session(&sid_c);
            rt.emit_event(
                &ws_c,
                "session.execution.interrupted",
                json!({
                    "sessionID": sid_c,
                    "reason": "auto_interrupt"
                }),
            );
        } else {
            let item_id = crate::session::agent_turn::recovery::enqueue_inbox_item(
                rt,
                &sid_c,
                &policy,
                &ptxt_c,
                files_c.as_ref(),
            );
            rt.emit_event(
                &ws_c,
                "session.inbox.enqueued",
                json!({
                    "sessionID": sid_c,
                    "id": item_id,
                    "delivery": policy,
                    "text": ptxt_c
                }),
            );
            return (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "queued": true,
                    "delivery": policy,
                    "id": item_id,
                    "messageID": user_msg_id
                })),
            )
                .into_response();
        }
    }
    rt.set_active_run(&sid_c, true);
    let rt_spawn = rt.clone();
    tokio::spawn(async move {
        run_agent_turn(
            rt_spawn,
            &sid_c,
            &ws_c,
            &pid_c,
            &mid_c,
            &agent_c,
            &history,
            &ptxt_c,
            files_c.as_ref(),
        )
        .await;
    });

    Json(json!({
        "data": {
            "id": user_msg_id,
            "sessionID": session_id,
            "prompt": {
                "text": prompt_text,
                "files": [],
                "agents": []
            },
            "delivery": "interrupt",
            "timeCreated": created_ms
        }
    }))
    .into_response()
}

pub async fn run_session_prompt_sync(
    rt: &Arc<LlmRuntime>,
    session_id: &str,
    workspace_dir: &str,
    prompt_text: &str,
    user_tag: Option<&str>,
) -> String {
    let dir = normalize_workspace_path(workspace_dir);
    let model_ref = default_model_ref_with(rt);
    let provider_id = model_ref
        .get("providerID")
        .and_then(|v| v.as_str())
        .unwrap_or("antigravity")
        .to_string();
    let model_id = model_ref
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("gemini-3.8-flash-low")
        .to_string();

    let user_msg_id = gen_id("msg");
    let created_ms = now_ms();
    let display_prompt = if let Some(tag) = user_tag {
        format!("{}: {}", tag, prompt_text)
    } else {
        prompt_text.to_string()
    };

    let user_msg = json!({
        "id": user_msg_id,
        "type": "user",
        "role": "user",
        "agent": "build",
        "model": {
            "providerID": provider_id,
            "id": model_id
        },
        "text": display_prompt,
        "content": [{ "type": "text", "text": display_prompt }],
        "time": { "created": created_ms }
    });

    let full_prompt = prompt_text.to_string();

    let history = rt.with_store(|store| {
        if !store.sessions.contains_key(session_id) {
            let p_preview: String = if prompt_text.chars().count() > 40 {
                format!("{}...", prompt_text.chars().take(40).collect::<String>())
            } else {
                prompt_text.to_string()
            };
            let title = if let Some(tag) = user_tag {
                format!("{}: {}", tag, p_preview)
            } else {
                p_preview
            };
            store.sessions.insert(
                session_id.to_string(),
                json!({
                    "id": session_id,
                    "title": title,
                    "model": {
                        "providerID": provider_id,
                        "id": model_id
                    },
                    "time": {
                        "created": created_ms,
                        "updated": created_ms
                    }
                }),
            );
        }

        let msgs = store.messages.entry(session_id.to_string()).or_default();
        let hist = msgs.clone();
        msgs.push(user_msg);
        rt.save_store(store);
        hist
    });

    rt.emit_event(
        &dir,
        "session.prompt.started",
        json!({
            "sessionID": session_id,
            "messageID": user_msg_id,
            "prompt": full_prompt
        }),
    );

    rt.set_active_run(session_id, true);
    run_agent_turn(
        rt.clone(),
        session_id,
        &dir,
        &provider_id,
        &model_id,
        "build",
        &history,
        &full_prompt,
        None,
    )
    .await;

    rt.with_store(|store| {
        store
            .messages
            .get(session_id)
            .and_then(|msgs| msgs.last())
            .and_then(|last| last.get("content"))
            .and_then(|c| c.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find_map(|p| p.get("text").and_then(|t| t.as_str()))
            })
            .unwrap_or("Done.")
            .to_string()
    })
}

pub async fn run_direct_prompt(
    rt: &Arc<LlmRuntime>,
    workspace_dir: &str,
    prompt_text: &str,
) -> String {
    let session_id = format!("ses_tg_{}", now_ms());
    run_session_prompt_sync(rt, &session_id, workspace_dir, prompt_text, None).await
}

const MAX_INLINE_DATA_URI_BYTES: usize = 128 * 1024;

pub fn sanitize_files_for_store(files: &Value) -> Value {
    let Some(arr) = files.as_array() else {
        return files.clone();
    };
    let out: Vec<Value> = arr
        .iter()
        .map(|item| {
            let Some(obj) = item.as_object() else {
                return item.clone();
            };
            let Some(uri) = obj.get("uri").and_then(|v| v.as_str()) else {
                return item.clone();
            };
            if uri.starts_with("data:") && uri.len() > MAX_INLINE_DATA_URI_BYTES {
                let mut cleaned = obj.clone();
                cleaned.insert("uri".to_string(), Value::String(String::new()));
                cleaned.insert("inlineOmitted".to_string(), Value::Bool(true));
                cleaned.insert("omittedBytes".to_string(), json!(uri.len()));
                Value::Object(cleaned)
            } else {
                item.clone()
            }
        })
        .collect();
    Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_files_for_store_strips_oversized_data_uris() {
        let large_uri = format!("data:image/png;base64,{}", "A".repeat(5 * 1024 * 1024));
        let files = json!([
            {
                "name": "screenshot.png",
                "mime": "image/png",
                "uri": large_uri
            },
            {
                "name": "tiny.txt",
                "mime": "text/plain",
                "uri": "data:text/plain;base64,aGVsbG8="
            }
        ]);
        let sanitized = sanitize_files_for_store(&files);
        let serialized = serde_json::to_string(&sanitized).unwrap();
        assert!(serialized.len() < 1024);
        assert_eq!(sanitized[0]["name"], "screenshot.png");
        assert_eq!(sanitized[0]["mime"], "image/png");
        assert_eq!(sanitized[0]["uri"], "");
        assert_eq!(sanitized[0]["inlineOmitted"], true);
        assert_eq!(sanitized[1]["uri"], "data:text/plain;base64,aGVsbG8=");
    }
}
