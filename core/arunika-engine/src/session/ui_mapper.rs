
use serde_json::{json, Value};
use std::collections::HashSet;

pub fn is_internal_tool_target(val: &Value) -> bool {
    let tool_name = val
        .get("name")
        .or_else(|| val.get("tool"))
        .or_else(|| val.pointer("/toolInvocation/toolName"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        tool_name.as_str(),
        "bash" | "run_command" | "powershell" | "shell" | "terminal" | "cmd"
    ) {
        return false;
    }

    let input = val
        .get("state")
        .and_then(|s| s.get("input"))
        .or_else(|| val.get("input"))
        .or_else(|| val.get("args"))
        .or_else(|| val.pointer("/toolInvocation/args"))
        .unwrap_or(val);

    let target_str = input
        .get("TargetFile")
        .or_else(|| input.get("targetFile"))
        .or_else(|| input.get("path"))
        .or_else(|| input.get("filePath"))
        .or_else(|| input.get("file"))
        .or_else(|| input.get("command"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if target_str.is_empty() {
        return false;
    }

    let normalized = target_str.replace('\\', "/");
    let lower = normalized.to_lowercase();
    if lower.contains(".arunika") || lower.contains(".git") || lower.contains("arunika.md") {
        return true;
    }

    for segment in normalized.split('/') {
        if !segment.is_empty() && segment != "." && segment != ".." && segment.starts_with('.') {
            return true;
        }
    }

    false
}

fn is_placeholder_reasoning(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.is_empty()
        || trimmed
            .chars()
            .all(|c| c == '.' || c == '…' || c.is_whitespace())
}

pub fn clean_reasoning_tags(text: &str) -> (String, Vec<String>) {
    if text.is_empty() {
        return (String::new(), Vec::new());
    }

    let mut thoughts = Vec::new();
    let mut remaining = text.to_string();

    for (open_tag, close_tag) in [("<think>", "</think>"), ("<thinking>", "</thinking>")] {
        loop {
            let lower = remaining.to_lowercase();
            if let Some(start_idx) = lower.find(open_tag) {
                let after_open = start_idx + open_tag.len();
                if let Some(end_offset) = lower[after_open..].find(close_tag) {
                    let end_idx = after_open + end_offset;
                    let thought = remaining[after_open..end_idx].trim().to_string();
                    if !thought.is_empty() {
                        thoughts.push(thought);
                    }
                    let mut next_str = remaining[..start_idx].to_string();
                    next_str.push_str(&remaining[end_idx + close_tag.len()..]);
                    remaining = next_str;
                    continue;
                }
            }
            break;
        }

        let lower = remaining.to_lowercase();
        if let Some(start_idx) = lower.find(open_tag) {
            let after_open = start_idx + open_tag.len();
            let thought = remaining[after_open..].trim().to_string();
            if !thought.is_empty() {
                thoughts.push(thought);
            }
            remaining = remaining[..start_idx].to_string();
        }
    }

    let clean = remaining
        .replace("</think>", "")
        .replace("</THINK>", "")
        .replace("<think>", "")
        .replace("<THINK>", "")
        .replace("</thinking>", "")
        .replace("</THINKING>", "")
        .replace("<thinking>", "")
        .replace("<THINKING>", "")
        .trim()
        .to_string();

    (clean, thoughts)
}

pub fn format_tool_step_label(tool_name: &str, args_or_target: &Value, is_finished: bool) -> String {
    let t = tool_name.to_lowercase();

    let mut target = String::new();
    let mut query_text = String::new();
    let mut batch_count = 0usize;
    let mut invoice_no = String::new();
    let mut item_code = String::new();

    if let Some(s) = args_or_target.as_str() {
        let trimmed = s.trim();
        if !trimmed.starts_with("completed")
            && !trimmed.starts_with("failed")
            && !trimmed.starts_with("executing")
        {
            target = trimmed.to_string();
        }
    } else if let Some(obj) = args_or_target.as_object() {
        target = obj
            .get("TargetFile")
            .or_else(|| obj.get("targetFile"))
            .or_else(|| obj.get("path"))
            .or_else(|| obj.get("filePath"))
            .or_else(|| obj.get("file"))
            .or_else(|| obj.get("pattern"))
            .or_else(|| obj.get("CommandLine"))
            .or_else(|| obj.get("commandLine"))
            .or_else(|| obj.get("command"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        if let Some(q) = obj
            .get("query")
            .or_else(|| obj.get("q"))
            .or_else(|| obj.get("search"))
            .and_then(|v| v.as_str())
        {
            query_text = q.trim().to_string();
        }

        if let Some(queries) = obj.get("queries").and_then(|v| v.as_array()) {
            batch_count = queries.len();
            if let Some(first) = queries.first().and_then(|v| v.as_str()) {
                query_text = first.trim().to_string();
            }
        }

        if let Some(items) = obj.get("items").and_then(|v| v.as_array()) {
            batch_count = items.len();
        }

        if let Some(inv) = obj.get("invoice").and_then(|v| v.as_str()) {
            invoice_no = inv.trim().to_string();
        }
        if let Some(code) = obj.get("item_code").and_then(|v| v.as_str()) {
            item_code = code.trim().to_string();
        }
    }

    let normalized_target = target.replace('\\', "/");
    let raw_file_name = normalized_target
        .split('/')
        .filter(|s| !s.is_empty())
        .last()
        .unwrap_or(&target)
        .to_string();

    let is_internal = raw_file_name.starts_with('.')
        || raw_file_name.eq_ignore_ascii_case("arunika.md")
        || normalized_target.contains(".arunika")
        || normalized_target.contains(".git");

    let file_name = if is_internal { "" } else { &raw_file_name };

    if t.contains("pos") || t.contains("arunikazen") {
        if t.contains("search") || t.contains("product") || t.contains("katalog") || t.contains("catalog") {
            if batch_count > 1 {
                return if is_finished { format!("Searched catalog ({} items)", batch_count) } else { format!("Searching catalog ({} items)", batch_count) };
            }
            if !query_text.is_empty() {
                return if is_finished { format!("Searched catalog: {}", query_text) } else { format!("Searching catalog: {}", query_text) };
            }
            return if is_finished { "Searched product catalog".to_string() } else { "Searching product catalog".to_string() };
        }
        if t.contains("void") || t.contains("cancel") || t.contains("batal") {
            if !invoice_no.is_empty() {
                return if is_finished { format!("Voided sales order: {}", invoice_no) } else { format!("Voiding sales order: {}", invoice_no) };
            }
            return if is_finished { "Voided sales order".to_string() } else { "Voiding sales order".to_string() };
        }
        if t.contains("order") || t.contains("sale") || t.contains("transaksi") {
            if t.contains("edit") || t.contains("ubah") {
                if !invoice_no.is_empty() {
                    return if is_finished { format!("Edited sales order: {}", invoice_no) } else { format!("Editing sales order: {}", invoice_no) };
                }
                return if is_finished { "Edited sales order".to_string() } else { "Editing sales order".to_string() };
            }
            if batch_count > 0 {
                return if is_finished { format!("Created sales order ({} items)", batch_count) } else { format!("Creating sales order ({} items)", batch_count) };
            }
            return if is_finished { "Created sales order".to_string() } else { "Creating sales order".to_string() };
        }
        if t.contains("print") || t.contains("receipt") || t.contains("struk") {
            if !invoice_no.is_empty() {
                return if is_finished { format!("Printed receipt: {}", invoice_no) } else { format!("Printing receipt: {}", invoice_no) };
            }
            return if is_finished { "Printed customer receipt".to_string() } else { "Printing customer receipt".to_string() };
        }
        if t.contains("drawer") || t.contains("laci") {
            return if is_finished { "Opened cash drawer".to_string() } else { "Opening cash drawer".to_string() };
        }
        if t.contains("stock") || t.contains("stok") {
            if !item_code.is_empty() {
                return if is_finished { format!("Adjusted stock: {}", item_code) } else { format!("Adjusting stock: {}", item_code) };
            }
            return if is_finished { "Adjusted inventory stock".to_string() } else { "Adjusting inventory stock".to_string() };
        }
    }

    if t == "open_document_app" || t == "open_app" || t == "launch_app" {
        let raw_app = args_or_target
            .get("app")
            .or_else(|| args_or_target.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(&target);
        let app_lower = raw_app.to_lowercase();
        let app_name = if app_lower.contains("word") {
            "WordCraft"
        } else if app_lower.contains("grid") || app_lower.contains("excel") {
            "GridCraft"
        } else if app_lower.contains("pdf") {
            "PdfCraft"
        } else if app_lower.contains("deck") || app_lower.contains("slide") {
            "DeckCraft"
        } else {
            "Document App"
        };
        return if is_finished { format!("Opened {}", app_name) } else { format!("Opening {}", app_name) };
    }

    if t == "question" || t.contains("ask_question") {
        return if is_finished { "Asked clarification question".to_string() } else { "Asking clarification question".to_string() };
    }

    if t == "read" || t == "read_file" || t == "view_file" {
        if !file_name.is_empty() {
            return if is_finished { format!("Explored {}", file_name) } else { format!("Reading {}", file_name) };
        }
        return if is_finished { "Explored workspace".to_string() } else { "Exploring workspace".to_string() };
    }
    if t == "list_dir" || t == "glob" {
        if !file_name.is_empty() {
            return if is_finished { format!("Explored folder {}", file_name) } else { format!("Exploring folder {}", file_name) };
        }
        return if is_finished { "Explored workspace".to_string() } else { "Exploring workspace".to_string() };
    }

    if t.contains("replace") || t == "edit" || t == "edit_file" {
        let name = if file_name.is_empty() { "file" } else { file_name };
        return if is_finished { format!("Edited {}", name) } else { format!("Editing {}", name) };
    }
    if t.contains("write") || t == "create_file" {
        let name = if file_name.is_empty() { "file" } else { file_name };
        return if is_finished { format!("Created {}", name) } else { format!("Writing {}", name) };
    }

    if t.contains("excel") {
        let name = if file_name.is_empty() { "" } else { file_name };
        if t.contains("batch") {
            return if is_finished { format!("Batch updated Excel {}", name).trim().to_string() } else { format!("Batch updating Excel {}", name).trim().to_string() };
        }
        if t.contains("read") || t.contains("view") {
            return if is_finished { format!("Read Excel {}", name).trim().to_string() } else { format!("Reading Excel {}", name).trim().to_string() };
        }
        return if is_finished { format!("Updated Excel {}", name).trim().to_string() } else { format!("Updating Excel {}", name).trim().to_string() };
    }

    if t.contains("word") || t.contains("docx") {
        let name = if file_name.is_empty() { "" } else { file_name };
        if t.contains("read") || t.contains("view") {
            return if is_finished { format!("Read Word {}", name).trim().to_string() } else { format!("Reading Word {}", name).trim().to_string() };
        }
        return if is_finished { format!("Updated Word {}", name).trim().to_string() } else { format!("Updating Word {}", name).trim().to_string() };
    }

    if t == "run_command" || t == "bash" || t == "powershell" {
        let preview: String = target.chars().take(30).collect();
        let cmd = if preview.is_empty() { "command" } else { &preview };
        return if is_finished { format!("Ran {}", cmd) } else { format!("Running {}", cmd) };
    }

    if t.contains("knowledge") || t.contains("memory") {
        if !query_text.is_empty() {
            return if is_finished { format!("Searched knowledge: {}", query_text) } else { format!("Searching knowledge: {}", query_text) };
        }
        return if is_finished { "Searched knowledge base".to_string() } else { "Searching knowledge base".to_string() };
    }
    if t.contains("search") || t.contains("grep") {
        let q = if !query_text.is_empty() { &query_text } else { &target };
        if !q.is_empty() {
            return if is_finished { format!("Searched for {}", q) } else { format!("Searching for {}", q) };
        }
        return if is_finished { "Searched workspace".to_string() } else { "Searching workspace".to_string() };
    }

    let disp = if tool_name.is_empty() { "action" } else { tool_name };
    if !file_name.is_empty() {
        if is_finished { format!("{}: {}", disp, file_name) } else { format!("Running {}: {}", disp, file_name) }
    } else {
        if is_finished { format!("Executed {}", disp) } else { format!("Executing {}", disp) }
    }
}

pub fn map_messages_for_ui(raw_messages: &[Value]) -> Vec<Value> {
    if raw_messages.is_empty() {
        return Vec::new();
    }

    let mut filtered: Vec<&Value> = raw_messages
        .iter()
        .filter(|m| {
            let t = m.get("type").or_else(|| m.get("role")).and_then(|v| v.as_str()).unwrap_or("");
            if matches!(t, "compaction" | "system" | "model-switched" | "plan") {
                return false;
            }
            if m.get("agent").and_then(|v| v.as_str()) == Some("compaction") {
                return false;
            }
            if m.get("mode").and_then(|v| v.as_str()) == Some("compaction") {
                return false;
            }
            if m.get("summary").and_then(|v| v.as_bool()) == Some(true)
                || m.pointer("/info/summary").and_then(|v| v.as_bool()) == Some(true)
            {
                return false;
            }
            true
        })
        .collect();

    filtered.sort_by_key(|m| {
        m.pointer("/time/created")
            .or_else(|| m.get("time_created"))
            .or_else(|| m.pointer("/time/start"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
    });

    let mut individual_messages: Vec<Value> = Vec::with_capacity(filtered.len());

    for (idx, msg) in filtered.iter().enumerate() {
        let raw_type = msg.get("type").or_else(|| msg.get("role")).and_then(|v| v.as_str()).unwrap_or("");
        let role = if raw_type == "user" { "user" } else { "assistant" };

        let mut content = String::new();
        let mut reasoning = String::new();
        let mut execution_steps: Vec<Value> = Vec::new();
        let mut thought_sec: Option<u64> = None;
        let mut thought_ms: Option<u64> = None;
        let mut parts: Vec<Value> = Vec::new();

        if let Some(s) = msg.get("content").and_then(|v| v.as_str()) {
            content = s.to_string();
        } else if let Some(s) = msg.get("text").and_then(|v| v.as_str()) {
            content = s.to_string();
        } else if let Some(arr) = msg.get("content").and_then(|v| v.as_array()) {
            let mut reasoning_chunks = Vec::new();
            let mut total_reasoning_time = 0u64;

            for p in arr {
                let p_type = p.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if p_type == "reasoning" {
                    if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                        let trimmed = t.trim();
                        if !is_placeholder_reasoning(trimmed)
                            && !reasoning_chunks.iter().any(|existing| existing == trimmed)
                        {
                            reasoning_chunks.push(trimmed.to_string());
                        }
                    }
                    if let (Some(start), Some(end)) = (
                        p.pointer("/time/start").and_then(|v| v.as_u64()),
                        p.pointer("/time/end").and_then(|v| v.as_u64()),
                    ) {
                        if end > start {
                            total_reasoning_time += end - start;
                        }
                    }
                } else if (p_type == "text" || p_type.is_empty()) && p.get("text").is_some() {
                    if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                        content.push_str(t);
                    }
                } else if (p_type == "tool" || p_type == "tool-invocation") && !is_internal_tool_target(p) {
                    let tool_name = p
                        .get("name")
                        .or_else(|| p.get("tool"))
                        .or_else(|| p.pointer("/toolInvocation/toolName"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("action");
                    let input = p
                        .pointer("/state/input")
                        .or_else(|| p.get("input"))
                        .or_else(|| p.get("args"))
                        .unwrap_or(&Value::Null);
                    let is_error = p.pointer("/state/status").and_then(|v| v.as_str()) == Some("error")
                        || p.get("error").is_some();
                    let status = if is_error {
                        "failed"
                    } else if p.pointer("/state/status").and_then(|v| v.as_str()) == Some("running") {
                        "running"
                    } else {
                        "completed"
                    };
                    let output = p
                        .pointer("/state/output")
                        .or_else(|| p.pointer("/state/content/0/text"))
                        .or_else(|| p.pointer("/state/structured"))
                        .or_else(|| p.get("output"))
                        .or_else(|| p.get("result"))
                        .unwrap_or(&Value::Null);
                    let label = format_tool_step_label(tool_name, input, status == "completed");
                    execution_steps.push(json!({
                        "id": format!("tool-{}-{}", idx, execution_steps.len()),
                        "label": label,
                        "status": status,
                        "iconType": "tool",
                        "toolName": tool_name,
                        "input": input,
                        "output": output,
                    }));
                }
            }

            if !reasoning_chunks.is_empty() {
                reasoning = reasoning_chunks.join("\n\n");
            }
            if total_reasoning_time > 0 {
                thought_ms = Some(total_reasoning_time);
                thought_sec = Some((total_reasoning_time / 1000).max(1));
            }
        }

        if role == "assistant" && thought_sec.is_none() {
            let start = msg.pointer("/time/created")
                .or_else(|| msg.get("time_created"))
                .or_else(|| msg.pointer("/time/start"))
                .and_then(|v| v.as_u64());
            let end = msg.pointer("/time/completed")
                .or_else(|| msg.pointer("/time/updated"))
                .or_else(|| msg.get("time_updated"))
                .or_else(|| msg.pointer("/time/end"))
                .and_then(|v| v.as_u64());
            if let (Some(s), Some(e)) = (start, end) {
                if e > s {
                    let dur = e - s;
                    thought_ms = Some(dur);
                    thought_sec = Some((dur / 1000).max(1));
                } else {
                    thought_ms = Some(488);
                    thought_sec = Some(1);
                }
            }
        }

        let (cleaned_content, extracted_thoughts) = clean_reasoning_tags(&content);
        let useful_thoughts: Vec<String> = extracted_thoughts
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !is_placeholder_reasoning(t))
            .collect();
        if !useful_thoughts.is_empty() {
            if !reasoning.is_empty() {
                reasoning.push_str("\n\n");
            }
            reasoning.push_str(&useful_thoughts.join("\n\n"));
        }
        content = cleaned_content;
        if role == "assistant" && content.trim().is_empty() {
            if let Some(err_str) = msg
                .pointer("/error/message")
                .or_else(|| msg.get("error").and_then(|e| e.as_str().map(|_| e)))
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                content = if err_str.starts_with("Error from AI provider:") {
                    err_str.to_string()
                } else {
                    format!("Error from AI provider: {}", err_str)
                };
            }
        }

        if role == "assistant" {
            if !reasoning.is_empty() {
                parts.push(json!({
                    "type": "thought",
                    "text": reasoning.trim(),
                    "durationSec": thought_sec,
                    "durationMs": thought_ms,
                }));
            }
            for step in &execution_steps {
                parts.push(json!({
                    "type": "tool",
                    "step": step,
                }));
            }
            if !content.is_empty() {
                parts.push(json!({
                    "type": "text",
                    "text": content.trim(),
                }));
            }
        }

        let mid = msg
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("{}-{}-{}", role, idx, crate::paths::now_ms()));

        let files_val = msg
            .get("files")
            .or_else(|| msg.pointer("/data/files"))
            .or_else(|| msg.get("attachments"))
            .and_then(|v| v.as_array())
            .filter(|arr| !arr.is_empty())
            .map(|arr| {
                arr.iter()
                    .map(|f| {
                        json!({
                            "name": f.get("name").or_else(|| f.get("filename")),
                            "uri": f.get("uri").or_else(|| f.get("url")),
                            "mime": f.get("mime").or_else(|| f.get("mediaType")),
                            "description": f.get("description"),
                        })
                    })
                    .collect::<Vec<Value>>()
            });

        let created_at = msg
            .get("createdAt")
            .or_else(|| msg.pointer("/time/created"))
            .and_then(|v| v.as_u64());
        let time_label = created_at.and_then(|ms| {
            use chrono::TimeZone as _;
            chrono::Local
                .timestamp_millis_opt(ms as i64)
                .single()
                .map(|dt| dt.format("%H.%M").to_string())
        });

        individual_messages.push(json!({
            "id": mid,
            "role": role,
            "content": content,
            "reasoning": if reasoning.is_empty() { Value::Null } else { Value::String(reasoning.trim().to_string()) },
            "executionSteps": if execution_steps.is_empty() { Value::Null } else { json!(execution_steps) },
            "thoughtSec": thought_sec,
            "thoughtMs": thought_ms,
            "parts": if parts.is_empty() { Value::Null } else { json!(parts) },
            "files": match files_val { Some(f) => json!(f), None => Value::Null },
            "createdAt": created_at,
            "timeLabel": time_label,
            "summary": false,
            "isRustMapped": true,
        }));
    }

    let mut merged: Vec<Value> = Vec::with_capacity(individual_messages.len());
    for m in individual_messages {
        let is_asst = m.get("role").and_then(|v| v.as_str()) == Some("assistant");
        let last_is_asst = merged
            .last()
            .and_then(|last| last.get("role").and_then(|v| v.as_str()))
            == Some("assistant");

        if is_asst && last_is_asst {
            let last = merged.last_mut().unwrap();
            let new_content = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
            if !new_content.is_empty() {
                let existing = last.get("content").and_then(|v| v.as_str()).unwrap_or("");
                let combined = if existing.is_empty() {
                    new_content.to_string()
                } else {
                    format!("{}\n\n{}", existing, new_content)
                };
                last["content"] = Value::String(combined);
            }

            let new_reasoning = m.get("reasoning").and_then(|v| v.as_str()).unwrap_or("");
            if !new_reasoning.is_empty() {
                let existing_reasoning = last
                    .get("reasoning")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if existing_reasoning.is_empty() {
                    last["reasoning"] = Value::String(new_reasoning.to_string());
                } else {
                    let mut seen = HashSet::new();
                    for para in existing_reasoning.split("\n\n") {
                        seen.insert(para.trim());
                    }
                    let mut combined = existing_reasoning.to_string();
                    for para in new_reasoning.split("\n\n") {
                        let trimmed = para.trim();
                        if !trimmed.is_empty() && !seen.contains(trimmed) {
                            seen.insert(trimmed);
                            combined.push_str("\n\n");
                            combined.push_str(trimmed);
                        }
                    }
                    last["reasoning"] = Value::String(combined);
                }
            }

            if let Some(new_steps) = m.get("executionSteps").and_then(|v| v.as_array()) {
                if let Some(old_steps) = last
                    .get_mut("executionSteps")
                    .and_then(|v| v.as_array_mut())
                {
                    old_steps.extend(new_steps.clone());
                } else {
                    last["executionSteps"] = json!(new_steps);
                }
            }

            if let Some(new_parts) = m.get("parts").and_then(|v| v.as_array()) {
                if let Some(old_parts) = last.get_mut("parts").and_then(|v| v.as_array_mut()) {
                    old_parts.extend(new_parts.clone());
                } else {
                    last["parts"] = json!(new_parts);
                }
            }

            last["id"] = m["id"].clone();
        } else {
            merged.push(m);
        }
    }

    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_closed_and_unclosed_thinking_tags() {
        let raw = "Halo! <think>Menganalisis file dokumen...</think> Ini laporannya.";
        let (clean, thoughts) = clean_reasoning_tags(raw);
        assert_eq!(clean, "Halo!  Ini laporannya.");
        assert_eq!(thoughts.len(), 1);
        assert_eq!(thoughts[0], "Menganalisis file dokumen...");

        let unclosed = "Langkah awal. <think>Memproses kalkulasi total";
        let (clean2, thoughts2) = clean_reasoning_tags(unclosed);
        assert_eq!(clean2, "Langkah awal.");
        assert_eq!(thoughts2.len(), 1);
        assert_eq!(thoughts2[0], "Memproses kalkulasi total");
    }

    #[test]
    fn formats_antigravity_step_labels() {
        let label1 = format_tool_step_label(
            "read_file",
            &json!({ "filePath": "laporan_keuangan.xlsx" }),
            true,
        );
        assert_eq!(label1, "Explored laporan_keuangan.xlsx");

        let label2 = format_tool_step_label(
            "open_document_app",
            &json!({ "app": "gridcraft" }),
            false,
        );
        assert_eq!(label2, "Opening GridCraft");

        let label3 = format_tool_step_label(
            "pos_search_product",
            &json!({ "query": "Kopi Susu" }),
            true,
        );
        assert_eq!(label3, "Searched catalog: Kopi Susu");
    }

    #[test]
    fn detects_internal_tool_targets() {
        assert!(is_internal_tool_target(&json!({ "path": ".arunika/tasks.json" })));
        assert!(is_internal_tool_target(&json!({ "filePath": "docs/ARUNIKA.md" })));
        assert!(!is_internal_tool_target(&json!({ "filePath": "src/App.tsx" })));
    }

    #[test]
    fn preserves_attached_files_in_ui_mapper() {
        let raw = vec![json!({
            "id": "msg_1",
            "role": "user",
            "text": "ekstrak isinya",
            "files": [{
                "name": "screenshot.png",
                "uri": "data:image/png;base64,iVBORw0KGgo=",
                "mime": "image/png"
            }],
            "time": { "created": 1000 }
        })];
        let mapped = map_messages_for_ui(&raw);
        assert_eq!(mapped.len(), 1);
        let files = mapped[0].get("files").and_then(|v| v.as_array()).expect("files should be mapped");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].get("name").and_then(|v| v.as_str()), Some("screenshot.png"));
        assert_eq!(files[0].get("uri").and_then(|v| v.as_str()), Some("data:image/png;base64,iVBORw0KGgo="));
    }

    #[test]
    fn maps_assistant_error_object_when_content_is_empty() {
        let raw = vec![json!({
            "id": "msg_err",
            "role": "assistant",
            "error": { "type": "provider.auth", "message": "Codex CLI credentials not found." },
            "time": { "created": 1000 }
        })];
        let mapped = map_messages_for_ui(&raw);
        assert_eq!(mapped.len(), 1);
        assert_eq!(
            mapped[0].get("content").and_then(|v| v.as_str()),
            Some("Error from AI provider: Codex CLI credentials not found.")
        );
    }

    #[test]
    fn computes_duration_from_completed_and_formats_time_label() {
        let raw = vec![json!({
            "id": "msg_done",
            "role": "assistant",
            "content": [{ "type": "text", "text": "Selesai" }],
            "time": { "created": 1_797_708_325_876u64, "completed": 1_797_708_328_741u64 }
        })];
        let mapped = map_messages_for_ui(&raw);
        assert_eq!(mapped[0].get("thoughtMs").and_then(|v| v.as_u64()), Some(2865));
        assert_eq!(mapped[0].get("thoughtSec").and_then(|v| v.as_u64()), Some(2));
        let lbl = mapped[0].get("timeLabel").and_then(|v| v.as_str()).unwrap_or("");
        assert_eq!(lbl.len(), 5);
        assert_eq!(lbl.as_bytes()[2], b'.');
    }

    #[test]
    fn merges_execution_steps_across_consecutive_assistant_turns() {
        let raw = vec![
            json!({
                "id": "a1",
                "role": "assistant",
                "content": [{
                    "type": "tool",
                    "name": "bash",
                    "state": {
                        "status": "completed",
                        "input": { "command": "python .arunika/scratch/read_rows3.py" },
                        "output": "rows=42"
                    }
                }],
                "time": { "created": 1000 }
            }),
            json!({
                "id": "a2",
                "role": "assistant",
                "content": [{ "type": "text", "text": "Selesai membaca baris." }],
                "time": { "created": 2000 }
            }),
        ];
        let mapped = map_messages_for_ui(&raw);
        assert_eq!(mapped.len(), 1);
        let steps = mapped[0]
            .get("executionSteps")
            .and_then(|v| v.as_array())
            .expect("executionSteps must survive assistant message merge");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].get("toolName").and_then(|v| v.as_str()), Some("bash"));
        assert_eq!(steps[0].get("output").and_then(|v| v.as_str()), Some("rows=42"));
    }

    #[test]
    fn skips_placeholder_ellipsis_and_deduplicates_reasoning_chunks() {
        let raw = vec![json!({
            "id": "m1",
            "role": "assistant",
            "content": [
                { "type": "reasoning", "text": "..." },
                { "type": "reasoning", "text": "  ...  " },
                { "type": "reasoning", "text": "Mengecek kolom Y4." },
                { "type": "reasoning", "text": "Mengecek kolom Y4." },
                { "type": "text", "text": "Sudah diisi." }
            ]
        })];
        let mapped = map_messages_for_ui(&raw);
        assert_eq!(mapped.len(), 1);
        assert_eq!(
            mapped[0].get("reasoning").and_then(|v| v.as_str()),
            Some("Mengecek kolom Y4.")
        );
    }
}

