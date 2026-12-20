use super::run_agent_turn_with_context;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};
use serde_json::{json, Value};
use std::sync::Arc;

pub fn resolve_busy_turn_policy(workspace_dir: &str, body_override: Option<&str>) -> String {
    if let Some(raw) = body_override {
        let norm = raw.trim().to_ascii_lowercase();
        if matches!(norm.as_str(), "interrupt" | "steer" | "queue") {
            return norm;
        }
    }
    let cfg = crate::provider::config::read_project_config(workspace_dir);
    let configured = cfg
        .get("busyTurnMode")
        .or_else(|| cfg.pointer("/chat/busyTurnMode"))
        .or_else(|| cfg.get("promptDelivery"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase());
    match configured.as_deref() {
        Some("interrupt") | Some("auto_interrupt") | Some("auto-interrupt") => "interrupt".to_string(),
        Some("steer") => "steer".to_string(),
        Some("queue") => "queue".to_string(),
        _ => "queue".to_string(),
    }
}

pub fn enqueue_inbox_item(
    rt: &LlmRuntime,
    session_id: &str,
    delivery: &str,
    text: &str,
    files: Option<&Value>,
) -> String {
    let item_id = gen_id("inb");
    let ts = now_ms();
    rt.with_store(|store| {
        if let Some(sess) = store.sessions.get_mut(session_id) {
            if let Some(obj) = sess.as_object_mut() {
                let seq = obj
                    .get("nextInboxSeq")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1);
                obj.insert("nextInboxSeq".to_string(), json!(seq + 1));
                let arr = obj
                    .entry("inbox".to_string())
                    .or_insert_with(|| json!([]))
                    .as_array_mut();
                if let Some(items) = arr {
                    let mut entry = json!({
                        "id": item_id,
                        "delivery": delivery,
                        "text": text,
                        "enqueuedSeq": seq,
                        "time": { "created": ts }
                    });
                    if let Some(f) = files {
                        entry["files"] = f.clone();
                    }
                    items.push(entry);
                }
                rt.save_store(store);
            }
        }
    });
    item_id
}

pub(super) fn pop_inbox_items(
    rt: &LlmRuntime,
    session_id: &str,
    delivery: &str,
    limit: Option<usize>,
) -> Vec<Value> {
    rt.with_store(|store| {
        let Some(sess) = store.sessions.get_mut(session_id) else {
            return Vec::new();
        };
        let Some(arr) = sess.get_mut("inbox").and_then(|v| v.as_array_mut()) else {
            return Vec::new();
        };
        arr.sort_by_key(|it| {
            it.get("enqueuedSeq")
                .or_else(|| it.get("enqueued_seq"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
        });
        let mut taken = Vec::new();
        let mut remaining = Vec::with_capacity(arr.len());
        for item in arr.drain(..) {
            let item_deliv = item
                .get("delivery")
                .and_then(|v| v.as_str())
                .unwrap_or("queue");
            let can_take = item_deliv == delivery
                && limit.map(|max| taken.len() < max).unwrap_or(true);
            if can_take {
                taken.push(item);
            } else {
                remaining.push(item);
            }
        }
        *arr = remaining;
        if !taken.is_empty() {
            rt.save_store(store);
        }
        taken
    })
}

#[derive(Clone)]
pub struct PendingRecovery {
    pub session_id: String,
    pub directory: String,
    pub provider_id: String,
    pub model_id: String,
    pub agent_name: String,
    pub depth: usize,
    pub parent_session_id: Option<String>,
    pub inflight_tool: Option<Value>,
    pub inflight_comp: bool,
    pub first_q: Option<Value>,
}

pub fn snapshot_inflight_recoveries(rt: &LlmRuntime) -> Vec<PendingRecovery> {
    rt.with_store(|store| {
        let mut list = Vec::new();
        for (sid, s) in store.sessions.iter_mut() {
            let inflight = s.get("inflight").and_then(|v| v.as_bool()).unwrap_or(false);
            let inflight_tool = s.get("inflightTool").filter(|v| v.is_object()).cloned();
            let inflight_comp = s
                .get("inflightCompaction")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let has_queue = s
                .get("inbox")
                .and_then(|v| v.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if inflight || inflight_tool.is_some() || inflight_comp || has_queue {
                let dir = s
                    .get("directory")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let pid = s
                    .pointer("/model/providerID")
                    .and_then(|v| v.as_str())
                    .unwrap_or("local-cli")
                    .to_string();
                let mid = s
                    .pointer("/model/id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("kiro/auto")
                    .to_string();
                let agent = s
                    .get("agent")
                    .and_then(|v| v.as_str())
                    .unwrap_or("build")
                    .to_string();
                let depth = s.get("depth").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let parent_session_id = s
                    .get("parentID")
                    .and_then(|v| v.as_str())
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty());
                let first_q = if has_queue {
                    let items = s.get_mut("inbox").and_then(|v| v.as_array_mut());
                    items.and_then(|arr| {
                        if arr.is_empty() {
                            None
                        } else {
                            arr.sort_by_key(|it| {
                                it.get("enqueuedSeq")
                                    .or_else(|| it.get("enqueued_seq"))
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                            });
                            Some(arr.remove(0))
                        }
                    })
                } else {
                    None
                };
                s["inflightTool"] = Value::Null;
                s["inflightCompaction"] = json!(false);
                s["spawningTools"] = json!(false);
                list.push(PendingRecovery {
                    session_id: sid.clone(),
                    directory: dir,
                    provider_id: pid,
                    model_id: mid,
                    agent_name: agent,
                    depth,
                    parent_session_id,
                    inflight_tool,
                    inflight_comp,
                    first_q,
                });
            }
        }
        if !list.is_empty() {
            rt.save_store(store);
        }
        list
    })
}

pub async fn execute_inflight_recoveries(rt: Arc<LlmRuntime>, to_recover: Vec<PendingRecovery>) {
    for item in to_recover {
        let sid = item.session_id;
        let dir = item.directory;
        let pid = item.provider_id;
        let mid = item.model_id;
        let agent_name = item.agent_name;
        let depth = item.depth;
        let parent_sid = item.parent_session_id;
        if item.inflight_comp {
            rt.emit_event(
                &dir,
                "session.step.failed",
                json!({
                    "sessionID": sid,
                    "category": "compaction.interrupted",
                    "error": { "type": "compaction.interrupted", "message": "Compaction interrupted by restart" }
                }),
            );
        }
        if let Some(tool_info) = item.inflight_tool {
            let call_id = tool_info
                .get("callID")
                .and_then(|v| v.as_str())
                .unwrap_or("call_recovered");
            let name = tool_info
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("tool");
            rt.emit_event(
                &dir,
                "session.next.tool.failed",
                json!({
                    "sessionID": sid,
                    "id": call_id,
                    "callID": call_id,
                    "name": name,
                    "content": [{ "type": "text", "text": "Interrupted by server restart" }],
                    "error": { "message": "Interrupted by server restart" }
                }),
            );
            rt.with_store(|store| {
                let msgs = store.messages.entry(sid.clone()).or_default();
                msgs.push(json!({
                    "id": gen_id("msg"),
                    "type": "user",
                    "role": "user",
                    "text": format!("Previous '{}' tool execution was interrupted by server restart. Continue.", name),
                    "content": [{ "type": "text", "text": format!("Previous '{}' tool execution was interrupted by server restart. Continue.", name) }],
                    "time": { "created": now_ms() }
                }));
                rt.save_store(store);
            });
        }

        let (prompt_text, history) = if let Some(q_item) = item.first_q {
            let q_txt = q_item
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let hist = rt.with_store(|store| {
                let msgs = store.messages.entry(sid.clone()).or_default();
                let h = msgs.clone();
                msgs.push(json!({
                    "id": gen_id("msg"),
                    "type": "user",
                    "role": "user",
                    "text": q_txt,
                    "content": [{ "type": "text", "text": q_txt }],
                    "time": { "created": now_ms() }
                }));
                rt.save_store(store);
                h
            });
            (q_txt, hist)
        } else {
            let mut msgs = rt.with_store(|store| store.messages.get(&sid).cloned().unwrap_or_default());
            let last_txt = msgs
                .pop()
                .and_then(|m| m.get("text").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| "Continue.".to_string());
            (last_txt, msgs)
        };

        rt.set_active_run(&sid, true);
        let rt_c = rt.clone();
        tokio::spawn(async move {
            run_agent_turn_with_context(
                rt_c,
                &sid,
                &dir,
                &pid,
                &mid,
                &agent_name,
                &history,
                &prompt_text,
                None,
                depth,
                parent_sid,
            )
            .await;
        });
    }
}

pub async fn recover_inflight_sessions(rt: Arc<LlmRuntime>) {
    let to_recover = snapshot_inflight_recoveries(&rt);
    execute_inflight_recoveries(rt, to_recover).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_busy_turn_policy_reads_override_and_workspace_config() {
        assert_eq!(resolve_busy_turn_policy("", Some("interrupt")), "interrupt");
        assert_eq!(resolve_busy_turn_policy("", Some("steer")), "steer");
        assert_eq!(resolve_busy_turn_policy("", Some("queue")), "queue");
        assert_eq!(resolve_busy_turn_policy("", Some("unknown")), "queue");

        let dir = std::env::temp_dir().join(format!("arunika_busy_policy_{}", now_ms()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("arunika.json"), r#"{"busyTurnMode":"interrupt"}"#).unwrap();
        let ws = dir.to_string_lossy().to_string();
        assert_eq!(resolve_busy_turn_policy(&ws, None), "interrupt");
        assert_eq!(resolve_busy_turn_policy(&ws, Some("queue")), "queue");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
