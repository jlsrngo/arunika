
use serde_json::{json, Value};

pub const DEFAULT_BUFFER_TOKENS: usize = 20_000;

pub const DEFAULT_KEEP_TOKENS: usize = 8_000;

pub const MIN_RECENT_MESSAGES_TO_PRESERVE: usize = 6;

pub const DEFAULT_CONTEXT_WINDOW: usize = 128_000;

pub const PRUNE_MINIMUM: usize = 20_000;

pub const PRUNE_PROTECT: usize = 40_000;

pub const PRUNE_PROTECTED_TOOLS: &[&str] = &["skill"];

fn tool_part_output_tokens(part: &Value) -> usize {
    if let Some(txt) = part.pointer("/state/content/0/text").and_then(|v| v.as_str()) {
        return estimate_tokens(txt);
    }
    if let Some(structured) = part.pointer("/state/structured") {
        let s = serde_json::to_string(structured).unwrap_or_default();
        return estimate_tokens(&s);
    }
    0
}

pub fn prune_tool_outputs(messages: &mut [Value], now: u64) -> usize {
    let mut total = 0usize;
    let mut pruned = 0usize;
    let mut turns = 0usize;
    let mut to_prune: Vec<(usize, usize, bool)> = Vec::new();

    'outer: for (msg_idx, msg) in messages.iter().enumerate().rev() {
        let mtype = msg
            .get("type")
            .or_else(|| msg.get("role"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if mtype == "user" {
            turns += 1;
        }
        if turns < 2 {
            continue;
        }
        if mtype == "synthetic"
            || msg
                .get("compacted")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        {
            break 'outer;
        }

        let (uses_parts, arr_opt) = if let Some(arr) = msg.get("parts").and_then(|v| v.as_array()) {
            (true, Some(arr))
        } else {
            (false, msg.get("content").and_then(|v| v.as_array()))
        };

        let Some(parts) = arr_opt else {
            continue;
        };

        for (part_idx, part) in parts.iter().enumerate().rev() {
            let ptype = part.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if ptype != "tool" {
                continue;
            }
            let status = part
                .pointer("/state/status")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if status != "completed" {
                continue;
            }
            let name = part.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if PRUNE_PROTECTED_TOOLS.contains(&name) {
                continue;
            }
            if part.pointer("/state/time/compacted").is_some() {
                break 'outer;
            }
            let est = tool_part_output_tokens(part);
            total += est;
            if total <= PRUNE_PROTECT {
                continue;
            }
            pruned += est;
            to_prune.push((msg_idx, part_idx, uses_parts));
        }
    }

    if pruned <= PRUNE_MINIMUM {
        return 0;
    }

    let count = to_prune.len();
    for (msg_idx, part_idx, uses_parts) in to_prune {
        let key = if uses_parts { "parts" } else { "content" };
        if let Some(part) = messages
            .get_mut(msg_idx)
            .and_then(|m| m.get_mut(key))
            .and_then(|v| v.as_array_mut())
            .and_then(|arr| arr.get_mut(part_idx))
        {
            if let Some(state_obj) = part.get_mut("state").and_then(|v| v.as_object_mut()) {
                let time_val = state_obj.entry("time").or_insert_with(|| json!({}));
                if let Some(time_obj) = time_val.as_object_mut() {
                    time_obj.insert("compacted".to_string(), json!(now));
                } else {
                    *time_val = json!({ "compacted": now });
                }
            }
        }
    }
    count
}

pub fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}

pub fn estimate_message_tokens(msg: &Value) -> usize {
    if let Some(txt) = msg.get("text").and_then(|v| v.as_str()) {
        return estimate_tokens(txt);
    }
    if let Some(content) = msg.get("content") {
        if let Some(s) = content.as_str() {
            return estimate_tokens(s);
        }
        if let Some(arr) = content.as_array() {
            let total_chars: usize = arr
                .iter()
                .map(|item| {
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                        t.len()
                    } else if let Some(tc) = item.pointer("/state/content/0/text").and_then(|v| v.as_str()) {
                        tc.len()
                    } else {
                        40
                    }
                })
                .sum();
            return total_chars.div_ceil(4);
        }
    }
    25
}

pub fn total_history_tokens(history: &[Value]) -> usize {
    history.iter().map(estimate_message_tokens).sum()
}

pub fn should_compact(history: &[Value], context_limit: usize) -> bool {
    if history.len() <= MIN_RECENT_MESSAGES_TO_PRESERVE {
        return false;
    }
    let threshold = context_limit.saturating_sub(DEFAULT_BUFFER_TOKENS);
    total_history_tokens(history) > threshold
}

pub const COMPACTION_CLIP_CHARS: usize = 2_000;

pub fn clip_compaction_text(text: &str, max_chars: usize) -> String {
    let total_chars = text.chars().count();
    if total_chars <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars).collect();
    let omitted = total_chars - max_chars;
    format!("{}\n... [{} characters omitted]", head, omitted)
}

pub fn build_compaction_llm_messages(
    chat_messages: &[Value],
    drop_oldest: usize,
    clip_chars: usize,
) -> Vec<Value> {
    let mut non_sys: Vec<Value> = chat_messages
        .iter()
        .filter(|m| m.get("role").and_then(|v| v.as_str()) != Some("system"))
        .cloned()
        .collect();

    if drop_oldest > 0 && non_sys.len() > 1 {
        let to_drop = drop_oldest.min(non_sys.len() - 1);
        non_sys.drain(..to_drop);
    }

    let mut out = Vec::with_capacity(non_sys.len() + 1);
    for mut m in non_sys {
        if let Some(s) = m.get("content").and_then(|v| v.as_str()) {
            m["content"] = Value::String(clip_compaction_text(s, clip_chars));
        } else if let Some(arr) = m.get_mut("content").and_then(|v| v.as_array_mut()) {
            for item in arr.iter_mut() {
                if let Some(s) = item.get("text").and_then(|v| v.as_str()) {
                    item["text"] = Value::String(clip_compaction_text(s, clip_chars));
                }
            }
        }
        out.push(m);
    }

    out.push(json!({
        "role": "user",
        "content": "Provide a detailed summary of the conversation above. Your response MUST follow this structure:\n## Objective\n## Requirements\n## Decisions\n## Work State\n## Next Move\n## Relevant Files\n## Important Context"
    }));
    out
}

pub fn is_context_overflow_error(error_text: &str) -> bool {
    let lower = error_text.to_lowercase();
    if lower.contains("please wait")
        || lower.contains("try again")
        || lower.contains("rate limit")
        || lower.contains("slow down")
    {
        return false;
    }
    lower.contains("context_length_exceeded")
        || lower.contains("maximum context length")
        || lower.contains("prompt is too long")
        || lower.contains("too many tokens")
        || lower.contains("token limit exceeded")
        || lower.contains("tokens exceed")
        || lower.contains("context window")
        || lower.contains("exceeds the context limit")
        || lower.contains("exceeds the maximum context")
        || lower.contains("string too long")
        || (lower.contains("400") && (lower.contains("context") || lower.contains("token")))
}

pub fn compact_session_history(history: &[Value], context_limit: usize) -> (Vec<Value>, bool) {
    if history.len() <= MIN_RECENT_MESSAGES_TO_PRESERVE {
        return (history.to_vec(), false);
    }

    let total_tokens = total_history_tokens(history);
    let threshold = context_limit.saturating_sub(DEFAULT_BUFFER_TOKENS);

    if total_tokens <= threshold {
        return (history.to_vec(), false);
    }

    let mut keep_tokens = 0usize;
    let mut split_idx = history.len();

    for (i, msg) in history.iter().enumerate().rev() {
        let msg_tokens = estimate_message_tokens(msg);
        let items_kept = history.len() - i;

        if keep_tokens + msg_tokens > DEFAULT_KEEP_TOKENS && items_kept >= MIN_RECENT_MESSAGES_TO_PRESERVE {
            split_idx = i + 1;
            break;
        }

        keep_tokens += msg_tokens;
        split_idx = i;
    }

    if split_idx == 0 {
        split_idx = history.len().saturating_sub(MIN_RECENT_MESSAGES_TO_PRESERVE);
    }

    if split_idx == 0 || split_idx >= history.len() {
        return (history.to_vec(), false);
    }

    let head = &history[..split_idx];
    let tail = &history[split_idx..];

    let summary = synthesize_compact_summary(head);

    let mut compacted = Vec::with_capacity(tail.len() + 1);
    compacted.push(json!({
        "type": "synthetic",
        "role": "system",
        "text": summary,
        "content": [{ "type": "text", "text": summary }],
        "compacted": true
    }));

    compacted.extend_from_slice(tail);
    (compacted, true)
}

#[derive(Debug, Clone)]
pub struct SubagentSnapshot {
    pub id: String,
    pub agent: Option<String>,
    pub title: Option<String>,
    pub status: String,
}

pub fn collect_session_subagents_from_store(
    store: &arunika_contracts::SessionStoreData,
    session_id: &str,
) -> Vec<SubagentSnapshot> {
    if session_id.trim().is_empty() {
        return Vec::new();
    }
    let mut running = Vec::new();
    let mut idle = Vec::new();
    let mut children: Vec<&Value> = store
        .sessions
        .values()
        .filter(|s| {
            s.get("parentID").and_then(|v| v.as_str()) == Some(session_id)
                && s.pointer("/time/archived").is_none()
        })
        .collect();
    children.sort_by(|a, b| {
        let ta = a.pointer("/time/updated").and_then(|v| v.as_u64()).unwrap_or(0);
        let tb = b.pointer("/time/updated").and_then(|v| v.as_u64()).unwrap_or(0);
        tb.cmp(&ta)
    });
    for child in children {
        let Some(cid) = child.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let is_busy = child
            .get("status")
            .and_then(|v| v.as_str())
            .map(|t| t == "busy" || t == "retry" || t == "running")
            .unwrap_or_else(|| {
                store
                    .messages
                    .get(cid)
                    .and_then(|msgs| msgs.last())
                    .map(|m| {
                        m.get("role").and_then(|v| v.as_str()) == Some("assistant")
                            && m.pointer("/time/completed").is_none()
                    })
                    .unwrap_or(false)
            });
        let agent = child
            .get("agent")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let title = child
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .map(|s| s.chars().take(120).collect::<String>())
            .filter(|s| !s.is_empty());
        let snap = SubagentSnapshot {
            id: cid.to_string(),
            agent,
            title,
            status: if is_busy { "running" } else { "idle" }.to_string(),
        };
        if is_busy {
            running.push(snap);
        } else if idle.len() < 10 {
            idle.push(snap);
        }
    }
    running.extend(idle);
    running.truncate(20);
    running
}

pub fn collect_session_subagents(rt: &crate::LlmRuntime, session_id: &str) -> Vec<SubagentSnapshot> {
    if session_id.trim().is_empty() {
        return Vec::new();
    }
    rt.with_store(|store| collect_session_subagents_from_store(store, session_id))
}

pub fn format_subagents_block(entries: &[SubagentSnapshot]) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let mut lines = Vec::with_capacity(entries.len() + 2);
    lines.push("<subagents>".to_string());
    for e in entries {
        let agent = e.agent.as_deref().unwrap_or("subagent");
        let title = e.title.as_deref().unwrap_or("");
        if title.is_empty() {
            lines.push(format!("- {} [{}] ({})", e.id, agent, e.status));
        } else {
            lines.push(format!("- {} [{}] ({}): {}", e.id, agent, e.status, title));
        }
    }
    lines.push("</subagents>".to_string());
    lines.join("\n")
}

pub fn compact_session_history_with_subagents(
    rt: &crate::LlmRuntime,
    history: &[Value],
    context_limit: usize,
    session_id: &str,
) -> (Vec<Value>, bool) {
    let (mut compacted, did_compact) = compact_session_history(history, context_limit);
    if did_compact {
        let block = format_subagents_block(&collect_session_subagents(rt, session_id));
        if !block.is_empty() {
            if let Some(first) = compacted.first_mut() {
                let prev = first
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let updated = format!("{}\n\n{}", prev, block);
                first["text"] = Value::String(updated.clone());
                first["content"] = json!([{ "type": "text", "text": updated }]);
            }
        }
    }
    (compacted, did_compact)
}

pub fn emergency_compact_messages(messages: &[Value]) -> Vec<Value> {
    if messages.len() <= 2 {
        return messages.to_vec();
    }

    let mut compacted = Vec::new();
    compacted.push(messages[0].clone());

    let middle = &messages[1..messages.len() - 1];
    let mut files_touched = Vec::new();
    let mut last_actions = Vec::new();

    for m in middle {
        let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("");
        let content = m.get("content").and_then(|v| v.as_str()).unwrap_or("");

        if role == "tool" {
            let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
            last_actions.push(format!("Executed tool '{}'", name));
        } else if role == "user" && !content.is_empty() {
            let line = content.lines().next().unwrap_or("").trim();
            if !line.is_empty() && last_actions.len() < 8 {
                last_actions.push(format!("User requested: {}", line));
            }
        }

        for word in content.split_whitespace() {
            let clean = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '_' && c != '-');
            if (clean.ends_with(".xlsx") || clean.ends_with(".csv") || clean.ends_with(".docx") || clean.ends_with(".pdf") || clean.ends_with(".md"))
                && !files_touched.contains(&clean.to_string())
                && files_touched.len() < 10
            {
                files_touched.push(clean.to_string());
            }
        }
    }

    let summary_md = format!(
        "[Emergency Context Auto-Heal]\n\
         Earlier conversation turns were aggressively compacted by the harness to recover from provider context overflow.\n\
         ## Active Files: {}\n\
         ## Prior Steps:\n{}\n\
         Please continue the task based on the latest prompt.",
        if files_touched.is_empty() { "(none)".to_string() } else { files_touched.join(", ") },
        if last_actions.is_empty() { "- (none)".to_string() } else { last_actions.iter().take(8).map(|a| format!("- {}", a)).collect::<Vec<_>>().join("\n") }
    );

    compacted.push(json!({
        "role": "system",
        "content": summary_md
    }));

    compacted.push(messages[messages.len() - 1].clone());

    compacted
}

fn synthesize_compact_summary(messages: &[Value]) -> String {
    let mut objective = String::from("(General workspace automation and document processing)");
    let mut files_touched = Vec::new();
    let mut completed_actions = Vec::new();
    let mut key_findings = Vec::new();

    for msg in messages {
        let mtype = msg
            .get("type")
            .or_else(|| msg.get("role"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if mtype == "user" {
            if let Some(txt) = msg.get("text").and_then(|v| v.as_str()) {
                let first_line = txt.lines().next().unwrap_or("").trim();
                if !first_line.is_empty() {
                    let truncated: String = first_line.chars().take(200).collect();
                    objective = truncated;
                    break;
                }
            }
        }
    }

    for msg in messages {
        let mtype = msg
            .get("type")
            .or_else(|| msg.get("role"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if mtype == "assistant" {
            if let Some(parts) = msg.get("content").and_then(|v| v.as_array()) {
                for p in parts {
                    let ptype = p.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if ptype == "tool" {
                        let name = p.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
                        let input = p.pointer("/state/input");

                        if let Some(inp) = input {
                            for key in &["filePath", "path", "file", "target"] {
                                if let Some(fp) = inp.get(*key).and_then(|v| v.as_str()) {
                                    if !files_touched.contains(&fp.to_string()) {
                                        files_touched.push(fp.to_string());
                                    }
                                }
                            }
                        }

                        let status = p.pointer("/state/status").and_then(|v| v.as_str()).unwrap_or("");
                        if status == "completed" {
                            let action_entry = format!("Executed '{}' successfully", name);
                            if !completed_actions.contains(&action_entry) && completed_actions.len() < 12 {
                                completed_actions.push(action_entry);
                            }
                        }
                    } else if ptype == "text" {
                        if let Some(txt) = p.get("text").and_then(|v| v.as_str()) {
                            let clean = txt.trim();
                            if !clean.is_empty() && !clean.starts_with('{') && key_findings.len() < 6 {
                                let bullet: String = clean.lines().next().unwrap_or("").chars().take(150).collect();
                                if !bullet.is_empty() && !key_findings.contains(&bullet) {
                                    key_findings.push(bullet);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let files_rendered = if files_touched.is_empty() {
        "- (none)".to_string()
    } else {
        files_touched
            .iter()
            .take(15)
            .map(|f| format!("- `{}`", f))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let completed_rendered = if completed_actions.is_empty() {
        "- (none)".to_string()
    } else {
        completed_actions
            .iter()
            .map(|a| format!("- {}", a))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let findings_rendered = if key_findings.is_empty() {
        "- (none)".to_string()
    } else {
        key_findings
            .iter()
            .map(|k| format!("- {}", k))
            .collect::<Vec<_>>()
            .join("\n")
    };

    format!(
        "[Compacted Conversation History by Harness]\n\
         ## Objective\n\
         - {}\n\n\
         ## Relevant Files\n\
         {}\n\n\
         ## Work State\n\
         ### Completed\n\
         {}\n\n\
         ### Key Decisions & Findings\n\
         {}\n\n\
         *Note: Earlier messages were summarized to conserve context window. Recent turns follow intact.*",
        objective, files_rendered, completed_rendered, findings_rendered
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_small_history_does_not_compact() {
        let history = vec![
            json!({ "type": "user", "text": "Halo" }),
            json!({ "type": "assistant", "content": [{ "type": "text", "text": "Ada yang bisa dibantu?" }] }),
        ];
        let (res, compacted) = compact_session_history(&history, 128_000);
        assert!(!compacted);
        assert_eq!(res.len(), 2);
    }

    #[test]
    fn test_large_history_compacts_into_anchored_summary() {
        let mut history = Vec::new();
        history.push(json!({ "type": "user", "text": "Tolong rekap data dari sales.xlsx dan update ke report.md" }));
        history.push(json!({
            "type": "assistant",
            "content": [
                {
                    "type": "tool",
                    "name": "read",
                    "state": { "input": { "filePath": "sales.xlsx" }, "status": "completed" }
                },
                { "type": "text", "text": "Data sales telah dibaca, total revenue 50 juta." }
            ]
        }));

        for i in 1..=15 {
            history.push(json!({ "type": "user", "text": format!("Pertanyaan ke-{}", i) }));
            history.push(json!({
                "type": "assistant",
                "content": [{ "type": "text", "text": format!("Jawaban ke-{}", i) }]
            }));
        }

        let (compacted_history, was_compacted) = compact_session_history(&history, 1_000);
        assert!(was_compacted);
        assert!(compacted_history.len() < history.len());

        let first = &compacted_history[0];
        assert_eq!(first["type"], "synthetic");
        let summary_text = first["text"].as_str().unwrap();
        assert!(summary_text.contains("## Objective"));
        assert!(summary_text.contains("sales.xlsx"));
        assert!(summary_text.contains("## Work State"));
    }

    #[test]
    fn test_is_context_overflow_detection() {
        assert!(is_context_overflow_error("Error 400: context_length_exceeded"));
        assert!(is_context_overflow_error("This model's maximum context length is 128000 tokens"));
        assert!(is_context_overflow_error("prompt is too long: 200000 tokens"));
        assert!(is_context_overflow_error("token limit exceeded"));
        assert!(!is_context_overflow_error("Error 401: Invalid API Key"));
        assert!(!is_context_overflow_error("Network timeout connecting to server"));
    }

    #[test]
    fn test_emergency_compact_messages() {
        let messages = vec![
            json!({ "role": "system", "content": "You are Arunika." }),
            json!({ "role": "user", "content": "Please read sales.xlsx and report.docx" }),
            json!({ "role": "assistant", "content": "Reading files..." }),
            json!({ "role": "tool", "name": "read", "content": "Large file dump..." }),
            json!({ "role": "user", "content": "Now summarize the final total." }),
        ];

        let healed = emergency_compact_messages(&messages);
        assert_eq!(healed.len(), 3);
        assert_eq!(healed[0]["role"], "system");
        assert_eq!(healed[0]["content"], "You are Arunika.");
        assert_eq!(healed[1]["role"], "system");
        let healed_summary = healed[1]["content"].as_str().unwrap();
        assert!(healed_summary.contains("sales.xlsx"));
        assert_eq!(healed[2]["role"], "user");
        assert_eq!(healed[2]["content"], "Now summarize the final total.");
    }

    #[test]
    fn test_prune_tool_outputs_protects_recent_and_skill_and_requires_minimum() {
        let protected_output = "p".repeat(160_000);
        let old_prunable_output = "o".repeat(100_000);
        let mut history = vec![
            json!({ "type": "user", "text": "Turn 1" }),
            json!({
                "type": "assistant",
                "content": [
                    {
                        "type": "tool",
                        "name": "read",
                        "state": {
                            "status": "completed",
                            "content": [{ "type": "text", "text": old_prunable_output }]
                        }
                    },
                    {
                        "type": "tool",
                        "name": "skill",
                        "state": {
                            "status": "completed",
                            "content": [{ "type": "text", "text": old_prunable_output }]
                        }
                    },
                    {
                        "type": "tool",
                        "name": "grep",
                        "state": {
                            "status": "completed",
                            "content": [{ "type": "text", "text": protected_output }]
                        }
                    }
                ]
            }),
            json!({ "type": "user", "text": "Turn 2" }),
            json!({
                "type": "assistant",
                "content": [
                    {
                        "type": "tool",
                        "name": "bash",
                        "state": {
                            "status": "completed",
                            "content": [{ "type": "text", "text": "recent turn 2" }]
                        }
                    }
                ]
            }),
            json!({ "type": "user", "text": "Turn 3 (latest)" }),
            json!({
                "type": "assistant",
                "content": [
                    {
                        "type": "tool",
                        "name": "bash",
                        "state": {
                            "status": "completed",
                            "content": [{ "type": "text", "text": "recent turn 3" }]
                        }
                    }
                ]
            }),
        ];

        let pruned_count = prune_tool_outputs(&mut history, 123456);
        assert_eq!(pruned_count, 1);
        assert_eq!(history[1]["content"][0]["state"]["time"]["compacted"].as_u64(), Some(123456));
        assert!(history[1]["content"][1]["state"]["time"]["compacted"].is_null());
        assert!(history[1]["content"][2]["state"]["time"]["compacted"].is_null());
        assert!(history[3]["content"][0]["state"]["time"]["compacted"].is_null());
        assert!(history[5]["content"][0]["state"]["time"]["compacted"].is_null());
    }

    #[test]
    fn test_format_subagents_block_renders_entries() {
        let block = format_subagents_block(&[
            SubagentSnapshot {
                id: "ses_1".to_string(),
                agent: Some("explore".to_string()),
                title: Some("Scan auth".to_string()),
                status: "running".to_string(),
            },
            SubagentSnapshot {
                id: "ses_2".to_string(),
                agent: None,
                title: None,
                status: "idle".to_string(),
            },
        ]);
        assert!(block.starts_with("<subagents>"));
        assert!(block.contains("- ses_1 [explore] (running): Scan auth"));
        assert!(block.contains("- ses_2 [subagent] (idle)"));
        assert!(block.ends_with("</subagents>"));
        assert!(format_subagents_block(&[]).is_empty());
    }

    #[test]
    fn test_compaction_preserves_business_facts_and_instructions() {
        let mut history = vec![
            json!({ "type": "user", "text": "Prepare Q4 invoice reconciliation for PT Nusantara" }),
            json!({
                "type": "assistant",
                "content": [
                    { "type": "text", "text": "Opening ledger file now." },
                    { "type": "tool", "name": "read", "state": { "input": { "filePath": "finance/q4_ledger.xlsx" }, "content": [{ "type": "text", "text": "row_data" }] } }
                ]
            }),
        ];
        for i in 0..8 {
            history.push(json!({ "type": "user", "text": format!("Additional check batch {} with verbose appendix {}", i, "x".repeat(4000)) }));
            history.push(json!({ "type": "assistant", "content": [{ "type": "text", "text": format!("Checked batch {} {}", i, "y".repeat(4000)) }] }));
        }
        history.push(json!({ "type": "user", "text": "Final rule: flag tax variance above IDR 100000" }));
        history.push(json!({ "type": "assistant", "content": [{ "type": "text", "text": "Understood, applying threshold." }] }));

        let (compacted, did_compact) = compact_session_history(&history, 24_000);
        assert!(did_compact);
        let summary = compacted[0]["text"].as_str().unwrap_or("");
        assert!(summary.contains("PT Nusantara"));
        assert!(summary.contains("finance/q4_ledger.xlsx"));
        let joined: String = compacted
            .iter()
            .filter_map(|m| m.get("text").and_then(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("flag tax variance above IDR 100000"));
    }
}
