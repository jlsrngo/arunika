use super::compact_runner::run_compaction_llm_call;
use super::telemetry::StepUsage;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) struct FinalizeTurnParams<'a> {
    pub(super) rt: &'a Arc<LlmRuntime>,
    pub(super) cfg: &'a Value,
    pub(super) client: &'a reqwest::Client,
    pub(super) base_url: &'a str,
    pub(super) api_key: &'a str,
    pub(super) session_id: &'a str,
    pub(super) workspace_dir: &'a str,
    pub(super) provider_id: &'a str,
    pub(super) model_id: &'a str,
    pub(super) assistant_msg_id: &'a str,
    pub(super) agent: &'a crate::session::agent::ResolvedAgent,
    pub(super) started_ms: u64,
    pub(super) compaction_threshold: usize,
    pub(super) bg_threshold: usize,
    pub(super) aborted: bool,
    pub(super) terminal_error: bool,
    pub(super) exited_early: bool,
    pub(super) max_step_rejected_tools: bool,
    pub(super) last_finish: &'a str,
    pub(super) last_usage: &'a StepUsage,
    pub(super) last_cost: f64,
    pub(super) streamed_final_text_id: Option<String>,
    pub(super) final_text: String,
    pub(super) content_parts: Vec<Value>,
    pub(super) chat_messages: Vec<Value>,
}

pub(super) async fn finalize_agent_turn(params: FinalizeTurnParams<'_>) -> String {
    let FinalizeTurnParams {
        rt,
        cfg,
        client,
        base_url,
        api_key,
        session_id,
        workspace_dir,
        provider_id,
        model_id,
        assistant_msg_id,
        agent,
        started_ms,
        compaction_threshold,
        bg_threshold,
        aborted,
        terminal_error,
        exited_early,
        max_step_rejected_tools,
        last_finish,
        last_usage,
        last_cost,
        streamed_final_text_id,
        mut final_text,
        mut content_parts,
        mut chat_messages,
    } = params;
    if aborted {
        rt.emit_event(
            workspace_dir,
            "session.error",
            json!({
                "sessionID": session_id,
                "category": "aborted",
                "error": { "type": "aborted", "message": "Session aborted" }
            }),
        );
        rt.emit_event(
            workspace_dir,
            "session.execution.interrupted",
            json!({ "sessionID": session_id }),
        );
        return String::new();
    }

    if terminal_error {
        return String::new();
    }

    let hit_step_limit = !exited_early;
    if !max_step_rejected_tools && final_text.trim().is_empty() && streamed_final_text_id.is_none() {
        if hit_step_limit {
            arunika_contracts::paths::log_engine(
                "session",
                &format!(
                    "⚠️ Maximum step limit ({} steps) reached for session '{}'",
                    agent.steps, session_id
                ),
            );
            rt.emit_event(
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

    if !max_step_rejected_tools {
        let txt_part_id = if let Some(existing_id) = streamed_final_text_id {
            existing_id
        } else {
            let id = gen_id("txt");
            rt.emit_event(
                workspace_dir,
                "session.next.text.started",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": id
                }),
            );
            if !final_text.is_empty() {
                rt.emit_event(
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
            rt.emit_event(
                workspace_dir,
                "session.next.text.ended",
                json!({
                    "sessionID": session_id,
                    "messageID": assistant_msg_id,
                    "id": id,
                    "text": final_text
                }),
            );
            id
        };

        content_parts.push(json!({
            "type": "text",
            "id": txt_part_id,
            "text": final_text
        }));
    }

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
        "finish": last_finish,
        "cost": last_cost,
        "tokens": last_usage.to_json(),
        "time": {
            "created": started_ms,
            "completed": completed_ms
        }
    });

    let end_ctx_tokens = (last_usage.input + last_usage.cache_read + last_usage.cache_write) as usize;
    rt.with_store(|store| {
        if let Some(s) = store.sessions.get_mut(session_id) {
            s["time"]["updated"] = json!(completed_ms);
            s["lastInputTokens"] = json!(end_ctx_tokens);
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
        rt.save_store(store);
    });

    let bg_compaction_enabled = cfg
        .pointer("/experimental/background_compaction")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if bg_compaction_enabled
        && end_ctx_tokens >= bg_threshold
        && end_ctx_tokens < compaction_threshold
    {
        let bg_rt = rt.clone();
        let bg_client = client.clone();
        let bg_base = base_url.to_string();
        let bg_key = api_key.to_string();
        let bg_model = model_id.to_string();
        let bg_sid = session_id.to_string();
        let bg_ws = workspace_dir.to_string();
        let mut bg_msgs = chat_messages.clone();
        if !final_text.is_empty() {
            bg_msgs.push(json!({ "role": "assistant", "content": final_text }));
        }
        let handle = tokio::spawn(async move {
            run_compaction_llm_call(
                &bg_rt,
                &bg_client,
                &bg_base,
                &bg_key,
                &bg_model,
                &bg_sid,
                &bg_ws,
                &bg_msgs,
                false,
            )
            .await
            .ok()
        });
        if let Ok(mut map) = rt.bg_compactions.lock() {
            map.insert(session_id.to_string(), handle);
        }
    }

    if !aborted && !terminal_error {
        if let Some(last_user) = chat_messages.iter().rev().find_map(|m| {
            if m.get("role").and_then(|v| v.as_str()) == Some("user") {
                m.get("content").and_then(|v| v.as_str())
            } else {
                None
            }
        }) {
            let _ = crate::arunika::candidates::observe_user_turn_for_memory(
                workspace_dir,
                session_id,
                last_user,
            );
            if let Some((target, cleaned)) =
                crate::arunika::candidates::detect_explicit_correction(last_user)
            {
                let _ = crate::arunika::background_review::stage_review_proposal(
                    workspace_dir,
                    session_id,
                    "memory",
                    target.as_str(),
                    &cleaned,
                );
            }
        }
        let user_turns = chat_messages
            .iter()
            .filter(|m| m.get("role").and_then(|v| v.as_str()) == Some("user"))
            .count();
        let tool_iters = chat_messages
            .iter()
            .filter(|m| m.get("role").and_then(|v| v.as_str()) == Some("tool"))
            .count();
        let nudge_memory = crate::arunika::background_review::should_nudge_memory(user_turns);
        let nudge_skill = crate::arunika::background_review::should_nudge_skill(tool_iters);
        if nudge_memory || nudge_skill {
            rt.emit_event(
                workspace_dir,
                "memory.nudge",
                json!({
                    "sessionID": session_id,
                    "nudgeMemory": nudge_memory,
                    "nudgeSkill": nudge_skill,
                    "userTurns": user_turns,
                    "toolIterations": tool_iters
                }),
            );
        }

        let bg_review_enabled = cfg
            .pointer("/experimental/background_review")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if bg_review_enabled
            && (user_turns >= 2 || tool_iters >= 1)
            && !base_url.trim().is_empty()
            && !model_id.trim().is_empty()
        {
            let bg_rt = rt.clone();
            let bg_client = client.clone();
            let bg_base = base_url.to_string();
            let bg_key = api_key.to_string();
            let bg_model = model_id.to_string();
            let bg_sid = session_id.to_string();
            let bg_ws = workspace_dir.to_string();
            let mut bg_msgs = chat_messages.clone();
            if !final_text.is_empty() {
                bg_msgs.push(json!({ "role": "assistant", "content": final_text }));
            }
            tokio::spawn(async move {
                if let Ok(staged) = crate::arunika::background_review::run_background_review_llm_call(
                    &bg_client,
                    &bg_base,
                    &bg_key,
                    &bg_model,
                    &bg_sid,
                    &bg_ws,
                    &bg_msgs,
                )
                .await
                {
                    if staged > 0 {
                        bg_rt.emit_event(
                            &bg_ws,
                            "memory.review.completed",
                            json!({
                                "sessionID": bg_sid,
                                "staged": staged
                            }),
                        );
                    }
                }
            });
        }
    }

    rt.emit_event(
        workspace_dir,
        "session.next.step.ended",
        json!({
            "sessionID": session_id,
            "messageID": assistant_msg_id,
            "finish": last_finish,
            "cost": last_cost,
            "tokens": last_usage.to_json()
        }),
    );
    final_text
}
