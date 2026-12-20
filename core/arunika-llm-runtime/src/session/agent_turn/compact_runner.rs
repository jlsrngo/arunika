use super::telemetry::send_abortable;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};
use serde_json::{json, Value};

pub(super) fn model_context_limits(cfg: &Value, provider_id: &str, model_id: &str) -> (usize, usize) {
    let lim = cfg
        .pointer(&format!("/provider/{}/models/{}/limit", provider_id, model_id))
        .or_else(|| cfg.pointer(&format!("/providers/{}/models/{}/limit", provider_id, model_id)));
    let ctx = lim
        .and_then(|v| v.get("context"))
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .filter(|&n| n > 0)
        .unwrap_or(crate::session::compaction::DEFAULT_CONTEXT_WINDOW);
    let out = lim
        .and_then(|v| v.get("output"))
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .filter(|&n| n > 0)
        .unwrap_or(16_000);
    (ctx, out)
}

pub(super) async fn run_compaction_llm_call(
    rt: &LlmRuntime,
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    model_id: &str,
    session_id: &str,
    workspace_dir: &str,
    source_messages: &[Value],
    emit_events: bool,
) -> Result<String, String> {
    use futures_util::StreamExt;

    if emit_events {
        rt.with_store(|store| {
            if let Some(s) = store.sessions.get_mut(session_id) {
                s["inflightCompaction"] = json!(true);
            }
            rt.save_store(store);
        });
        rt.emit_event(
            workspace_dir,
            "session.compaction.started",
            json!({ "sessionID": session_id }),
        );
    }

    let mut last_err = String::from("Compaction failed");
    let compaction_prompt = crate::session::agent::resolve_agent(workspace_dir, "compaction").prompt;
    for shrink in 0..4usize {
        let mut msgs = crate::session::compaction::build_compaction_llm_messages(
            source_messages,
            shrink,
            crate::session::compaction::COMPACTION_CLIP_CHARS,
        );
        if let Some(prompt) = compaction_prompt.as_deref() {
            msgs.insert(0, json!({ "role": "system", "content": prompt }));
        }
        let req_body = json!({
            "model": model_id,
            "messages": msgs,
            "stream": true
        });
        let req_builder = client
            .post(format!("{}/chat/completions", base_url))
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {}", api_key))
            .json(&req_body);

        let resp = if emit_events {
            match send_abortable(rt, session_id, req_builder).await {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => {
                    last_err = e.to_string();
                    break;
                }
                Err(()) => {
                    last_err = "Aborted".to_string();
                    break;
                }
            }
        } else {
            match req_builder.send().await {
                Ok(r) => r,
                Err(e) => {
                    last_err = e.to_string();
                    break;
                }
            }
        };

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let err_txt = resp.text().await.unwrap_or_default();
            last_err = err_txt.clone();
            if status == 400 && crate::session::compaction::is_context_overflow_error(&err_txt) {
                continue;
            }
            break;
        }

        let is_sse = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|ct| ct.to_lowercase().contains("text/event-stream"))
            .unwrap_or(false);

        let mut summary = String::new();
        if !is_sse {
            let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));
            summary = data
                .pointer("/choices/0/message/content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if emit_events && !summary.is_empty() {
                rt.emit_event(
                    workspace_dir,
                    "session.compaction.delta",
                    json!({ "sessionID": session_id, "text": summary }),
                );
            }
        } else {
            let mut buffer = String::new();
            let mut stream = resp.bytes_stream();
            while let Some(chunk_res) = stream.next().await {
                if !rt.is_active_run(session_id) {
                    break;
                }
                let Ok(bytes) = chunk_res else {
                    break;
                };
                buffer.push_str(&String::from_utf8_lossy(&bytes));
                while let Some(nl) = buffer.find('\n') {
                    let line = buffer[..nl].trim().to_string();
                    buffer.drain(..=nl);
                    if line.is_empty() || !line.starts_with("data:") {
                        continue;
                    }
                    let payload = line.trim_start_matches("data:").trim();
                    if payload == "[DONE]" {
                        continue;
                    }
                    if let Ok(ev) = serde_json::from_str::<Value>(payload) {
                        if let Some(c) = ev
                            .pointer("/choices/0/delta/content")
                            .and_then(|v| v.as_str())
                        {
                            if !c.is_empty() {
                                summary.push_str(c);
                                if emit_events {
                                    rt.emit_event(
                                        workspace_dir,
                                        "session.compaction.delta",
                                        json!({ "sessionID": session_id, "text": c }),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        if summary.trim().is_empty() {
            summary = "Session history compacted.".to_string();
        } else {
            let _ = crate::arunika::memory::flush_summary_to_daily_log(workspace_dir, session_id, &summary);
            let _ = crate::arunika::memory::maybe_auto_compact_workspace_memory(workspace_dir);
        }

        if emit_events {
            rt.with_store(|store| {
                if let Some(s) = store.sessions.get_mut(session_id) {
                    s["lastInputTokens"] = json!(0);
                    s["inflightCompaction"] = json!(false);
                }
                let msgs = store.messages.entry(session_id.to_string()).or_default();
                for m in msgs.iter_mut() {
                    m["compacted"] = json!(true);
                }
                msgs.push(json!({
                    "id": gen_id("msg"),
                    "type": "assistant",
                    "role": "assistant",
                    "compacted": true,
                    "summary": true,
                    "text": summary,
                    "content": [{ "type": "text", "text": summary }],
                    "time": { "created": now_ms(), "completed": now_ms() }
                }));
                rt.save_store(store);
            });
            rt.emit_event(
                workspace_dir,
                "session.compacted",
                json!({
                    "sessionID": session_id,
                    "originalTurns": source_messages.len(),
                    "compactedTurns": 1
                }),
            );
        }
        return Ok(summary);
    }

    if emit_events {
        rt.with_store(|store| {
            if let Some(s) = store.sessions.get_mut(session_id) {
                s["inflightCompaction"] = json!(false);
            }
            rt.save_store(store);
        });
        rt.emit_event(
            workspace_dir,
            "session.compaction.failed",
            json!({
                "sessionID": session_id,
                "error": { "type": "compaction", "message": last_err }
            }),
        );
    }
    Err(last_err)
}
