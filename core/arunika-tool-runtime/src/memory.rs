use arunika_contracts::memory::{
    append_daily_log, apply_memory_mutation, compact_memory_file, load_agents_md_corpus,
    memory_file_path, memory_status_json, search_memory_bm25, MemoryTarget,
};
use serde_json::{json, Value};

pub fn memory_search_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "memory_search",
            "description": "Search curated memory (SOUL.md, USER.md, MEMORY.md) and daily logs (memory/YYYY-MM-DD.md) using local BM25 keyword ranking.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Keywords or exact error/file/topic phrase to search."
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of ranked hits to return (default 8)."
                    }
                },
                "required": ["query"]
            }
        }
    })
}

pub fn execute_memory_search(workspace_dir: &str, arguments: &Value) -> Value {
    let query = arguments
        .get("query")
        .or_else(|| arguments.get("q"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if query.is_empty() {
        return json!({ "ok": false, "error": "Search query is required." });
    }
    let limit = arguments
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(8)
        .clamp(1, 30) as usize;
    let hits = search_memory_bm25(workspace_dir, query, limit);
    json!({
        "ok": true,
        "query": query,
        "count": hits.len(),
        "results": hits
    })
}

pub fn memory_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "memory",
            "description": "Manage persistent curated memory (USER.md global profile, MEMORY.md workspace notes, SOUL.md optional persona) with strict character caps, or append raw notes to today's daily log.",
            "parameters": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["add", "patch", "replace", "remove", "log", "read", "compact"],
                        "description": "Memory operation to perform."
                    },
                    "target": {
                        "type": "string",
                        "enum": ["workspace", "user", "soul"],
                        "description": "Memory layer target. Defaults to workspace (MEMORY.md)."
                    },
                    "content": {
                        "type": "string",
                        "description": "Concise single-line imperative entry for add/replace/log."
                    },
                    "old_text": {
                        "type": "string",
                        "description": "Existing text substring to match for replace/remove."
                    }
                },
                "required": ["action"]
            }
        }
    })
}

pub fn execute_memory(workspace_dir: &str, arguments: &Value) -> Value {
    let action = arguments
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("read")
        .trim()
        .to_ascii_lowercase();
    let target_raw = arguments
        .get("target")
        .and_then(|v| v.as_str())
        .unwrap_or("workspace");
    let Some(target) = MemoryTarget::parse(target_raw) else {
        return json!({ "error": format!("Invalid memory target '{}'. Use workspace, user, or soul.", target_raw) });
    };

    if action == "read" {
        return memory_status_json(workspace_dir, target);
    }
    if action == "log" {
        let text = arguments
            .get("content")
            .or_else(|| arguments.get("text"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        return match append_daily_log(workspace_dir, text) {
            Ok(path) => json!({
                "ok": true,
                "action": "log",
                "path": path.to_string_lossy().to_string(),
                "message": "Appended note to today's daily memory log."
            }),
            Err(e) => json!({ "ok": false, "error": e }),
        };
    }

    let path = match memory_file_path(workspace_dir, target) {
        Ok(p) => p,
        Err(e) => return json!({ "ok": false, "error": e }),
    };

    if action == "compact" {
        return match compact_memory_file(&path, target.budget()) {
            Ok((before, after, msg)) => json!({
                "ok": true,
                "action": "compact",
                "target": target.as_str(),
                "beforeChars": before,
                "afterChars": after,
                "maxChars": target.budget(),
                "message": msg
            }),
            Err(e) => json!({ "ok": false, "error": e }),
        };
    }

    let content = arguments
        .get("content")
        .or_else(|| arguments.get("text"))
        .and_then(|v| v.as_str());
    let old_text = arguments
        .get("old_text")
        .or_else(|| arguments.get("oldText"))
        .and_then(|v| v.as_str());
    let agents_text = load_agents_md_corpus(workspace_dir);

    match apply_memory_mutation(&path, target, &agents_text, &action, content, old_text) {
        Ok(res) => serde_json::to_value(res).unwrap_or_else(|_| json!({ "ok": true })),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_tool_add_read_replace_remove_and_log() {
        let ws = std::env::temp_dir().join(format!(
            "arunika-tool-mem-{}",
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(&ws).unwrap();
        let ws_str = ws.to_string_lossy().to_string();

        let add = execute_memory(
            &ws_str,
            &json!({ "action": "add", "target": "workspace", "content": "Keep reports in Bahasa Indonesia." }),
        );
        assert_eq!(add["ok"], true);

        let read = execute_memory(&ws_str, &json!({ "action": "read", "target": "workspace" }));
        assert!(read["content"].as_str().unwrap_or("").contains("Bahasa Indonesia"));

        let rep = execute_memory(
            &ws_str,
            &json!({ "action": "replace", "target": "workspace", "old_text": "Bahasa Indonesia", "content": "Write executive summaries in concise Indonesian." }),
        );
        assert_eq!(rep["ok"], true);

        let log = execute_memory(
            &ws_str,
            &json!({ "action": "log", "content": "Reviewed Q4 workbook formulas." }),
        );
        assert_eq!(log["ok"], true);

        let rm = execute_memory(
            &ws_str,
            &json!({ "action": "remove", "target": "workspace", "old_text": "concise Indonesian" }),
        );
        assert_eq!(rm["ok"], true);

        let _ = std::fs::remove_dir_all(&ws);
    }
}
