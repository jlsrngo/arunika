
use axum::{
    extract::Path as AxumPath,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

pub fn is_conversational_message(msg: &Value) -> bool {
    let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if matches!(
        msg_type,
        "system" | "compaction" | "model-switched" | "plan"
    ) {
        return false;
    }

    if msg.get("agent").and_then(|v| v.as_str()) == Some("compaction") {
        return false;
    }

    if msg.get("summary").and_then(|v| v.as_bool()) == Some(true) {
        return false;
    }

    if msg
        .pointer("/info/summary")
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        return false;
    }

    true
}

pub fn extract_message_text(msg: &Value) -> Option<String> {
    if let Some(s) = msg.get("content").and_then(|v| v.as_str()) {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    if let Some(s) = msg.get("text").and_then(|v| v.as_str()) {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    if let Some(arr) = msg.get("content").and_then(|v| v.as_array()) {
        for part in arr {
            let part_type = part.get("type").and_then(|v| v.as_str()).unwrap_or("text");
            if part_type == "text" || part_type.is_empty() {
                if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
                    let trimmed = t.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }
    }

    None
}

pub fn normalize_preview(raw: &str, max_chars: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect()
}

pub fn compute_session_stats(messages: Option<&Vec<Value>>) -> (usize, String) {
    let Some(msgs) = messages else {
        return (0, String::new());
    };
    if msgs.is_empty() {
        return (0, String::new());
    }

    let chat_msgs: Vec<&Value> = msgs
        .iter()
        .filter(|m| is_conversational_message(m))
        .collect();

    let count = if !chat_msgs.is_empty() {
        chat_msgs.len()
    } else {
        0
    };

    let preview = chat_msgs
        .iter()
        .rev()
        .find_map(|m| extract_message_text(m))
        .or_else(|| msgs.iter().rev().find_map(extract_message_text))
        .map(|s| normalize_preview(&s, 95))
        .unwrap_or_default();

    (count, preview)
}

pub async fn handle_cleanup_empty(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => super::session::EngineSessionState::shared(),
    };
    let (deleted_ids, deleted_count) = state.with_store(|store| {
        let empty_ids: Vec<String> = store
            .sessions
            .keys()
            .filter(|sid| {
                let (count, _) = compute_session_stats(store.messages.get(*sid));
                count == 0
            })
            .cloned()
            .collect();

        let count = empty_ids.len();
        if count > 0 {
            for id in &empty_ids {
                store.sessions.remove(id);
                store.messages.remove(id);
            }
            state.save_store(store);
        }
        (empty_ids, count)
    });

    Json(json!({
        "ok": true,
        "deletedCount": deleted_count,
        "deletedIds": deleted_ids,
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn filters_non_conversational_messages() {
        assert!(!is_conversational_message(&json!({ "type": "system", "text": "init" })));
        assert!(!is_conversational_message(&json!({ "type": "compaction", "text": "compact" })));
        assert!(!is_conversational_message(&json!({ "agent": "compaction", "text": "compact" })));
        assert!(!is_conversational_message(&json!({ "summary": true, "text": "sum" })));
        assert!(is_conversational_message(&json!({ "role": "user", "text": "Halo Arunika" })));
    }

    #[test]
    fn computes_stats_and_normalizes_preview() {
        let msgs = vec![
            json!({ "type": "system", "text": "System prompt" }),
            json!({ "role": "user", "content": "  Rekap   laporan\n\nharian   ke excel  " }),
            json!({
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "name": "read_file" },
                    { "type": "text", "text": "Baik,   saya sudah\nmembuka file laporan.xlsx" }
                ]
            }),
        ];

        let (count, preview) = compute_session_stats(Some(&msgs));
        assert_eq!(count, 2);
        assert_eq!(preview, "Baik, saya sudah membuka file laporan.xlsx");
    }

    #[test]
    fn empty_when_only_system_messages_exist() {
        let msgs = vec![json!({ "type": "system", "text": "boot" })];
        let (count, _) = compute_session_stats(Some(&msgs));
        assert_eq!(count, 0);
    }

    #[test]
    fn computes_context_usage_buckets() {
        let msgs = vec![
            json!({ "role": "user", "text": "Read Cargo.toml" }),
            json!({
                "role": "assistant",
                "content": [
                    { "type": "tool", "name": "read", "state": { "input": { "filePath": "Cargo.toml" }, "content": [{ "type": "text", "text": "package data here" }] } },
                    { "type": "tool", "name": "bash", "state": { "input": { "command": "cargo test" }, "content": [{ "type": "text", "text": "test result ok" }] } },
                    { "type": "tool", "name": "mcp_docs_search", "state": { "input": {}, "content": [{ "type": "text", "text": "mcp docs" }] } },
                    { "type": "text", "text": "Done reading Cargo.toml." }
                ]
            }),
        ];
        let usage = compute_context_usage(&msgs);
        assert!(usage["totalTokens"].as_u64().unwrap() > 0);
        assert!(usage["buckets"]["user"].as_u64().unwrap() > 0);
        assert!(usage["buckets"]["files"].as_u64().unwrap() > 0);
        assert!(usage["buckets"]["shell"].as_u64().unwrap() > 0);
        assert!(usage["buckets"]["mcp"].as_u64().unwrap() > 0);
        assert!(usage["buckets"]["assistant"].as_u64().unwrap() > 0);
    }
}

fn estimate_tokens_cpt(chars: usize, cpt: f64) -> u64 {
    if chars == 0 {
        0
    } else {
        ((chars as f64) / cpt).round().max(1.0) as u64
    }
}

fn classify_tool_bucket(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if matches!(
        lower.as_str(),
        "read" | "edit" | "write" | "apply_patch" | "grep" | "glob" | "ls" | "list"
    ) {
        "files"
    } else if matches!(lower.as_str(), "bash" | "shell" | "terminal") {
        "shell"
    } else if lower.starts_with("mcp_") {
        "mcp"
    } else if lower == "skill" {
        "skills"
    } else {
        "tools_other"
    }
}

pub fn compute_context_usage(messages: &[Value]) -> Value {
    let mut buckets: BTreeMap<&'static str, u64> = BTreeMap::new();
    for key in [
        "system",
        "user",
        "assistant",
        "files",
        "shell",
        "mcp",
        "skills",
        "tools_other",
    ] {
        buckets.insert(key, 0);
    }

    for msg in messages {
        let role = msg
            .get("role")
            .and_then(|v| v.as_str())
            .or_else(|| msg.get("type").and_then(|v| v.as_str()))
            .unwrap_or("");
        if role == "system" || msg.get("compacted").and_then(|v| v.as_bool()) == Some(true) {
            let chars = msg.to_string().len();
            *buckets.entry("system").or_insert(0) += estimate_tokens_cpt(chars, 4.0);
            continue;
        }
        if role == "user" {
            let text_len = extract_message_text(msg)
                .map(|s| s.len())
                .unwrap_or_else(|| msg.to_string().len());
            *buckets.entry("user").or_insert(0) += estimate_tokens_cpt(text_len, 4.0);
            continue;
        }
        if let Some(arr) = msg.get("content").and_then(|v| v.as_array()) {
            for part in arr {
                let ptype = part.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if ptype == "tool" || ptype == "tool_use" {
                    let tname = part.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let bucket = classify_tool_bucket(tname);
                    let chars = part
                        .get("state")
                        .map(|s| s.to_string().len())
                        .unwrap_or_else(|| part.to_string().len());
                    *buckets.entry(bucket).or_insert(0) += estimate_tokens_cpt(chars, 3.5);
                } else {
                    let chars = part
                        .get("text")
                        .and_then(|v| v.as_str())
                        .map(|s| s.len())
                        .unwrap_or(0);
                    *buckets.entry("assistant").or_insert(0) += estimate_tokens_cpt(chars, 4.0);
                }
            }
        } else if let Some(text) = extract_message_text(msg) {
            *buckets.entry("assistant").or_insert(0) += estimate_tokens_cpt(text.len(), 4.0);
        }
    }

    let total: u64 = buckets.values().sum();
    json!({
        "totalTokens": total,
        "buckets": buckets
    })
}

pub async fn handle_context_usage(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let state = match rt {
        Some(Extension(ref r)) => r.session_state.as_ref(),
        None => super::session::EngineSessionState::shared(),
    };
    let msgs = state
        .with_store(|store| store.messages.get(&id).cloned())
        .unwrap_or_default();
    let mut usage = compute_context_usage(&msgs);
    usage["sessionID"] = json!(id);
    Json(usage).into_response()
}

