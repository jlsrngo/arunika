use super::telemetry::StepUsage;
use crate::LlmRuntime;
use arunika_contracts::paths::gen_id;
use serde_json::{json, Value};

pub(super) struct SseResponseResult {
    pub(super) msg: Value,
    pub(super) rsn_part_id: Option<String>,
    pub(super) had_streamed_reasoning: bool,
    pub(super) txt_part_id: Option<String>,
    pub(super) finish_reason: Option<String>,
    pub(super) usage: StepUsage,
    pub(super) interrupted: bool,
    pub(super) stream_incomplete: bool,
}

pub(super) async fn consume_chat_completion_response(
    rt: &LlmRuntime,
    resp: reqwest::Response,
    session_id: &str,
    workspace_dir: &str,
    assistant_msg_id: &str,
) -> SseResponseResult {
    use futures_util::StreamExt;

    let is_sse = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.to_lowercase().contains("text/event-stream"))
        .unwrap_or(false);

    if !is_sse {
        let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        let msg = data
            .pointer("/choices/0/message")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let finish_reason = data
            .pointer("/choices/0/finish_reason")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let usage = data
            .get("usage")
            .map(StepUsage::from_value)
            .unwrap_or_default();
        return SseResponseResult {
            msg,
            rsn_part_id: None,
            had_streamed_reasoning: false,
            txt_part_id: None,
            finish_reason,
            usage,
            interrupted: false,
            stream_incomplete: false,
        };
    }

    let mut content_acc = String::new();
    let mut reasoning_acc = String::new();
    let mut rsn_part_id: Option<String> = None;
    let mut had_streamed_reasoning = false;
    let mut txt_part_id: Option<String> = None;
    let mut pending_text = String::new();
    let mut flush_deadline: Option<tokio::time::Instant> = None;
    let mut tool_calls_map: std::collections::BTreeMap<usize, (String, String, String, bool)> =
        std::collections::BTreeMap::new();
    let mut finish_reason: Option<String> = None;
    let mut usage = StepUsage::default();
    let mut saw_done = false;
    let mut interrupted = false;
    let mut buffer = String::new();
    let mut stream = resp.bytes_stream();

    let flush_text = |pending: &mut String,
                      txt_id: &mut Option<String>,
                      deadline: &mut Option<tokio::time::Instant>| {
        if !pending.is_empty() {
            let id = txt_id.get_or_insert_with(|| {
                let new_id = gen_id("txt");
                rt.emit_event(
                    workspace_dir,
                    "session.next.text.started",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "id": new_id
                    }),
                );
                new_id
            });
            let chunk = std::mem::take(pending);
            rt.emit_event(
                workspace_dir,
                "session.next.text.delta",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": id,
                    "delta": chunk
                }),
            );
        }
        *deadline = None;
    };

    loop {
        if !rt.is_active_run(session_id) {
            interrupted = true;
            break;
        }

        let next_bytes = match flush_deadline {
            Some(dl) => {
                tokio::select! {
                    item = stream.next() => Some(item),
                    _ = tokio::time::sleep_until(dl) => {
                        flush_text(&mut pending_text, &mut txt_part_id, &mut flush_deadline);
                        None
                    }
                    _ = tokio::time::sleep(std::time::Duration::from_millis(25)) => None,
                }
            }
            None => {
                tokio::select! {
                    item = stream.next() => Some(item),
                    _ = tokio::time::sleep(std::time::Duration::from_millis(25)) => None,
                }
            }
        };

        let Some(chunk_opt) = next_bytes else {
            continue;
        };
        let Some(chunk_res) = chunk_opt else {
            break;
        };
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
                saw_done = true;
                continue;
            }
            let Ok(ev) = serde_json::from_str::<Value>(payload) else {
                continue;
            };
            if let Some(u) = ev.get("usage").filter(|v| v.is_object()) {
                usage = StepUsage::from_value(u);
            }
            if let Some(fr) = ev.pointer("/choices/0/finish_reason").and_then(|v| v.as_str()) {
                finish_reason = Some(fr.to_string());
            }
            let Some(delta) = ev.pointer("/choices/0/delta") else {
                continue;
            };

            if let Some(rc) = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .or_else(|| delta.get("thought"))
                .and_then(|v| v.as_str())
            {
                if !rc.is_empty() {
                    flush_text(&mut pending_text, &mut txt_part_id, &mut flush_deadline);
                    let id = rsn_part_id.get_or_insert_with(|| {
                        let new_id = gen_id("rsn");
                        had_streamed_reasoning = true;
                        rt.emit_event(
                            workspace_dir,
                            "session.next.reasoning.started",
                            json!({
                                "sessionID": session_id,
                                "messageID": assistant_msg_id,
                                "id": new_id
                            }),
                        );
                        new_id
                    });
                    reasoning_acc.push_str(rc);
                    rt.emit_event(
                        workspace_dir,
                        "session.next.reasoning.delta",
                        json!({
                            "sessionID": session_id,
                            "messageID": assistant_msg_id,
                            "id": id,
                            "delta": rc
                        }),
                    );
                }
            }

            if let Some(c) = delta.get("content").and_then(|v| v.as_str()) {
                if !c.is_empty() {
                    if txt_part_id.is_none() {
                        let new_id = gen_id("txt");
                        rt.emit_event(
                            workspace_dir,
                            "session.next.text.started",
                            json!({
                                "sessionID": session_id,
                                "messageID": assistant_msg_id,
                                "id": new_id
                            }),
                        );
                        txt_part_id = Some(new_id);
                    }
                    if let Some(r_id) = rsn_part_id.take() {
                        rt.emit_event(
                            workspace_dir,
                            "session.next.reasoning.ended",
                            json!({
                                "sessionID": session_id,
                                "messageID": assistant_msg_id,
                                "id": r_id,
                                "text": reasoning_acc
                            }),
                        );
                    }
                    content_acc.push_str(c);
                    pending_text.push_str(c);
                    if flush_deadline.is_none() {
                        flush_deadline = Some(
                            tokio::time::Instant::now() + std::time::Duration::from_millis(100),
                        );
                    }
                }
            }

            if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                flush_text(&mut pending_text, &mut txt_part_id, &mut flush_deadline);
                if let Some(r_id) = rsn_part_id.take() {
                    rt.emit_event(
                        workspace_dir,
                        "session.next.reasoning.ended",
                        json!({
                            "sessionID": session_id,
                            "messageID": assistant_msg_id,
                            "id": r_id,
                            "text": reasoning_acc
                        }),
                    );
                }
                if let Some(t_id) = txt_part_id.take() {
                    rt.emit_event(
                        workspace_dir,
                        "session.next.text.ended",
                        json!({
                            "sessionID": session_id,
                            "messageID": assistant_msg_id,
                            "id": t_id,
                            "text": content_acc
                        }),
                    );
                }
                for (pos, tc) in tcs.iter().enumerate() {
                    let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(pos as u64) as usize;
                    let entry = tool_calls_map
                        .entry(idx)
                        .or_insert_with(|| (String::new(), String::new(), String::new(), false));
                    if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                        if !id.is_empty() {
                            entry.0 = id.to_string();
                        }
                    }
                    if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                        if !name.is_empty() {
                            entry.1.push_str(name);
                        }
                    }
                    if let Some(args) = tc.pointer("/function/arguments").and_then(|v| v.as_str()) {
                        entry.2.push_str(args);
                    }
                    if !entry.3 && !entry.1.is_empty() {
                        entry.3 = true;
                        let call_id = if entry.0.is_empty() {
                            gen_id("call")
                        } else {
                            entry.0.clone()
                        };
                        entry.0 = call_id.clone();
                        rt.emit_event(
                            workspace_dir,
                            "session.next.tool.input.started",
                            json!({
                                "sessionID": session_id,
                                "messageID": assistant_msg_id,
                                "id": call_id,
                                "callID": call_id,
                                "name": entry.1,
                                "tool": entry.1
                            }),
                        );
                    }
                }
            }
        }
    }

    let stream_incomplete = !interrupted && !saw_done && finish_reason.is_none();

    if !interrupted && !stream_incomplete {
        if let Some(r_id) = rsn_part_id.take() {
            rt.emit_event(
                workspace_dir,
                "session.next.reasoning.ended",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": r_id,
                    "text": reasoning_acc
                }),
            );
        }
        flush_text(&mut pending_text, &mut txt_part_id, &mut flush_deadline);
        if let Some(ref t_id) = txt_part_id {
            rt.emit_event(
                workspace_dir,
                "session.next.text.ended",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": t_id,
                    "text": content_acc
                }),
            );
        }
    }

    let mut tool_calls: Vec<Value> = Vec::with_capacity(tool_calls_map.len());
    for (_, (id, name, args, _)) in tool_calls_map {
        let final_id = if id.is_empty() { gen_id("call") } else { id };
        let final_args = if args.is_empty() {
            "{}".to_string()
        } else {
            args
        };
        if !interrupted && !stream_incomplete {
            rt.emit_event(
                workspace_dir,
                "session.next.tool.input.ended",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": final_id,
                    "callID": final_id,
                    "name": name,
                    "text": final_args
                }),
            );
        }
        tool_calls.push(json!({
            "id": final_id,
            "type": "function",
            "function": {
                "name": name,
                "arguments": final_args
            }
        }));
    }

    let mut msg = json!({
        "role": "assistant",
        "content": content_acc
    });
    if !reasoning_acc.is_empty() {
        msg["reasoning_content"] = json!(reasoning_acc);
    }
    if !tool_calls.is_empty() {
        msg["tool_calls"] = Value::Array(tool_calls);
    }

    SseResponseResult {
        msg,
        rsn_part_id,
        had_streamed_reasoning,
        txt_part_id,
        finish_reason,
        usage,
        interrupted,
        stream_incomplete,
    }
}
