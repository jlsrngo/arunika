use crate::arunika::memory::{
    clip_with_budget, format_knowledge_index, KNOWLEDGE_INDEX_CHAR_BUDGET,
    WORKSPACE_MEMORY_CHAR_BUDGET,
};
use crate::LlmRuntime;
use arunika_contracts::paths::now_ms;
use serde_json::{json, Value};

pub(super) struct TurnContext {
    pub(super) sys_prompt: String,
    pub(super) chat_messages: Vec<Value>,
    pub(super) user_turn_msg: Value,
}

pub(super) fn prepare_turn_context(
    rt: &LlmRuntime,
    session_id: &str,
    workspace_dir: &str,
    provider_id: &str,
    model_id: &str,
    agent: &crate::session::agent::ResolvedAgent,
    history: &[Value],
    prompt_text: &str,
    files: Option<&Value>,
) -> TurnContext {
    let base_prompt_template = agent
        .prompt
        .clone()
        .unwrap_or_else(|| crate::session::agent::select_model_prompt(provider_id, model_id));
    let now = chrono::Local::now();
    let today_date_str = now.format("%Y-%m-%d").to_string();
    let day_of_week = now.format("%A").to_string();
    let current_time_str = now.format("%H:%M").to_string();
    let current_tz_str = now.format("%:z").to_string();

    let mut sys_prompt = format!(
        "{}\n\nHere is some useful information about the environment you are running in:\n\
        <env>\n\
          Working directory: {}\n\
          Platform: {}\n\
          Today's date: {} ({})\n\
        </env>",
        base_prompt_template.trim(),
        workspace_dir,
        std::env::consts::OS,
        today_date_str,
        day_of_week
    );

    let mut instruction_sources = std::collections::BTreeMap::new();
    instruction_sources.insert(
        "core/date".to_string(),
        format!("{} ({})", today_date_str, day_of_week),
    );

    if let Some(doc_block) = rt.host().workspace_documents_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&doc_block);
        instruction_sources.insert("core/workspace_documents".to_string(), doc_block);
    }

    if let Some(skills_block) = rt
        .tools()
        .available_skills_block(workspace_dir)
        .or_else(|| rt.host().available_skills_block(workspace_dir))
    {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&skills_block);
        instruction_sources.insert("core/skills".to_string(), skills_block);
    }

    if let Some(instr_block) = crate::session::instructions::render_instructions_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&instr_block);
        instruction_sources.insert("core/instructions".to_string(), instr_block);
    }

    if let Some(mcp_block) = rt.tools().mcp_instructions_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&mcp_block);
        instruction_sources.insert("core/mcp".to_string(), mcp_block);
    }

    if let Some(soul) = rt.get_soul_prompt() {
        sys_prompt.push_str(&format!(
            "\n\n<soul source=\"~/.arunika/memories/SOUL.md\">\n{}\n</soul>",
            soul
        ));
        instruction_sources.insert("core/soul".to_string(), soul);
    }

    if let Some(user_mem) = rt.get_user_memory() {
        sys_prompt.push_str(&format!(
            "\n\n<user_memory source=\"~/.arunika/memories/USER.md\">\n{}\n</user_memory>",
            user_mem
        ));
        instruction_sources.insert("core/user_memory".to_string(), user_mem);
    }

    let living_mem = rt.get_living_memory_for_workspace(workspace_dir);
    if !living_mem.trim().is_empty() {
        let bounded_mem = clip_with_budget(&living_mem, WORKSPACE_MEMORY_CHAR_BUDGET);
        sys_prompt.push_str(&format!(
            "\n\n<living_memory source=\".arunika/MEMORY.md\" workspace=\"{}\">\n{}\n</living_memory>",
            workspace_dir, bounded_mem
        ));
        instruction_sources.insert("core/living_memory".to_string(), bounded_mem);
    }

    let active_kn = rt.host().active_knowledge(workspace_dir);
    if let Some(index_text) = format_knowledge_index(&active_kn, KNOWLEDGE_INDEX_CHAR_BUDGET) {
        sys_prompt.push_str(&format!(
            "\n\n<knowledge_index>\n{}\nUse search/read tools only when full note contents are needed.\n</knowledge_index>",
            index_text
        ));
        instruction_sources.insert("core/knowledge_index".to_string(), index_text);
    }

    sys_prompt.push_str("\n\n");
    sys_prompt.push_str(GRAPH_GUIDANCE_BLOCK);
    if let Some(graph_summary) = format_workspace_graph_summary(workspace_dir, 800) {
        sys_prompt.push_str(&format!(
            "\n\n<workspace_graph>\n{}\n</workspace_graph>",
            graph_summary
        ));
        instruction_sources.insert("core/workspace_graph".to_string(), graph_summary);
    }

    let prev_hashes: std::collections::BTreeMap<String, String> = rt.with_store(|store| {
        store
            .sessions
            .get(session_id)
            .and_then(|s| s.get("instructionHashes"))
            .and_then(|v| v.as_object())
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    });
    let had_prev_hashes = !prev_hashes.is_empty();
    let delta = crate::session::instruction_delta::compute_instruction_delta(
        &instruction_sources,
        &prev_hashes,
    );
    rt.with_store(|store| {
        if let Some(s) = store.sessions.get_mut(session_id) {
            s["instructionHashes"] = json!(delta.hashes);
            rt.save_store(store);
        }
    });

    let prev_agent = history
        .iter()
        .rev()
        .find_map(|m| m.get("agent").and_then(|v| v.as_str()));
    let mut turn_reminders = vec![format!(
        "Current local date & time: {} ({}) {} UTC{}",
        today_date_str, day_of_week, current_time_str, current_tz_str
    )];
    if had_prev_hashes {
        if let Some(delta_text) = crate::session::instruction_delta::format_instruction_delta(&delta) {
            turn_reminders.push(delta_text);
        }
    }
    if let Some(transition) =
        crate::session::instruction_delta::agent_transition_text(&agent.name, prev_agent)
    {
        turn_reminders.push(transition);
    }
    if let Some(reminder) =
        crate::session::agent::plan_reminder_for_turn(&agent.name, prev_agent, provider_id, model_id)
    {
        turn_reminders.push(strip_reminder_tags(reminder));
    }

    let mut pruned_history = history.to_vec();
    let pruned_count = crate::session::compaction::prune_tool_outputs(&mut pruned_history, now_ms());
    if pruned_count > 0 {
        arunika_contracts::paths::log_engine(
            "session",
            &format!("✂️ Pruned {} old tool outputs to preserve context", pruned_count),
        );
    }

    let (effective_history, was_compacted) =
        crate::session::compaction::compact_session_history_with_subagents(
            rt,
            &pruned_history,
            crate::session::compaction::DEFAULT_CONTEXT_WINDOW,
            session_id,
        );
    if was_compacted {
        arunika_contracts::paths::log_engine(
            "session",
            &format!(
                "📦 Session context compacted: {} turns summarized to preserve context window",
                history.len()
            ),
        );
        rt.emit_event(
            workspace_dir,
            "session.compacted",
            json!({
                "sessionID": session_id,
                "originalTurns": history.len(),
                "compactedTurns": effective_history.len()
            }),
        );
    }

    let mut chat_messages = build_chat_messages_from_history(&sys_prompt, &effective_history);
    let mut ocr_transcriptions: Vec<String> = Vec::new();
    let mut image_urls: Vec<String> = Vec::new();

    if let Some(files_arr) = files.and_then(|f| f.as_array()) {
        for file_item in files_arr {
            let file_name = file_item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("attached_image.png");
            let uri = file_item
                .get("uri")
                .or_else(|| file_item.get("url"))
                .and_then(|v| v.as_str())
                .unwrap_or("");

            if uri.starts_with("data:image/") {
                let normalized_uri = rt
                    .tools()
                    .normalize_image_data_url(uri)
                    .unwrap_or_else(|_| uri.to_string());
                image_urls.push(normalized_uri.clone());
                if let Some(comma_pos) = normalized_uri.find(',') {
                    let b64_raw = &normalized_uri[comma_pos + 1..];
                    let clean_b64: String = b64_raw.chars().filter(|c| !c.is_whitespace()).collect();
                    use base64::prelude::*;
                    if let Ok(bytes) = BASE64_STANDARD.decode(&clean_b64) {
                        let scratch_dir = arunika_contracts::paths::arunika_dot_dir().join("scratch");
                        let _ = std::fs::create_dir_all(&scratch_dir);
                        let clean_name = file_name.replace(|c: char| !c.is_alphanumeric() && c != '.' && c != '_', "_");
                        let direct_alias = scratch_dir.join(&clean_name);
                        let _ = std::fs::write(&direct_alias, &bytes);
                        let img_path = scratch_dir.join(format!("attached_{}_{}", now_ms(), clean_name));
                        if std::fs::write(&img_path, &bytes).is_ok() {
                            arunika_contracts::paths::log_engine(
                                "ocr",
                                &format!("📸 Processing attached image '{}' via Windows native OCR", img_path.display()),
                            );
                            match rt
                                .tools()
                                .run_native_ocr(&img_path)
                                .or_else(|_| rt.host().run_native_ocr(&img_path))
                            {
                                Ok(text) if !text.trim().is_empty() => {
                                    arunika_contracts::paths::log_engine(
                                        "ocr",
                                        &format!("🔍 OCR recognized {} chars from '{}'", text.len(), file_name),
                                    );
                                    ocr_transcriptions.push(format!(
                                        "[Attached Image: {} (Native OCR Transcribed Content)]:\n\"\"\"\n{}\n\"\"\"",
                                        file_name,
                                        text.trim()
                                    ));
                                }
                                Ok(_) => {
                                    arunika_contracts::paths::log_engine(
                                        "ocr",
                                        &format!("ℹ️ OCR completed for '{}' (no text detected)", file_name),
                                    );
                                }
                                Err(err) => {
                                    arunika_contracts::paths::log_engine(
                                        "ocr",
                                        &format!("⚠️ OCR failed for '{}': {}", file_name, err),
                                    );
                                }
                            }
                        }
                    }
                }
            } else if !uri.is_empty() {
                if let Some((candidate, data_url)) = local_image_to_data_url(uri, workspace_dir) {
                    let normalized_uri = rt
                        .tools()
                        .normalize_image_data_url(&data_url)
                        .unwrap_or(data_url);
                    image_urls.push(normalized_uri);
                    if let Ok(text) = rt
                        .tools()
                        .run_native_ocr(&candidate)
                        .or_else(|_| rt.host().run_native_ocr(&candidate))
                    {
                        if !text.trim().is_empty() {
                            ocr_transcriptions.push(format!(
                                "[Attached Image: {} (Native OCR Transcribed Content)]:\n\"\"\"\n{}\n\"\"\"",
                                file_name,
                                text.trim()
                            ));
                        }
                    }
                }
            }
        }
    }

    let mut mentioned_files_context = Vec::new();
    for word in prompt_text.split_whitespace() {
        if let Some(m) = word.strip_prefix('@') {
            let clean_m = m.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '_' && c != '-');
            if !clean_m.is_empty() {
                let candidate = std::path::Path::new(workspace_dir).join(clean_m);
                if candidate.is_file() {
                    if let Ok(content) = std::fs::read_to_string(&candidate) {
                        let snippet: String = content.chars().take(8000).collect();
                        mentioned_files_context.push(format!(
                            "[Explicitly Mentioned Workspace File: {}]:\n\"\"\"\n{}\n\"\"\"",
                            clean_m, snippet.trim()
                        ));
                    } else {
                        mentioned_files_context.push(format!(
                            "[Explicitly Mentioned Workspace File: {} (binary document present in active folder)]",
                            clean_m
                        ));
                    }
                }
            }
        }
    }

    let mut context_additions = Vec::new();
    if !ocr_transcriptions.is_empty() {
        context_additions.extend(ocr_transcriptions);
    }
    if !mentioned_files_context.is_empty() {
        context_additions.extend(mentioned_files_context);
    }

    let base_user_text = if !context_additions.is_empty() {
        format!("{}\n\n{}", prompt_text, context_additions.join("\n\n"))
    } else {
        prompt_text.to_string()
    };
    let enriched_user_text = format!(
        "{}\n\n<system-reminder>\n{}\n</system-reminder>",
        base_user_text,
        turn_reminders.join("\n\n")
    );

    let user_turn_msg = if !image_urls.is_empty() {
        let mut user_parts = vec![json!({ "type": "text", "text": enriched_user_text })];
        for img_url in &image_urls {
            user_parts.push(json!({
                "type": "image_url",
                "image_url": { "url": img_url }
            }));
        }
        json!({ "role": "user", "content": user_parts })
    } else {
        json!({ "role": "user", "content": enriched_user_text })
    };
    chat_messages.push(user_turn_msg.clone());
    TurnContext {
        sys_prompt,
        chat_messages,
        user_turn_msg,
    }
}

pub(super) fn strip_reminder_tags(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("<system-reminder>")
        .trim_end_matches("</system-reminder>")
        .trim()
        .to_string()
}

fn image_mime_for_path(path: &str) -> Option<&'static str> {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())?
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

pub(super) fn local_image_to_data_url(
    uri: &str,
    workspace_dir: &str,
) -> Option<(std::path::PathBuf, String)> {
    const MAX_IMAGE_BYTES: u64 = 15 * 1024 * 1024;
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return None;
    }
    let stripped = if let Some(rest) = trimmed.strip_prefix("file:///") {
        if rest.as_bytes().get(1) == Some(&b':') {
            rest.to_string()
        } else {
            format!("/{rest}")
        }
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        rest.to_string()
    } else {
        trimmed.to_string()
    };
    let mime = image_mime_for_path(&stripped)?;
    let raw_path = std::path::Path::new(&stripped);
    let candidate = if raw_path.is_absolute() || workspace_dir.is_empty() {
        raw_path.to_path_buf()
    } else {
        std::path::Path::new(workspace_dir).join(raw_path)
    };
    let meta = std::fs::metadata(&candidate).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let bytes = std::fs::read(&candidate).ok()?;
    use base64::prelude::*;
    let b64 = BASE64_STANDARD.encode(&bytes);
    Some((candidate, format!("data:{mime};base64,{b64}")))
}

pub(super) fn build_chat_messages_from_history(sys_prompt: &str, effective_history: &[Value]) -> Vec<Value> {
    let mut chat_messages = vec![json!({ "role": "system", "content": sys_prompt })];
    let start_idx = effective_history
        .iter()
        .rposition(|m| {
            m.get("type").and_then(|v| v.as_str()) == Some("compaction")
                || m.pointer("/info/compacted").and_then(|v| v.as_bool()) == Some(true)
        })
        .unwrap_or(0);
    for m in &effective_history[start_idx..] {
        let mtype = m.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if mtype == "synthetic" || mtype == "compaction" {
            let txt = m.get("text").and_then(|v| v.as_str()).unwrap_or("");
            if !txt.is_empty() {
                chat_messages.push(json!({ "role": "system", "content": txt }));
            }
        } else if mtype == "user" {
            let txt = m.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let mut hist_parts = Vec::new();
            if let Some(f_arr) = m.get("files").and_then(|v| v.as_array()) {
                for f_item in f_arr {
                    if let Some(u) = f_item
                        .get("uri")
                        .or_else(|| f_item.get("url"))
                        .and_then(|v| v.as_str())
                    {
                        if u.starts_with("data:image/") {
                            hist_parts.push(json!({
                                "type": "image_url",
                                "image_url": { "url": u }
                            }));
                        } else if let Some((_, data_url)) = local_image_to_data_url(u, "") {
                            hist_parts.push(json!({
                                "type": "image_url",
                                "image_url": { "url": data_url }
                            }));
                        }
                    }
                }
            }
            if !hist_parts.is_empty() {
                let mut combined = vec![json!({ "type": "text", "text": txt })];
                combined.extend(hist_parts);
                chat_messages.push(json!({ "role": "user", "content": combined }));
            } else {
                chat_messages.push(json!({ "role": "user", "content": txt }));
            }
        } else if mtype == "assistant" {
            let parts = m.get("content").and_then(|v| v.as_array());
            let mut tool_calls = Vec::new();
            let mut tool_results = Vec::new();
            let mut text_parts = Vec::new();

            if let Some(arr) = parts {
                for p in arr {
                    let ptype = p.get("type").and_then(|t| t.as_str()).unwrap_or("");
                    if ptype == "text" {
                        if let Some(t) = p.get("text").and_then(|s| s.as_str()) {
                            text_parts.push(t);
                        }
                    } else if ptype == "tool" {
                        let cid = p.get("id").and_then(|v| v.as_str()).unwrap_or("call_0");
                        let fn_name = p.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
                        let input_val = p.pointer("/state/input").cloned().unwrap_or_else(|| json!({}));
                        let out_str = if p.pointer("/state/time/compacted").is_some() {
                            "[Old tool result content cleared]".to_string()
                        } else {
                            p.pointer("/state/content/0/text")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                                .or_else(|| {
                                    p.pointer("/state/structured")
                                        .map(|v| serde_json::to_string(v).unwrap_or_default())
                                })
                                .unwrap_or_else(|| "{}".to_string())
                        };

                        tool_calls.push(json!({
                            "id": cid,
                            "type": "function",
                            "function": {
                                "name": fn_name,
                                "arguments": serde_json::to_string(&input_val).unwrap_or_else(|_| "{}".to_string())
                            }
                        }));

                        tool_results.push(json!({
                            "role": "tool",
                            "tool_call_id": cid,
                            "name": fn_name,
                            "content": out_str
                        }));
                    }
                }
            }

            let mut clean_txt = text_parts.join("");
            if clean_txt.starts_with("[Tools executed in this past turn:") {
                if let Some(pos) = clean_txt.find("]\n") {
                    clean_txt = clean_txt[pos + 2..].to_string();
                } else if let Some(pos) = clean_txt.find(']') {
                    clean_txt = clean_txt[pos + 1..].trim_start().to_string();
                }
            }

            if !tool_calls.is_empty() {
                chat_messages.push(json!({
                    "role": "assistant",
                    "content": Value::Null,
                    "tool_calls": tool_calls
                }));
                for tr in tool_results {
                    chat_messages.push(tr);
                }
                if !clean_txt.is_empty() {
                    chat_messages.push(json!({
                        "role": "assistant",
                        "content": clean_txt
                    }));
                }
            } else if !clean_txt.is_empty() {
                chat_messages.push(json!({ "role": "assistant", "content": clean_txt }));
            }
        }
    }
    chat_messages
}

pub const GRAPH_GUIDANCE_BLOCK: &str = "<graph_guidance>\n\
Call `graph_report` or `graph_query` before reading many files or running broad workspace searches.\n\
Use `graph_lookup` (`def|callers|callees|importers|outline|tests`) for exact symbol lookups, and `graph_affected` before editing heavily-depended files.\n\
Edges marked `inferred` are hypotheses; verify them in the source file before relying on them.\n\
</graph_guidance>";

pub fn format_workspace_graph_summary(workspace_dir: &str, max_chars: usize) -> Option<String> {
    if workspace_dir.trim().is_empty() {
        return None;
    }
    let path = std::path::Path::new(workspace_dir)
        .join(".arunika")
        .join("graph.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let node_count = val.get("nodes").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    if node_count == 0 {
        return None;
    }
    let edge_count = val.get("edges").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    let cluster_count = val.get("clusters").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    let hubs: Vec<&str> = val
        .get("god_nodes")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).take(5).collect())
        .unwrap_or_default();
    let truncated = val
        .pointer("/meta/truncated")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let orphan_count = val
        .pointer("/meta/orphan_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let orphan_pct = val
        .pointer("/meta/orphan_pct")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let hub_str = if hubs.is_empty() {
        "none".to_string()
    } else {
        hubs.join(", ")
    };
    let text = format!(
        "Nodes: {} | Edges: {} | Clusters: {} | Unconnected: {} ({}%) | Truncated: {}\nTop hubs: {}",
        node_count, edge_count, cluster_count, orphan_count, orphan_pct, truncated, hub_str
    );
    Some(clip_with_budget(&text, max_chars))
}

#[cfg(test)]
mod graph_context_tests {
    use super::*;

    #[test]
    fn graph_guidance_and_summary_respect_budgets_and_stay_stable() {
        assert!(GRAPH_GUIDANCE_BLOCK.chars().count() <= 600);
        assert!(GRAPH_GUIDANCE_BLOCK.contains("graph_report"));
        assert!(GRAPH_GUIDANCE_BLOCK.contains("graph_query"));
        assert!(GRAPH_GUIDANCE_BLOCK.contains("graph_affected"));
        assert!(GRAPH_GUIDANCE_BLOCK.contains("inferred"));

        let ws = std::env::temp_dir().join(format!("arunika-gctx-{}", now_ms()));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(ws.join(".arunika")).unwrap();
        let ws_str = ws.to_string_lossy().to_string();
        assert!(format_workspace_graph_summary(&ws_str, 800).is_none());

        let sample = json!({
            "version": 2,
            "generated_at_ms": 999,
            "nodes": [{ "id": "a" }, { "id": "b" }],
            "edges": [{ "source": "a", "target": "b" }],
            "clusters": [{ "id": 0 }],
            "god_nodes": ["engine.rs", "main.rs"],
            "meta": { "truncated": true, "orphan_count": 1, "orphan_pct": 50 }
        });
        std::fs::write(ws.join(".arunika/graph.json"), sample.to_string()).unwrap();
        let s1 = format_workspace_graph_summary(&ws_str, 800).unwrap();
        let s2 = format_workspace_graph_summary(&ws_str, 800).unwrap();
        assert_eq!(s1, s2);
        assert!(s1.chars().count() <= 800);
        assert!(s1.contains("Truncated: true"));
        assert!(s1.contains("engine.rs"));
        assert!(!s1.contains("999"));
        let _ = std::fs::remove_dir_all(&ws);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_chat_messages_replaces_pruned_tool_output() {
        let history = vec![
            json!({ "type": "user", "text": "check file" }),
            json!({
                "type": "assistant",
                "content": [
                    {
                        "type": "tool",
                        "id": "call_1",
                        "name": "read",
                        "state": {
                            "status": "completed",
                            "input": { "path": "a.rs" },
                            "content": [{ "type": "text", "text": "huge file contents" }],
                            "time": { "compacted": 999 }
                        }
                    },
                    {
                        "type": "tool",
                        "id": "call_2",
                        "name": "read",
                        "state": {
                            "status": "completed",
                            "input": { "path": "b.rs" },
                            "content": [{ "type": "text", "text": "fresh contents" }]
                        }
                    }
                ]
            }),
        ];

        let msgs = build_chat_messages_from_history("sys", &history);
        assert_eq!(msgs[3]["content"], "[Old tool result content cleared]");
        assert_eq!(msgs[4]["content"], "fresh contents");
    }

    #[test]
    fn test_build_chat_messages_slices_at_latest_compaction_summary() {
        let history = vec![
            json!({ "type": "user", "text": "old question 1" }),
            json!({
                "type": "assistant",
                "content": [{ "type": "text", "text": "old answer 1" }]
            }),
            json!({
                "type": "compaction",
                "summary": true,
                "info": { "summary": true, "compacted": true },
                "text": "Summary of earlier turns"
            }),
            json!({ "type": "user", "text": "follow up question" }),
        ];

        let msgs = build_chat_messages_from_history("sys", &history);
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], "sys");
        assert_eq!(msgs[1]["role"], "system");
        assert_eq!(msgs[1]["content"], "Summary of earlier turns");
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(msgs[2]["content"], "follow up question");
    }

    #[test]
    fn test_local_image_to_data_url_and_history_inclusion() {
        let tmp = std::env::temp_dir().join(format!("arunika_ctx_img_{}.PNG", now_ms()));
        let png_header = [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        std::fs::write(&tmp, png_header).expect("write temp image");
        let path_str = tmp.to_string_lossy().to_string();

        let encoded = local_image_to_data_url(&path_str, "").expect("encode local png");
        assert!(encoded.1.starts_with("data:image/png;base64,"));

        let history = vec![json!({
            "type": "user",
            "text": "check this image",
            "files": [{ "name": "shot.PNG", "uri": path_str }]
        })];
        let msgs = build_chat_messages_from_history("sys", &history);
        let parts = msgs[1]["content"].as_array().expect("multimodal parts");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["type"], "text");
        assert_eq!(parts[1]["type"], "image_url");
        assert!(
            parts[1]["image_url"]["url"]
                .as_str()
                .unwrap_or("")
                .starts_with("data:image/png;base64,")
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_clip_with_budget_enforces_limit_without_truncating_short_inputs() {
        assert_eq!(clip_with_budget("  short note  ", 100), "short note");
        let long = "a".repeat(200);
        let clipped = clip_with_budget(&long, 50);
        assert!(clipped.starts_with(&"a".repeat(50)));
        assert!(clipped.contains("truncated to fit context budget"));
    }

    #[test]
    #[ignore]
    fn dump_prompt_audit_matrix() {
        use arunika_contracts::{
            BoxFuture, EventSink, LlmHostContext, NoopEventSink, SessionStoreData,
            ToolExecutionContext, ToolExecutor,
        };
        use std::path::PathBuf;
        use std::sync::{Arc, Mutex};

        struct AuditHost {
            sink: NoopEventSink,
            store: Mutex<SessionStoreData>,
        }

        impl LlmHostContext for AuditHost {
            fn event_sink(&self) -> &dyn EventSink {
                &self.sink
            }
            fn with_session_store(&self, f: &mut dyn FnMut(&mut SessionStoreData)) {
                let mut g = self.store.lock().unwrap_or_else(|e| e.into_inner());
                f(&mut g);
            }
            fn set_active_run(&self, _session_id: &str, _running: bool) {}
            fn is_active_run(&self, _session_id: &str) -> bool {
                false
            }
        }

        struct AuditTools {
            skills_block: Option<String>,
        }

        impl ToolExecutor for AuditTools {
            fn tool_definitions(&self) -> Vec<Value> {
                Vec::new()
            }
            fn repair_tool_args(&self, raw: &str) -> Result<Value, String> {
                serde_json::from_str(raw).map_err(|e| e.to_string())
            }
            fn bound_output(&self, _tool_name: &str, output: &str) -> (String, bool) {
                (output.to_string(), false)
            }
            fn available_skills_block(&self, _workspace_dir: &str) -> Option<String> {
                self.skills_block.clone()
            }
            fn execute<'a>(
                &'a self,
                _ctx: ToolExecutionContext,
                _name: &'a str,
                _args: &'a Value,
            ) -> BoxFuture<'a, Value> {
                Box::pin(async { json!({}) })
            }
        }

        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let ws_dir = repo_root.join("scratch").join("prompt-dump-ws");
        let dump_dir = repo_root.join("scratch").join("prompt-dump");
        let skill_dir = ws_dir.join(".arunika").join("skills").join("invoice-check");
        let _ = std::fs::remove_dir_all(&ws_dir);
        let _ = std::fs::create_dir_all(&skill_dir);
        let _ = std::fs::create_dir_all(&dump_dir);
        std::fs::write(
            ws_dir.join("AGENTS.md"),
            "Always preserve spreadsheet formulas and reply in Indonesian.",
        )
        .unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: invoice-check\ndescription: Verify invoice totals and tax.\n---\nCheck subtotal, tax, and grand total.\n",
        )
        .unwrap();
        std::fs::write(
            ws_dir.join(".arunika").join("MEMORY.md"),
            "- Default currency format: IDR without decimals.",
        )
        .unwrap();

        let skills_block = Some(
            "<available_skills>\n  <skill><name>invoice-check</name><description>Verify invoice totals and tax.</description></skill>\n</available_skills>"
                .to_string(),
        );
        let rt = LlmRuntime::new(
            Arc::new(AuditHost {
                sink: NoopEventSink,
                store: Mutex::new(SessionStoreData::default()),
            }),
            Arc::new(AuditTools { skills_block }),
        );
        let ws_str = ws_dir.to_string_lossy().to_string();

        let pairs = [
            ("anthropic", "claude-sonnet"),
            ("openai", "gpt-5"),
            ("openai", "gpt-4.1"),
            ("google", "gemini-2.5-pro"),
            ("moonshot", "kimi-k2"),
            ("unknown", "model-asing"),
        ];
        let agents = ["build", "plan"];
        let keywords = [
            "open_document_app",
            "excel_com",
            "word_com",
            "ppt_com",
            "Level 1",
            "ArtCraft",
            "[CANVAS]",
            "<think>",
            "foundation models",
            "Current local time",
            "<system-reminder>",
        ];

        println!(
            "SOUL_PRESENT={} USER_MEMORY_PRESENT={}",
            rt.get_soul_prompt().is_some(),
            rt.get_user_memory().is_some()
        );
        for (provider, model) in pairs {
            for agent_name in agents {
                let agent = crate::session::agent::resolve_agent(&ws_str, agent_name);
                let ctx = prepare_turn_context(
                    &rt,
                    "ses_audit",
                    &ws_str,
                    provider,
                    model,
                    &agent,
                    &[],
                    "Summarize invoice.xlsx",
                    None,
                );
                let out_path =
                    dump_dir.join(format!("{}__{}__{}.txt", provider, model, agent_name));
                std::fs::write(&out_path, &ctx.sys_prompt).unwrap();
                let chars = ctx.sys_prompt.chars().count();
                let tokens = crate::session::compaction::estimate_tokens(&ctx.sys_prompt);
                let flags: Vec<&str> = keywords
                    .iter()
                    .map(|kw| if ctx.sys_prompt.contains(kw) { "Y" } else { "N" })
                    .collect();
                println!(
                    "{}__{}__{} | chars={} | est_tokens={} | {}",
                    provider,
                    model,
                    agent_name,
                    chars,
                    tokens,
                    flags.join(" | ")
                );
            }
        }

        let agent = crate::session::agent::resolve_agent(&ws_str, "build");
        let t0_clock = chrono::Local::now().format("%H:%M:%S").to_string();
        let ctx0 = prepare_turn_context(
            &rt,
            "ses_clock",
            &ws_str,
            "unknown",
            "model-asing",
            &agent,
            &[],
            "Check time diff",
            None,
        );
        std::fs::write(dump_dir.join("clock_diff_t0.txt"), &ctx0.sys_prompt).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(61));
        let t1_clock = chrono::Local::now().format("%H:%M:%S").to_string();
        let ctx1 = prepare_turn_context(
            &rt,
            "ses_clock",
            &ws_str,
            "unknown",
            "model-asing",
            &agent,
            &[],
            "Check time diff",
            None,
        );
        std::fs::write(dump_dir.join("clock_diff_t1.txt"), &ctx1.sys_prompt).unwrap();
        let first_diff_byte = ctx0
            .sys_prompt
            .bytes()
            .zip(ctx1.sys_prompt.bytes())
            .position(|(a, b)| a != b);
        println!(
            "CLOCK_DIFF t0={} t1={} same={} first_diff_byte={:?} total_bytes={}",
            t0_clock,
            t1_clock,
            ctx0.sys_prompt == ctx1.sys_prompt,
            first_diff_byte,
            ctx0.sys_prompt.len()
        );
        for (idx, (l0, l1)) in ctx0
            .sys_prompt
            .lines()
            .zip(ctx1.sys_prompt.lines())
            .enumerate()
        {
            if l0 != l1 {
                println!("DIFF_LINE {}:\n- {}\n+ {}", idx + 1, l0, l1);
            }
        }
    }
}
