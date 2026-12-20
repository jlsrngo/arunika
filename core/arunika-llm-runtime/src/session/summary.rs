
use axum::{
    extract::Path as AxumPath,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

use crate::provider::config::read_arunika_config;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};

fn non_empty_model_field(val: Option<&Value>, skip: &[&str]) -> Option<String> {
    val.and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !skip.iter().any(|k| s.eq_ignore_ascii_case(k)))
        .map(|s| s.to_string())
}

fn resolve_summary_model(
    body: &Value,
    session: Option<&Value>,
    cfg: &Value,
) -> Result<(String, String), String> {
    let body_pid = non_empty_model_field(
        body.get("providerID")
            .or_else(|| body.get("provider_id"))
            .or_else(|| body.pointer("/model/providerID")),
        &["default"],
    );
    let body_mid = non_empty_model_field(
        body.get("modelID")
            .or_else(|| body.get("model_id"))
            .or_else(|| body.pointer("/model/id")),
        &["auto"],
    );
    if let (Some(pid), Some(mid)) = (body_pid, body_mid) {
        return Ok((pid, mid));
    }

    if let Some(sess) = session {
        let sess_pid = non_empty_model_field(
            sess.pointer("/model/providerID")
                .or_else(|| sess.pointer("/model/provider_id")),
            &["default"],
        );
        let sess_mid = non_empty_model_field(
            sess.pointer("/model/id")
                .or_else(|| sess.pointer("/model/modelID")),
            &["auto"],
        );
        if let (Some(pid), Some(mid)) = (sess_pid, sess_mid) {
            return Ok((pid, mid));
        }
    }

    if let Some(cfg_model) = cfg.get("model") {
        if let Some(s) = cfg_model.as_str() {
            let trimmed = s.trim();
            if let Some((pid, mid)) = trimmed.split_once('/') {
                let p = pid.trim();
                let m = mid.trim();
                if !p.is_empty() && !m.is_empty() && !m.eq_ignore_ascii_case("auto") {
                    return Ok((p.to_string(), m.to_string()));
                }
            }
        } else {
            let cfg_pid = non_empty_model_field(
                cfg_model
                    .get("providerID")
                    .or_else(|| cfg_model.get("provider_id")),
                &["default"],
            );
            let cfg_mid = non_empty_model_field(
                cfg_model.get("id").or_else(|| cfg_model.get("modelID")),
                &["auto"],
            );
            if let (Some(pid), Some(mid)) = (cfg_pid, cfg_mid) {
                return Ok((pid, mid));
            }
        }
    }

    Err("No active model configured for session compaction.".to_string())
}

pub async fn handle_summarize(
    rt: &LlmRuntime,
    AxumPath(sid): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let (messages, session_opt, directory) = rt.with_store(|s| {
        let msgs = s.messages.get(&sid).cloned().unwrap_or_default();
        let sess = s.sessions.get(&sid).cloned();
        let dir = sess
            .as_ref()
            .and_then(|v| v.get("directory").or_else(|| v.get("workspacePath")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        (msgs, sess, dir)
    });
    if messages.is_empty() {
        return Json(json!({
            "ok": true,
            "message": "No messages in session to summarize",
            "summary": "No conversation history available to summarize."
        }))
        .into_response();
    }

    let mut history_text = String::new();
    for msg in &messages {
        let role = msg.get("role").and_then(|v| v.as_str()).unwrap_or("user");
        let text = msg
            .get("text")
            .or_else(|| msg.get("content"))
            .and_then(|v| {
                if let Some(s) = v.as_str() {
                    Some(s.to_string())
                } else if let Some(arr) = v.as_array() {
                    let mut parts = Vec::new();
                    for part in arr {
                        if let Some(t) = part.get("text").and_then(|t| t.as_str()) {
                            parts.push(t);
                        }
                    }
                    Some(parts.join(" "))
                } else {
                    None
                }
            })
            .unwrap_or_default();

        if !text.trim().is_empty() {
            history_text.push_str(&format!("{}: {}\n\n", role.to_uppercase(), text.trim()));
        }
    }

    let cfg = read_arunika_config();
    let (provider_id, model_id) = match resolve_summary_model(&body, session_opt.as_ref(), &cfg) {
        Ok(pair) => pair,
        Err(err) => {
            return Json(json!({
                "ok": false,
                "compacted": false,
                "error": err
            }))
            .into_response();
        }
    };

    let is_local_bridge = provider_id == "antigravity" || provider_id == "local-cli";
    let mut base_url = cfg
        .pointer(&format!("/provider/{}/options/baseURL", provider_id))
        .or_else(|| cfg.pointer(&format!("/provider/{}/api/url", provider_id)))
        .or_else(|| cfg.pointer(&format!("/provider/{}/api", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/options/baseURL", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/api/url", provider_id)))
        .and_then(|v| v.as_str())
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or_else(crate::bridge::get_bridge_base_url);

    if is_local_bridge || base_url.contains("/v1") && base_url.contains("127.0.0.1") {
        let active_port = crate::bridge::ensure_bridge_running().await;
        base_url = format!("http://127.0.0.1:{}/v1", active_port);
    }

    let api_key = cfg
        .pointer(&format!("/provider/{}/options/apiKey", provider_id))
        .or_else(|| cfg.pointer(&format!("/provider/{}/request/body/apiKey", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/options/apiKey", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/request/body/apiKey", provider_id)))
        .and_then(|v| v.as_str())
        .unwrap_or("local-cli-bridge");

    let agent_prompt = crate::session::agent::resolve_agent(&directory, "summary")
        .prompt
        .unwrap_or_else(|| include_str!("prompt/summary.txt").to_string());
    let system_prompt = format!(
        "{}\n\nFormat your summary clearly in 2-4 bullet points highlighting the documents affected, calculations made, and current status. Use the same language as the conversation.",
        agent_prompt
    );

    let client = crate::bridge::shared_http_client();

    let req_body = json!({
        "model": model_id,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": format!("Here is the conversation history to summarize:\n\n{}", history_text) }
        ],
        "temperature": 0.2
    });

    let resp = client
        .post(format!("{}/chat/completions", base_url))
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", api_key))
        .json(&req_body)
        .send()
        .await;

    let summary_text = match resp {
        Ok(r) if r.status().is_success() => {
            let data: Value = r.json().await.unwrap_or_default();
            let txt = data
                .pointer("/choices/0/message/content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if txt.is_empty() {
                return Json(json!({
                    "ok": false,
                    "compacted": false,
                    "error": "Model returned an empty compaction summary."
                }))
                .into_response();
            }
            txt
        }
        Ok(r) => {
            let status = r.status();
            let err_txt = r.text().await.unwrap_or_default();
            return Json(json!({
                "ok": false,
                "compacted": false,
                "error": format!("Compaction LLM error ({}): {}", status, err_txt.trim())
            }))
            .into_response();
        }
        Err(e) => {
            return Json(json!({
                "ok": false,
                "compacted": false,
                "error": format!("Compaction request failed: {}", e)
            }))
            .into_response();
        }
    };

    let flushed_notes = crate::arunika::memory::flush_summary_to_daily_log(&directory, &sid, &summary_text);
    let _ = crate::arunika::memory::maybe_auto_compact_workspace_memory(&directory);

    let summary_msg_id = gen_id("msg");
    let now = now_ms();
    let summary_msg = json!({
        "id": summary_msg_id,
        "sessionID": sid,
        "role": "assistant",
        "type": "compaction",
        "summary": true,
        "info": {
            "summary": true,
            "compacted": true
        },
        "text": format!("**Conversation Summary (Compacted Memory):**\n\n{}", summary_text),
        "content": [
            {
                "type": "text",
                "text": format!("**Conversation Summary (Compacted Memory):**\n\n{}", summary_text)
            }
        ],
        "time": {
            "created": now,
            "completed": now
        }
    });

    let compacted_count = rt.with_store(|s| {
        let mut count = 0;
        if let Some(list) = s.messages.get_mut(&sid) {
            let total_orig = list.len();
            if total_orig > 3 {
                let first_user = list.first().cloned();
                let last_messages: Vec<Value> = list.iter().rev().take(2).cloned().collect();
                let mut new_list = Vec::new();
                if let Some(fu) = first_user {
                    new_list.push(fu);
                }
                new_list.push(summary_msg.clone());
                for lm in last_messages.into_iter().rev() {
                    new_list.push(lm);
                }
                *list = new_list;
            } else {
                list.push(summary_msg.clone());
            }
            count = list.len();
        }
        if count > 0 {
            rt.save_store(s);
        }
        count
    });

    rt.emit_event(&directory, "session.compacted", json!({
        "sessionID": sid,
        "summary": summary_text,
        "message": summary_msg
    }));

    Json(json!({
        "ok": true,
        "summary": summary_text,
        "compacted": true,
        "flushedNotes": flushed_notes,
        "remainingMessages": compacted_count,
        "model": { "providerID": provider_id, "id": model_id }
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::resolve_summary_model;
    use serde_json::json;

    #[test]
    fn resolve_summary_model_prefers_body_then_session_then_config() {
        let body = json!({ "providerID": "codex", "modelID": "gpt-5.6-terra" });
        let sess = json!({ "model": { "providerID": "openai", "id": "gpt-4.1" } });
        let cfg = json!({ "model": "anthropic/claude-sonnet-4" });
        assert_eq!(
            resolve_summary_model(&body, Some(&sess), &cfg).unwrap(),
            ("codex".to_string(), "gpt-5.6-terra".to_string())
        );

        let empty_body = json!({});
        assert_eq!(
            resolve_summary_model(&empty_body, Some(&sess), &cfg).unwrap(),
            ("openai".to_string(), "gpt-4.1".to_string())
        );

        assert_eq!(
            resolve_summary_model(&empty_body, None, &cfg).unwrap(),
            ("anthropic".to_string(), "claude-sonnet-4".to_string())
        );

        assert_eq!(
            resolve_summary_model(
                &json!({ "providerID": "default", "modelID": "auto" }),
                Some(&sess),
                &json!({})
            )
            .unwrap(),
            ("openai".to_string(), "gpt-4.1".to_string())
        );

        assert!(resolve_summary_model(&empty_body, None, &json!({})).is_err());
    }
}
