
use crate::bridge::LOCAL_CLI_BRIDGE_PORT;
use crate::provider::read_arunika_config;
use crate::session::{emit_event, save_store, with_store};
use arunika_contracts::paths::{gen_id, now_ms};
use arunika_contracts::ToolExecutionContext;
use serde_json::{json, Value};

pub async fn run_agent_turn(
    session_id: &str,
    workspace_dir: &str,
    provider_id: &str,
    model_id: &str,
    agent_name: &str,
    history: &[Value],
    prompt_text: &str,
    files: Option<&Value>,
) {
    let _ = run_agent_turn_inner(
        session_id.to_string(),
        workspace_dir.to_string(),
        provider_id.to_string(),
        model_id.to_string(),
        agent_name.to_string(),
        history.to_vec(),
        prompt_text.to_string(),
        files.cloned(),
        0,
        None,
    )
    .await;
}

const MAX_SUBAGENT_DEPTH: usize = 3;

fn run_agent_turn_inner(
    session_id: String,
    workspace_dir: String,
    provider_id: String,
    model_id: String,
    agent_name: String,
    history: Vec<Value>,
    prompt_text: String,
    files: Option<Value>,
    depth: usize,
    parent_session_id: Option<String>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = String> + Send>> {
    Box::pin(async move {
    let session_id = session_id.as_str();
    let workspace_dir = workspace_dir.as_str();
    let provider_id = provider_id.as_str();
    let model_id = model_id.as_str();
    let agent_name = agent_name.as_str();
    let history = history.as_slice();
    let prompt_text = prompt_text.as_str();
    let files = files.as_ref();

    let assistant_msg_id = gen_id("msg");
    let started_ms = now_ms();
    let mut agent = super::agent::resolve_agent(workspace_dir, agent_name);

    emit_event(
        workspace_dir,
        "session.next.step.started",
        json!({
            "sessionID": session_id,
            "messageID": assistant_msg_id,
            "agent": agent.name,
            "model": { "providerID": provider_id, "id": model_id }
        }),
    );

    let base_prompt_template = agent
        .prompt
        .as_deref()
        .unwrap_or_else(|| super::agent::select_model_prompt(provider_id, model_id));
    let now = chrono::Local::now();
    let today_date_str = now.format("%Y-%m-%d").to_string();
    let day_of_week = now.format("%A").to_string();
    let current_time_str = now.format("%H:%M").to_string();

    let mut sys_prompt = format!(
        "{}\n\nHere is some useful information about the environment you are running in:\n\
        <env>\n\
          Working directory: {}\n\
          Platform: {}\n\
          Today's date: {} ({})\n\
          Current local time: {}\n\
        </env>",
        base_prompt_template.trim(),
        workspace_dir,
        std::env::consts::OS,
        today_date_str,
        day_of_week,
        current_time_str
    );

    if let Some(doc_block) = crate::global_host().workspace_documents_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&doc_block);
    }

    if let Some(skills_block) = crate::global_host().available_skills_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&skills_block);
    }

    if let Some(instr_block) = crate::session::instructions::render_instructions_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&instr_block);
    }

    let living_mem = crate::session::memory::get_living_memory_for_workspace(workspace_dir);
    if !living_mem.trim().is_empty() {
        sys_prompt.push_str("\n\n<living_memory source=\".arunika/ARUNIKA.md\">\n");
        sys_prompt.push_str(living_mem.trim());
        sys_prompt.push_str("\n</living_memory>");
    }

    let active_kn = crate::global_host().active_knowledge(workspace_dir);
    if !active_kn.is_empty() {
        sys_prompt.push_str("\n\n<knowledge_base>\n");
        for n in active_kn.iter().take(10) {
            let t = n.get("title").and_then(|v| v.as_str()).unwrap_or("Note");
            let c = n.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let snippet: String = c.chars().take(4000).collect();
            sys_prompt.push_str(&format!("--- {} ---\n{}\n", t, snippet));
        }
        sys_prompt.push_str("</knowledge_base>");
    }

    let prev_agent = history
        .iter()
        .rev()
        .find_map(|m| m.get("agent").and_then(|v| v.as_str()));
    if let Some(reminder) =
        super::agent::plan_reminder_for_turn(&agent.name, prev_agent, provider_id, model_id)
    {
        sys_prompt.push_str("\n\n<system-reminder>\n");
        sys_prompt.push_str(reminder.trim());
        sys_prompt.push_str("\n</system-reminder>");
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
        emit_event(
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
                image_urls.push(uri.to_string());
                if let Some(comma_pos) = uri.find(',') {
                    let b64_raw = &uri[comma_pos + 1..];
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
                            match crate::global_host().run_native_ocr(&img_path) {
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
                let candidate = std::path::Path::new(workspace_dir).join(uri);
                if candidate.exists() {
                    let is_img = uri.ends_with(".png")
                        || uri.ends_with(".jpg")
                        || uri.ends_with(".jpeg")
                        || uri.ends_with(".webp")
                        || uri.ends_with(".bmp");
                    if is_img {
                        if let Ok(text) = crate::global_host().run_native_ocr(&candidate) {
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

    let enriched_user_text = if !context_additions.is_empty() {
        format!("{}\n\n{}", prompt_text, context_additions.join("\n\n"))
    } else {
        prompt_text.to_string()
    };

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

    let cfg = read_arunika_config();
    let is_local_bridge = provider_id == "antigravity" || provider_id == "local-cli";
    let mut base_url = cfg
        .pointer(&format!("/provider/{}/options/baseURL", provider_id))
        .or_else(|| cfg.pointer(&format!("/provider/{}/api/url", provider_id)))
        .or_else(|| cfg.pointer(&format!("/provider/{}/api", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/options/baseURL", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/api/url", provider_id)))
        .and_then(|v| v.as_str())
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or_else(|| crate::bridge::get_bridge_base_url());

    if is_local_bridge {
        let active_port = crate::bridge::ensure_bridge_running().await;
        base_url = format!("http://127.0.0.1:{}/v1", active_port);
    }
    let api_key = cfg
        .pointer(&format!("/provider/{}/options/apiKey", provider_id))
        .or_else(|| cfg.pointer(&format!("/provider/{}/request/body/apiKey", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/options/apiKey", provider_id)))
        .or_else(|| cfg.pointer(&format!("/providers/{}/request/body/apiKey", provider_id)))
        .and_then(|v| v.as_str())
        .unwrap_or("local-cli-bridge")
        .to_string();

    let mut tools_def: Vec<Value> = crate::global_tools()
        .active_tool_definitions_for_workspace(workspace_dir)
        .await
        .into_iter()
        .filter(|def| {
            let name = def
                .pointer("/function/name")
                .or_else(|| def.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            agent.is_tool_allowed(name)
        })
        .collect();

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .unwrap();

    let mut content_parts: Vec<Value> = Vec::new();
    let mut final_text = String::new();
    let mut streamed_final_text_id: Option<String> = None;
    let mut doom_loop_detector = super::doom_loop::DoomLoopDetector::default();
    let mut turn_messages: Vec<Value> = Vec::new();
    let mut exited_early = false;

    for _step in 0..agent.steps {
        if let Some(ref p_sid) = parent_session_id {
            if !crate::global_host().is_active_run(p_sid) {
                final_text = "Subagent cancelled because parent session stopped.".to_string();
                exited_early = true;
                break;
            }
        }
        if !crate::global_host().is_active_run(session_id) {
            final_text = "Session cancelled.".to_string();
            exited_early = true;
            break;
        }
        if _step > 0 {
            let store_msgs = with_store(|store| {
                store.messages.get(session_id).cloned().unwrap_or_default()
            });
            if !store_msgs.is_empty() {
                let mut prior = store_msgs[..store_msgs.len().saturating_sub(1)].to_vec();
                crate::session::compaction::prune_tool_outputs(&mut prior, now_ms());
                let (compacted_prior, _) = crate::session::compaction::compact_session_history_with_subagents(
                    &prior,
                    crate::session::compaction::DEFAULT_CONTEXT_WINDOW,
                    session_id,
                );
                let mut rebuilt = build_chat_messages_from_history(&sys_prompt, &compacted_prior);
                rebuilt.push(user_turn_msg.clone());
                rebuilt.extend(turn_messages.iter().cloned());
                chat_messages = rebuilt;
            }
        }
        let step_start = now_ms();
        arunika_contracts::paths::log_engine(
            "ai",
            &format!("⏳ Calling AI model '{}' (step {})...", model_id, _step + 1),
        );
        let mut req_body = json!({
            "model": model_id,
            "messages": chat_messages,
            "stream": true
        });
        if !tools_def.is_empty() {
            req_body["tools"] = Value::Array(tools_def.clone());
        }

        let mut attempt = 0usize;
        let mut r_opt: Option<reqwest::Response> = None;
        loop {
            if !crate::global_host().is_active_run(session_id) {
                final_text = "Session cancelled.".to_string();
                exited_early = true;
                break;
            }

            let resp = client
                .post(format!("{}/chat/completions", base_url))
                .header("Content-Type", "application/json")
                .header("Authorization", format!("Bearer {}", api_key))
                .json(&req_body)
                .send()
                .await;

            match resp {
                Ok(resp_ok) if resp_ok.status().is_success() => {
                    if attempt > 0 {
                        emit_event(
                            workspace_dir,
                            "session.status",
                            json!({
                                "sessionID": session_id,
                                "status": { "type": "busy" }
                            }),
                        );
                    }
                    r_opt = Some(resp_ok);
                    break;
                }
                Ok(resp_err) => {
                    let status_code = resp_err.status().as_u16();
                    let retry_after_ms = resp_err
                        .headers()
                        .get("retry-after-ms")
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string());
                    let retry_after = resp_err
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string());
                    let err_txt = resp_err.text().await.unwrap_or_default();

                    if crate::session::compaction::is_context_overflow_error(&err_txt)
                        && chat_messages.len() > 2
                    {
                        arunika_contracts::paths::log_engine(
                            "ai",
                            "🩹 Context window overflow detected! Triggering emergency compaction auto-heal...",
                        );
                        chat_messages =
                            crate::session::compaction::emergency_compact_messages(&chat_messages);
                        req_body["messages"] = Value::Array(chat_messages.clone());

                        emit_event(
                            workspace_dir,
                            "session.overflow_healed",
                            json!({
                                "sessionID": session_id,
                                "compactedMessages": chat_messages.len()
                            }),
                        );

                        let retry_resp = client
                            .post(format!("{}/chat/completions", base_url))
                            .header("Content-Type", "application/json")
                            .header("Authorization", format!("Bearer {}", api_key))
                            .json(&req_body)
                            .send()
                            .await;

                        match retry_resp {
                            Ok(healed_r) if healed_r.status().is_success() => {
                                arunika_contracts::paths::log_engine(
                                    "ai",
                                    "✅ Emergency context auto-heal succeeded! Continuing turn.",
                                );
                                r_opt = Some(healed_r);
                                break;
                            }
                            Ok(healed_r) => {
                                let final_err = healed_r.text().await.unwrap_or_default();
                                final_text = format!(
                                    "Error from AI provider (after context compaction): {}",
                                    final_err
                                );
                                break;
                            }
                            Err(retry_e) => {
                                final_text = format!(
                                    "Error reaching AI provider during auto-heal retry: {}",
                                    retry_e
                                );
                                break;
                            }
                        }
                    }

                    if attempt < crate::session::retry::RETRY_MAX_RETRIES {
                        if let Some(retry_msg) = crate::session::retry::is_retryable_error(
                            Some(status_code),
                            &err_txt,
                            &err_txt,
                        ) {
                            attempt += 1;
                            let jitter = (now_ms() % 1000) as f64 / 1000.0;
                            let wait_ms = crate::session::retry::retry_delay_ms(
                                attempt,
                                retry_after_ms.as_deref(),
                                retry_after.as_deref(),
                                jitter,
                            );
                            let next_at = now_ms() + wait_ms;
                            arunika_contracts::paths::log_engine(
                                "ai",
                                &format!(
                                    "⏳ Transient HTTP {} ({}), retrying in {}ms (attempt {}/{})...",
                                    status_code,
                                    retry_msg,
                                    wait_ms,
                                    attempt,
                                    crate::session::retry::RETRY_MAX_RETRIES
                                ),
                            );
                            emit_event(
                                workspace_dir,
                                "session.status",
                                json!({
                                    "sessionID": session_id,
                                    "status": {
                                        "type": "retry",
                                        "attempt": attempt,
                                        "message": retry_msg,
                                        "next": next_at
                                    }
                                }),
                            );
                            tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
                            continue;
                        }
                    }

                    final_text = format!("Error from AI provider: {}", err_txt);
                    break;
                }
                Err(e) => {
                    let err_str = e.to_string();
                    arunika_contracts::paths::log_engine(
                        "ai",
                        &format!("⚠️ Connection error to AI endpoint {}: {}", base_url, err_str),
                    );
                    if (is_local_bridge
                        || base_url.contains(&format!(":{}", LOCAL_CLI_BRIDGE_PORT)))
                        && attempt == 0
                    {
                        arunika_contracts::paths::log_engine(
                            "ai",
                            "🔄 Auto-healing Local-CLI Bridge and retrying turn...",
                        );
                        let new_port = crate::bridge::ensure_bridge_running().await;
                        base_url = format!("http://127.0.0.1:{}/v1", new_port);
                        attempt += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        continue;
                    }

                    if attempt < crate::session::retry::RETRY_MAX_RETRIES {
                        let retry_msg = crate::session::retry::is_retryable_error(
                            None,
                            &err_str,
                            &err_str,
                        )
                        .unwrap_or_else(|| format!("Connection error: {}", err_str));
                        attempt += 1;
                        let jitter = (now_ms() % 1000) as f64 / 1000.0;
                        let wait_ms =
                            crate::session::retry::retry_delay_ms(attempt, None, None, jitter);
                        let next_at = now_ms() + wait_ms;
                        arunika_contracts::paths::log_engine(
                            "ai",
                            &format!(
                                "⏳ Connection error ({}), retrying in {}ms (attempt {}/{})...",
                                retry_msg,
                                wait_ms,
                                attempt,
                                crate::session::retry::RETRY_MAX_RETRIES
                            ),
                        );
                        emit_event(
                            workspace_dir,
                            "session.status",
                            json!({
                                "sessionID": session_id,
                                "status": {
                                    "type": "retry",
                                    "attempt": attempt,
                                    "message": retry_msg,
                                    "next": next_at
                                }
                            }),
                        );
                        tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
                        continue;
                    }

                    final_text = format!("Error: Failed to reach AI provider ({}).", err_str);
                    break;
                }
            }
        }
        let Some(r) = r_opt else {
            break;
        };
        let (msg, streamed_rsn_id, streamed_txt_id) = consume_chat_completion_response(
            r,
            session_id,
            workspace_dir,
            &assistant_msg_id,
        )
        .await;
        let mut msg_text = msg
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut msg_reasoning = msg
            .get("reasoning_content")
            .or_else(|| msg.get("reasoning"))
            .or_else(|| msg.get("thought"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        if let Some(s_idx) = msg_text.find("<think>") {
            if let Some(e_rel) = msg_text[s_idx + 7..].find("</think>") {
                let e_idx = s_idx + 7 + e_rel;
                let inline_thought = msg_text[s_idx + 7..e_idx].trim().to_string();
                if !inline_thought.is_empty() {
                    if !msg_reasoning.is_empty() {
                        msg_reasoning.push_str("\n\n");
                    }
                    msg_reasoning.push_str(&inline_thought);
                }
                let mut cleaned = String::with_capacity(msg_text.len());
                cleaned.push_str(&msg_text[..s_idx]);
                cleaned.push_str(&msg_text[e_idx + 8..]);
                msg_text = cleaned.trim().to_string();
            }
        }

        let tool_calls = msg
            .get("tool_calls")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let step_end = now_ms();
        let step_dur = step_end.saturating_sub(step_start);
        arunika_contracts::paths::log_engine(
            "ai",
            &format!(
                "✨ AI Model '{}' replied in {}ms | thought: {} chars | text: {} chars | tools: {}",
                model_id,
                step_dur,
                msg_reasoning.len(),
                msg_text.len(),
                tool_calls.len()
            ),
        );

        if !msg_reasoning.is_empty() {
            let r_part_id = streamed_rsn_id.unwrap_or_else(|| {
                let id = gen_id("rsn");
                emit_event(
                    workspace_dir,
                    "session.next.reasoning.started",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "id": id
                    }),
                );
                emit_event(
                    workspace_dir,
                    "session.next.reasoning.delta",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "id": id,
                        "delta": msg_reasoning
                    }),
                );
                id
            });
            emit_event(
                workspace_dir,
                "session.next.reasoning.ended",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": r_part_id,
                    "text": msg_reasoning
                }),
            );
            content_parts.push(json!({
                "type": "reasoning",
                "id": r_part_id,
                "text": msg_reasoning,
                "time": {
                    "start": step_start,
                    "end": step_end,
                    "created": step_start,
                    "completed": step_end
                }
            }));
        }

        if tool_calls.is_empty() {
            final_text = msg_text;
            streamed_final_text_id = streamed_txt_id;
            exited_early = true;
            break;
        }

        chat_messages.push(msg.clone());
        turn_messages.push(msg.clone());

        for tc in tool_calls {
            let call_id = tc
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| gen_id("call"));
            let fn_name = tc
                .pointer("/function/name")
                .and_then(|v| v.as_str())
                .unwrap_or("tool")
                .to_string();
            let args_str = tc
                .pointer("/function/arguments")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");

            let (args_val, syntax_error) = match crate::global_tools().repair_tool_args(args_str) {
                Ok(val) => (val, None),
                Err(err) => (json!({}), Some(err)),
            };

            let tool_start = now_ms();

            emit_event(
                workspace_dir,
                "session.next.tool.called",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": call_id,
                    "name": fn_name,
                    "input": args_val
                }),
            );

            arunika_contracts::paths::log_engine(
                "tool",
                &format!("🔧 Executing tool '{}' with input: {}", fn_name, args_str),
            );

            let loop_warning = doom_loop_detector.check_and_record(&fn_name, args_str);
            let perm_check = agent.check_tool_permission(&fn_name, &args_val);
            let (tool_out, is_blocked) = if let Some(err_msg) = syntax_error {
                arunika_contracts::paths::log_engine(
                    "tool",
                    &format!("⚠️ JSON argument syntax error for tool '{}': {}", fn_name, err_msg),
                );
                (json!({ "error": err_msg, "blocked": true }), true)
            } else if let Err(perm_err) = perm_check {
                (json!({ "error": perm_err, "blocked": true }), true)
            } else if let Some(warning) = loop_warning {
                arunika_contracts::paths::log_engine(
                    "tool",
                    &format!("⚠️ Doom-loop detected for '{}' with args: {}; asking permission", fn_name, args_str),
                );
                match crate::global_host()
                    .ask_permission(
                        session_id,
                        "doom_loop",
                        vec![fn_name.clone()],
                        json!({ "tool": fn_name, "input": args_val }),
                        workspace_dir,
                    )
                    .await
                {
                    Ok(()) => {
                        let out = if fn_name == "task" {
                            execute_task_subagent(
                                session_id,
                                workspace_dir,
                                provider_id,
                                model_id,
                                &args_val,
                                depth,
                            )
                            .await
                        } else {
                            crate::global_tools()
                                .execute(
                                    ToolExecutionContext {
                                        session_id: session_id.to_string(),
                                        assistant_msg_id: assistant_msg_id.clone(),
                                        call_id: call_id.clone(),
                                        workspace_dir: workspace_dir.to_string(),
                                    },
                                    &fn_name,
                                    &args_val,
                                )
                                .await
                        };
                        (out, false)
                    }
                    Err(err) => (
                        json!({
                            "error": format!("{} Permission denied: {}", warning, err),
                            "blocked": true
                        }),
                        true,
                    ),
                }
            } else {
                let out = if fn_name == "task" {
                    execute_task_subagent(
                        session_id,
                        workspace_dir,
                        provider_id,
                        model_id,
                        &args_val,
                        depth,
                    )
                    .await
                } else {
                    crate::global_tools()
                        .execute(
                            ToolExecutionContext {
                                session_id: session_id.to_string(),
                                assistant_msg_id: assistant_msg_id.clone(),
                                call_id: call_id.clone(),
                                workspace_dir: workspace_dir.to_string(),
                            },
                            &fn_name,
                            &args_val,
                        )
                        .await
                };
                (out, false)
            };

            let tool_out_str =
                serde_json::to_string_pretty(&tool_out).unwrap_or_else(|_| "{}".to_string());
            let tool_end = now_ms();
            let tool_dur = tool_end.saturating_sub(tool_start);

            if is_blocked {
                arunika_contracts::paths::log_engine(
                    "tool",
                    &format!("⚠️ Tool '{}' was halted by DoomLoopDetector in {}ms", fn_name, tool_dur),
                );
                emit_event(
                    workspace_dir,
                    "session.next.tool.failed",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "id": call_id,
                        "name": fn_name,
                        "content": [{ "type": "text", "text": tool_out_str }],
                        "error": { "message": "Execution halted: repeated identical invocation detected" }
                    }),
                );
            } else {
                arunika_contracts::paths::log_engine(
                    "tool",
                    &format!("✅ Tool '{}' completed in {}ms", fn_name, tool_dur),
                );
                emit_event(
                    workspace_dir,
                    "session.next.tool.success",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "id": call_id,
                        "name": fn_name,
                        "content": [{ "type": "text", "text": tool_out_str }],
                        "structured": tool_out
                    }),
                );
            }

            content_parts.push(json!({
                "type": "tool",
                "id": call_id,
                "name": fn_name,
                "state": {
                    "status": if is_blocked { "error" } else { "completed" },
                    "input": args_val,
                    "structured": tool_out,
                    "content": [{ "type": "text", "text": tool_out_str }],
                    "attachments": []
                },
                "time": { "created": tool_start, "completed": tool_end }
            }));

            let (bounded_tool_out_str, was_truncated) =
                crate::global_tools().bound_output(&fn_name, &tool_out_str);
            if was_truncated {
                arunika_contracts::paths::log_engine(
                    "tool",
                    &format!("✂️ Tool '{}' output bounded by harness to prevent context exhaustion", fn_name),
                );
            }

            let tool_result_msg = json!({
                "role": "tool",
                "tool_call_id": call_id,
                "name": fn_name,
                "content": bounded_tool_out_str
            });
            chat_messages.push(tool_result_msg.clone());
            turn_messages.push(tool_result_msg);

            if let Some(next_agent_name) = tool_out.get("switched_agent").and_then(|v| v.as_str()) {
                agent = super::agent::resolve_agent(workspace_dir, next_agent_name);
                tools_def = crate::global_tools()
                    .active_tool_definitions_for_workspace(workspace_dir)
                    .await
                    .into_iter()
                    .filter(|def| {
                        let name = def
                            .pointer("/function/name")
                            .or_else(|| def.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        agent.is_tool_allowed(name)
                    })
                    .collect();
                with_store(|store| {
                    if let Some(s) = store.sessions.get_mut(session_id) {
                        s["agent"] = json!(agent.name);
                    }
                    save_store(store);
                });
            }
        }
    }

    let hit_step_limit = !exited_early;
    if final_text.trim().is_empty() {
        if hit_step_limit {
            arunika_contracts::paths::log_engine(
                "session",
                &format!(
                    "⚠️ Maximum step limit ({} steps) reached for session '{}'",
                    agent.steps, session_id
                ),
            );
            emit_event(
                workspace_dir,
                "session.next.step.limit",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "maxSteps": agent.steps
                }),
            );
        }
        let summary_instruction = if hit_step_limit {
            format!(
                "Maximum step limit ({} steps) reached. Summarize what has been completed so far, what remains unfinished, and what the user should do next.",
                agent.steps
            )
        } else {
            "All requested document operations and tools have completed execution. Provide a clear, concise final summary and answer to the user.".to_string()
        };
        chat_messages.push(json!({
            "role": "user",
            "content": summary_instruction
        }));

        let req_body = json!({
            "model": model_id,
            "messages": chat_messages,
            "stream": false
        });

        if let Ok(resp) = client
            .post(format!("{}/chat/completions", base_url))
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {}", api_key))
            .json(&req_body)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(data) = resp.json::<Value>().await {
                    if let Some(txt) = data.pointer("/choices/0/message/content").and_then(|v| v.as_str()) {
                        final_text = txt.trim().to_string();
                    }
                }
            }
        }

        if final_text.trim().is_empty() {
            final_text = if hit_step_limit {
                format!(
                    "Stopped after reaching the maximum step limit ({} steps). Some requested operations may still be incomplete.",
                    agent.steps
                )
            } else {
                "All requested document operations have been completed successfully.".to_string()
            };
        }
    }

    let txt_part_id = if let Some(existing_id) = streamed_final_text_id {
        existing_id
    } else {
        let id = gen_id("txt");
        emit_event(
            workspace_dir,
            "session.next.text.started",
            json!({
                "sessionID": session_id,
                "messageID": assistant_msg_id,
                "id": id
            }),
        );
        if !final_text.is_empty() {
            emit_event(
                workspace_dir,
                "session.next.text.delta",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": id,
                    "delta": final_text
                }),
            );
        }
        id
    };
    emit_event(
        workspace_dir,
        "session.next.text.ended",
        json!({
            "sessionID": session_id,
            "messageID": assistant_msg_id,
            "id": txt_part_id,
            "text": final_text
        }),
    );

    content_parts.push(json!({
        "type": "text",
        "id": txt_part_id,
        "text": final_text
    }));

    let completed_ms = now_ms();
    let total_elapsed = completed_ms.saturating_sub(started_ms);
    arunika_contracts::paths::log_engine(
        "chat",
        &format!(
            "🏁 Turn completed for session '{}' in {}ms (model: '{}')",
            session_id, total_elapsed, model_id
        ),
    );
    let assistant_msg = json!({
        "id": assistant_msg_id,
        "type": "assistant",
        "role": "assistant",
        "agent": agent.name,
        "model": {
            "providerID": provider_id,
            "id": model_id
        },
        "content": content_parts,
        "finish": "stop",
        "cost": 0,
        "tokens": {
            "input": 0,
            "output": 0,
            "reasoning": 0,
            "cache": { "read": 0, "write": 0 }
        },
        "time": {
            "created": started_ms,
            "completed": completed_ms
        }
    });

    with_store(|store| {
        if let Some(s) = store.sessions.get_mut(session_id) {
            s["time"]["updated"] = json!(completed_ms);
            let cur_title = s.get("title").and_then(|v| v.as_str()).unwrap_or("");
            if cur_title.is_empty()
                || cur_title.eq_ignore_ascii_case("New Session")
                || cur_title.eq_ignore_ascii_case("Chat")
                || cur_title.starts_with("New session -")
                || cur_title.starts_with("New Session -")
            {
                if let Some(first_msg) = store.messages.get(session_id).and_then(|m| m.first()) {
                    let text = first_msg.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    let auto_title = crate::session::title::derive_session_title(text);
                    if auto_title != "New Session" {
                        s["title"] = json!(&auto_title);
                    }
                }
            }
        }
        store
            .messages
            .entry(session_id.to_string())
            .or_default()
            .push(assistant_msg);
        save_store(store);
    });

    emit_event(
        workspace_dir,
        "session.next.step.ended",
        json!({
            "sessionID": session_id,
            "messageID": assistant_msg_id,
            "finish": "stop",
            "cost": 0,
            "tokens": { "input": 0, "output": 0, "reasoning": 0, "cache": { "read": 0, "write": 0 } }
        }),
    );
    emit_event(
        workspace_dir,
        "session.idle",
        json!({ "sessionID": session_id }),
    );
    final_text
    })
}

async fn execute_task_subagent(
    parent_session_id: &str,
    workspace_dir: &str,
    provider_id: &str,
    model_id: &str,
    args: &Value,
    depth: usize,
) -> Value {
    if depth >= MAX_SUBAGENT_DEPTH {
        return json!({
            "error": format!("Subagent recursion depth limit ({}) reached", MAX_SUBAGENT_DEPTH)
        });
    }

    let subagent_type = args
        .get("subagent_type")
        .and_then(|v| v.as_str())
        .unwrap_or("general")
        .trim();
    let sub_prompt = args
        .get("prompt")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let description = args
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("Subagent task")
        .trim();

    if sub_prompt.is_empty() {
        return json!({ "error": "Task prompt is required" });
    }

    let sub_agent = super::agent::resolve_agent(workspace_dir, subagent_type);
    if sub_agent.mode != super::agent::AgentMode::Subagent {
        return json!({
            "error": format!("Invalid subagent_type '{}'; expected 'general' or 'explore'", subagent_type)
        });
    }

    let child_session_id = args
        .get("task_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| gen_id("ses"));

    let created_ms = now_ms();
    let child_history = with_store(|store| {
        if !store.sessions.contains_key(&child_session_id) {
            store.sessions.insert(
                child_session_id.clone(),
                json!({
                    "id": child_session_id,
                    "parentID": parent_session_id,
                    "title": format!("{} (@{})", description, sub_agent.name),
                    "agent": sub_agent.name,
                    "directory": workspace_dir,
                    "model": { "providerID": provider_id, "id": model_id },
                    "time": { "created": created_ms, "updated": created_ms }
                }),
            );
        }
        let msgs = store.messages.entry(child_session_id.clone()).or_default();
        let hist = msgs.clone();
        msgs.push(json!({
            "id": gen_id("msg"),
            "type": "user",
            "role": "user",
            "agent": sub_agent.name,
            "model": { "providerID": provider_id, "id": model_id },
            "text": sub_prompt,
            "content": [{ "type": "text", "text": sub_prompt }],
            "time": { "created": created_ms }
        }));
        save_store(store);
        hist
    });

    crate::global_host().set_active_run(&child_session_id, true);
    let output = run_agent_turn_inner(
        child_session_id.clone(),
        workspace_dir.to_string(),
        provider_id.to_string(),
        model_id.to_string(),
        sub_agent.name.to_string(),
        child_history,
        sub_prompt.to_string(),
        None,
        depth + 1,
        Some(parent_session_id.to_string()),
    )
    .await;
    crate::global_host().set_active_run(&child_session_id, false);

    json!({
        "task_id": child_session_id,
        "subagent_type": sub_agent.name,
        "output": output
    })
}

fn build_chat_messages_from_history(sys_prompt: &str, effective_history: &[Value]) -> Vec<Value> {
    let mut chat_messages = vec![json!({ "role": "system", "content": sys_prompt })];
    for m in effective_history {
        let mtype = m.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if mtype == "synthetic" {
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

async fn consume_chat_completion_response(
    resp: reqwest::Response,
    session_id: &str,
    workspace_dir: &str,
    assistant_msg_id: &str,
) -> (Value, Option<String>, Option<String>) {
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
        return (msg, None, None);
    }

    let mut content_acc = String::new();
    let mut reasoning_acc = String::new();
    let mut rsn_part_id: Option<String> = None;
    let mut txt_part_id: Option<String> = None;
    let mut tool_calls_map: std::collections::BTreeMap<usize, (String, String, String)> =
        std::collections::BTreeMap::new();
    let mut buffer = String::new();
    let mut stream = resp.bytes_stream();

    while let Some(chunk_res) = stream.next().await {
        if !crate::global_host().is_active_run(session_id) {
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
            let Ok(ev) = serde_json::from_str::<Value>(payload) else {
                continue;
            };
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
                    let id = rsn_part_id.get_or_insert_with(|| {
                        let new_id = gen_id("rsn");
                        emit_event(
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
                    emit_event(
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
                    let id = txt_part_id.get_or_insert_with(|| {
                        let new_id = gen_id("txt");
                        emit_event(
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
                    content_acc.push_str(c);
                    emit_event(
                        workspace_dir,
                        "session.next.text.delta",
                        json!({
                            "sessionID": session_id,
                            "messageID": assistant_msg_id,
                            "id": id,
                            "delta": c
                        }),
                    );
                }
            }

            if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                for (pos, tc) in tcs.iter().enumerate() {
                    let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(pos as u64) as usize;
                    let entry = tool_calls_map
                        .entry(idx)
                        .or_insert_with(|| (String::new(), String::new(), String::new()));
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
                }
            }
        }
    }

    let tool_calls: Vec<Value> = tool_calls_map
        .into_iter()
        .map(|(_, (id, name, args))| {
            json!({
                "id": if id.is_empty() { gen_id("call") } else { id },
                "type": "function",
                "function": {
                    "name": name,
                    "arguments": if args.is_empty() { "{}".to_string() } else { args }
                }
            })
        })
        .collect();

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

    (msg, rsn_part_id, txt_part_id)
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
}
