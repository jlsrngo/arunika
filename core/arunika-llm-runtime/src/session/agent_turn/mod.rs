mod compact_runner;
mod context;
mod finalize;
pub(crate) mod recovery;
mod stream;
mod subagent;
mod telemetry;
mod tool_exec;

use crate::bridge::LOCAL_CLI_BRIDGE_PORT;
use crate::provider::read_arunika_config;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};
use compact_runner::{model_context_limits, run_compaction_llm_call};
use context::{build_chat_messages_from_history, prepare_turn_context};
use finalize::{finalize_agent_turn, FinalizeTurnParams};
use recovery::pop_inbox_items;
use serde_json::{json, Value};
use std::sync::Arc;
use stream::{consume_chat_completion_response, SseResponseResult};
use subagent::{record_and_maybe_wake_parent, unregister_aborted_child};
use telemetry::{
    classify_provider_error, compute_step_cost, emit_terminal_error, provider_timeout_ms,
    send_abortable, sleep_abortable, StepUsage,
};
use tool_exec::execute_step_tool_calls;

pub use recovery::{
    execute_inflight_recoveries, recover_inflight_sessions, snapshot_inflight_recoveries,
    PendingRecovery,
};

struct ActiveRunReset {
    rt: Arc<LlmRuntime>,
    session_id: String,
}

impl Drop for ActiveRunReset {
    fn drop(&mut self) {
        self.rt.set_active_run(&self.session_id, false);
        self.rt.with_store(|store| {
            if let Some(s) = store.sessions.get_mut(&self.session_id) {
                s["inflight"] = json!(false);
                s["inflightTool"] = Value::Null;
                s["inflightCompaction"] = json!(false);
                s["spawningTools"] = json!(false);
            }
            self.rt.save_store(store);
        });
    }
}

pub async fn run_agent_turn(
    rt: Arc<LlmRuntime>,
    session_id: &str,
    workspace_dir: &str,
    provider_id: &str,
    model_id: &str,
    agent_name: &str,
    history: &[Value],
    prompt_text: &str,
    files: Option<&Value>,
) {
    run_agent_turn_with_context(
        rt,
        session_id,
        workspace_dir,
        provider_id,
        model_id,
        agent_name,
        history,
        prompt_text,
        files,
        0,
        None,
    )
    .await;
}

async fn run_agent_turn_with_context(
    rt: Arc<LlmRuntime>,
    session_id: &str,
    workspace_dir: &str,
    provider_id: &str,
    model_id: &str,
    agent_name: &str,
    history: &[Value],
    prompt_text: &str,
    files: Option<&Value>,
    depth: usize,
    parent_session_id: Option<String>,
) {
    let _reset = ActiveRunReset {
        rt: rt.clone(),
        session_id: session_id.to_string(),
    };
    rt.with_store(|store| {
        if let Some(s) = store.sessions.get_mut(session_id) {
            s["inflight"] = json!(true);
        }
        rt.save_store(store);
    });
    let mut current_history = history.to_vec();
    let mut current_prompt = prompt_text.to_string();
    let mut current_files = files.cloned();
    let mut last_output;

    loop {
        last_output = run_agent_turn_inner(
            rt.clone(),
            session_id.to_string(),
            workspace_dir.to_string(),
            provider_id.to_string(),
            model_id.to_string(),
            agent_name.to_string(),
            current_history.clone(),
            current_prompt.clone(),
            current_files.take(),
            depth,
            parent_session_id.clone(),
        )
        .await;

        if !rt.is_active_run(session_id) {
            break;
        }
        let next_queued = pop_inbox_items(&rt, session_id, "queue", Some(1));
        if let Some(item) = next_queued.into_iter().next() {
            let next_txt = item
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if next_txt.trim().is_empty() {
                break;
            }
            current_history = rt.with_store(|store| {
                let msgs = store.messages.entry(session_id.to_string()).or_default();
                let hist = msgs.clone();
                msgs.push(json!({
                    "id": gen_id("msg"),
                    "type": "user",
                    "role": "user",
                    "agent": agent_name,
                    "model": { "providerID": provider_id, "id": model_id },
                    "text": next_txt,
                    "content": [{ "type": "text", "text": next_txt }],
                    "time": { "created": now_ms() }
                }));
                rt.save_store(store);
                hist
            });
            current_prompt = next_txt;
            continue;
        }
        break;
    }

    let still_active = rt.is_active_run(session_id);
    if still_active {
        rt.emit_event(
            workspace_dir,
            "session.idle",
            json!({ "sessionID": session_id }),
        );
    }
    drop(_reset);

    if let Some(ref p_sid) = parent_session_id {
        if still_active {
            record_and_maybe_wake_parent(&rt, workspace_dir, p_sid, session_id, &last_output).await;
        } else {
            unregister_aborted_child(&rt, p_sid, session_id);
        }
    }
}

fn run_agent_turn_inner(
    rt: Arc<LlmRuntime>,
    session_id: String,
    workspace_dir: String,
    provider_id: String,
    model_id: String,
    agent_name: String,
    history: Vec<Value>,
    prompt_text: String,
    files: Option<Value>,
    depth: usize,
    _parent_session_id: Option<String>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = String> + Send>> {
    Box::pin(async move {
    let rt = &rt;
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
    let mut agent = crate::session::agent::resolve_agent(workspace_dir, agent_name);
    rt.with_store(|store| {
        if let Some(inh) = store
            .sessions
            .get(session_id)
            .and_then(|s| s.get("inheritedDenyRules"))
            .and_then(|v| v.as_array())
        {
            for r in inh {
                if let Some(perm) = r.get("permission").and_then(|v| v.as_str()) {
                    let pat = r.get("pattern").and_then(|v| v.as_str()).unwrap_or("*");
                    agent.permission_rules.push(crate::session::agent::OwnedAgentRule {
                        permission: perm.to_string(),
                        pattern: pat.to_string(),
                        action: "deny".to_string(),
                    });
                }
            }
        }
    });

    rt.emit_event(
        workspace_dir,
        "session.next.step.started",
        json!({
            "sessionID": session_id,
            "messageID": assistant_msg_id,
            "agent": agent.name,
            "model": { "providerID": provider_id, "id": model_id }
        }),
    );


    let mut ctx = prepare_turn_context(
        rt,
        session_id,
        workspace_dir,
        provider_id,
        model_id,
        &agent,
        history,
        prompt_text,
        files,
    );
    let sys_hook_out = rt
        .tools()
        .run_plugin_hook(
            workspace_dir,
            "experimental.chat.system.transform",
            json!({
                "sessionID": session_id,
                "model": { "providerID": provider_id, "id": model_id }
            }),
            json!({ "system": [ctx.sys_prompt] }),
        )
        .await;
    if let Some(parts) = sys_hook_out.get("system").and_then(|v| v.as_array()) {
        let joined = parts
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        if !joined.trim().is_empty() {
            ctx.sys_prompt = joined;
        }
    }
    let sys_prompt = ctx.sys_prompt;
    let mut chat_messages = ctx.chat_messages;
    let user_turn_msg = ctx.user_turn_msg;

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

    let mut tools_def: Vec<Value> = rt
        .tools()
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
                && crate::session::agent::tool_definition_allowed_for_model(name, model_id)
        })
        .collect();

    let req_timeout_ms = provider_timeout_ms(&cfg, provider_id);
    let client = crate::bridge::shared_http_client();

    if let Some(bg_handle) = rt
        .bg_compactions
        .lock()
        .ok()
        .and_then(|mut m| m.remove(session_id))
    {
        let _ = bg_handle.await;
    }

    let (ctx_limit, out_limit) = model_context_limits(&cfg, provider_id, model_id);
    let compaction_threshold = ctx_limit.saturating_sub(out_limit.min(32_000));
    let bg_threshold = (ctx_limit * 55) / 100;
    let prev_input_tokens = rt.with_store(|store| {
        store
            .sessions
            .get(session_id)
            .and_then(|s| s.get("lastInputTokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize
    });

    if prev_input_tokens >= compaction_threshold && chat_messages.len() >= 2 {
        let hist_slice = if chat_messages.len() > 2 {
            &chat_messages[..chat_messages.len() - 1]
        } else {
            &chat_messages[..]
        };
        if let Ok(summary) = run_compaction_llm_call(
            rt,
            &client,
            &base_url,
            &api_key,
            model_id,
            session_id,
            workspace_dir,
            hist_slice,
            true,
        )
        .await
        {
            let mut rebuilt = Vec::new();
            if let Some(sys) = chat_messages.first() {
                rebuilt.push(sys.clone());
            }
            rebuilt.push(json!({ "role": "assistant", "content": summary }));
            rebuilt.push(user_turn_msg.clone());
            chat_messages = rebuilt;
        }
    }

    let mut content_parts: Vec<Value> = Vec::new();
    let mut final_text = String::new();
    let mut streamed_final_text_id: Option<String> = None;
    let mut doom_loop_detector = crate::session::doom_loop::DoomLoopDetector::default();
    let mut turn_messages: Vec<Value> = Vec::new();
    let mut exited_early = false;
    let mut aborted = false;
    let mut terminal_error = false;
    let mut max_step_rejected_tools = false;
    let mut compacted_mid_turn = false;
    let mut last_finish = "stop".to_string();
    let mut last_usage = StepUsage::default();
    let mut last_cost = 0.0_f64;
    let mut length_continuations: usize = 0;
    let mut step_retry_attempt: usize = 0;

    for _step in 0..agent.steps {
        let is_last_step = _step + 1 >= agent.steps;
        if !rt.is_active_run(session_id) {
            aborted = true;
            exited_early = true;
            break;
        }
        if _step > 0 && !compacted_mid_turn {
            let store_msgs = rt.with_store(|store| {
                store.messages.get(session_id).cloned().unwrap_or_default()
            });
            if !store_msgs.is_empty() {
                let mut prior = store_msgs[..store_msgs.len().saturating_sub(1)].to_vec();
                crate::session::compaction::prune_tool_outputs(&mut prior, now_ms());
                let (compacted_prior, _) = crate::session::compaction::compact_session_history_with_subagents(
                    rt,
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
        compacted_mid_turn = false;
        let steer_items = pop_inbox_items(rt, session_id, "steer", None);
        if !steer_items.is_empty() {
            for item in steer_items {
                if let Some(stxt) = item.get("text").and_then(|v| v.as_str()) {
                    let steer_msg = json!({ "role": "user", "content": stxt });
                    chat_messages.push(steer_msg.clone());
                    turn_messages.push(steer_msg);
                    rt.with_store(|store| {
                        store
                            .messages
                            .entry(session_id.to_string())
                            .or_default()
                            .push(json!({
                                "id": gen_id("msg"),
                                "type": "user",
                                "role": "user",
                                "text": stxt,
                                "content": [{ "type": "text", "text": stxt }],
                                "time": { "created": now_ms() }
                            }));
                        rt.save_store(store);
                    });
                }
            }
        }
        let step_start = now_ms();
        arunika_contracts::paths::log_engine(
            "ai",
            &format!("⏳ Calling AI model '{}' (step {})...", model_id, _step + 1),
        );
        let mut step_messages = chat_messages.clone();
        if is_last_step {
            step_messages.push(json!({
                "role": "system",
                "content": "MAXIMUM STEPS REACHED. You have reached the maximum number of steps and tools are disabled. Provide a concise final summary based on the work completed so far."
            }));
        }
        let mut req_body = json!({
            "model": model_id,
            "messages": step_messages,
            "stream": true
        });
        let session_variant = rt.with_store(|store| {
            store
                .sessions
                .get(session_id)
                .and_then(|s| s.pointer("/model/variant"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_lowercase())
        });
        if let Some(variant) = session_variant.as_deref() {
            let effort = match variant {
                "low" => Some("low"),
                "medium" => Some("medium"),
                "high" | "tiered" => Some("high"),
                "xhigh" => Some("xhigh"),
                _ => None,
            };
            if let Some(e) = effort {
                req_body["reasoning_effort"] = json!(e);
            }
        }
        if is_last_step {
            req_body["tool_choice"] = json!("none");
        } else if !tools_def.is_empty() {
            req_body["tools"] = Value::Array(tools_def.clone());
        }
        let hook_input = json!({
            "sessionID": session_id,
            "agent": agent.name,
            "model": { "providerID": provider_id, "id": model_id },
            "message": user_turn_msg.clone()
        });
        let params_out = rt
            .tools()
            .run_plugin_hook(
                workspace_dir,
                "chat.params",
                hook_input.clone(),
                json!({
                    "temperature": agent.temperature,
                    "topP": agent.top_p,
                    "topK": Value::Null,
                    "maxOutputTokens": Value::Null,
                    "options": {}
                }),
            )
            .await;
        if let Some(t) = params_out.get("temperature").and_then(|v| v.as_f64()) {
            req_body["temperature"] = json!(t);
        }
        if let Some(p) = params_out.get("topP").and_then(|v| v.as_f64()) {
            req_body["top_p"] = json!(p);
        }
        if let Some(k) = params_out.get("topK").and_then(|v| v.as_u64()) {
            req_body["top_k"] = json!(k);
        }
        if let Some(m) = params_out.get("maxOutputTokens").and_then(|v| v.as_u64()) {
            req_body["max_tokens"] = json!(m);
        }
        if let Some(opts) = params_out.get("options").and_then(|v| v.as_object()) {
            for (k, v) in opts {
                req_body[k] = v.clone();
            }
        }
        let headers_out = rt
            .tools()
            .run_plugin_hook(
                workspace_dir,
                "chat.headers",
                hook_input,
                json!({ "headers": {} }),
            )
            .await;
        let extra_headers: Vec<(String, String)> = headers_out
            .get("headers")
            .and_then(|v| v.as_object())
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();

        let mut attempt = step_retry_attempt;
        let mut sse_res_opt: Option<SseResponseResult> = None;
        loop {
            if !rt.is_active_run(session_id) {
                aborted = true;
                exited_early = true;
                break;
            }

            let mut req_builder = client
                .post(format!("{}/chat/completions", base_url))
                .timeout(std::time::Duration::from_millis(req_timeout_ms))
                .header("Content-Type", "application/json")
                .header("Authorization", format!("Bearer {}", api_key));
            for (k, v) in &extra_headers {
                req_builder = req_builder.header(k, v);
            }
            let req_builder = req_builder.json(&req_body);

            let resp = match send_abortable(rt, session_id, req_builder).await {
                Ok(r) => r,
                Err(()) => {
                    aborted = true;
                    exited_early = true;
                    break;
                }
            };

            match resp {
                Ok(resp_ok) if resp_ok.status().is_success() => {
                    if attempt > 0 {
                        rt.emit_event(
                            workspace_dir,
                            "session.status",
                            json!({
                                "sessionID": session_id,
                                "status": { "type": "busy" }
                            }),
                        );
                    }
                    let sse_res = consume_chat_completion_response(
                        rt,
                        resp_ok,
                        session_id,
                        workspace_dir,
                        &assistant_msg_id,
                    )
                    .await;
                    if sse_res.interrupted {
                        aborted = true;
                        exited_early = true;
                        break;
                    }
                    if sse_res.stream_incomplete && attempt < crate::session::retry::RETRY_MAX_RETRIES {
                        attempt += 1;
                        let jitter = (now_ms() % 1000) as f64 / 1000.0;
                        let wait_ms = crate::session::retry::retry_delay_ms(attempt, None, None, jitter).min(500);
                        let next_at = now_ms() + wait_ms;
                        rt.emit_event(
                            workspace_dir,
                            "session.retry.scheduled",
                            json!({
                                "sessionID": session_id,
                                "attempt": attempt + 1,
                                "message": "Stream ended prematurely",
                                "next": next_at
                            }),
                        );
                        rt.emit_event(
                            workspace_dir,
                            "session.status",
                            json!({
                                "sessionID": session_id,
                                "status": {
                                    "type": "retry",
                                    "attempt": attempt + 1,
                                    "message": "Stream ended prematurely",
                                    "next": next_at
                                }
                            }),
                        );
                        if !sleep_abortable(rt, session_id, wait_ms).await {
                            aborted = true;
                            exited_early = true;
                            break;
                        }
                        continue;
                    }
                    sse_res_opt = Some(sse_res);
                    break;
                }
                Ok(resp_err) => {
                    let status_code = resp_err.status().as_u16();
                    let should_retry_hdr = resp_err
                        .headers()
                        .get("x-should-retry")
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.trim().to_ascii_lowercase());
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

                    if status_code == 400
                        && crate::session::compaction::is_context_overflow_error(&err_txt)
                    {
                        arunika_contracts::paths::log_engine(
                            "ai",
                            "🩹 Context window overflow detected! Triggering LLM compaction...",
                        );
                        match run_compaction_llm_call(
                            rt,
                            &client,
                            &base_url,
                            &api_key,
                            model_id,
                            session_id,
                            workspace_dir,
                            &chat_messages,
                            true,
                        )
                        .await
                        {
                            Ok(summary) => {
                                let mut rebuilt = Vec::new();
                                if let Some(sys) = chat_messages.first() {
                                    rebuilt.push(sys.clone());
                                }
                                rebuilt.push(json!({ "role": "assistant", "content": summary }));
                                rebuilt.push(user_turn_msg.clone());
                                chat_messages = rebuilt;
                                req_body["messages"] = Value::Array(chat_messages.clone());
                            }
                            Err(_) => {
                                chat_messages =
                                    crate::session::compaction::emergency_compact_messages(&chat_messages);
                                req_body["messages"] = Value::Array(chat_messages.clone());
                            }
                        }

                        let mut retry_req = client
                            .post(format!("{}/chat/completions", base_url))
                            .timeout(std::time::Duration::from_millis(req_timeout_ms))
                            .header("Content-Type", "application/json")
                            .header("Authorization", format!("Bearer {}", api_key));
                        for (k, v) in &extra_headers {
                            retry_req = retry_req.header(k, v);
                        }
                        let retry_req = retry_req.json(&req_body);

                        match send_abortable(rt, session_id, retry_req).await {
                            Err(()) => {
                                aborted = true;
                                exited_early = true;
                                break;
                            }
                            Ok(Ok(healed_r)) if healed_r.status().is_success() => {
                                arunika_contracts::paths::log_engine(
                                    "ai",
                                    "✅ Context compaction recovery succeeded! Continuing turn.",
                                );
                                let sse_res = consume_chat_completion_response(
                                    rt,
                                    healed_r,
                                    session_id,
                                    workspace_dir,
                                    &assistant_msg_id,
                                )
                                .await;
                                if sse_res.interrupted {
                                    aborted = true;
                                    exited_early = true;
                                    break;
                                }
                                sse_res_opt = Some(sse_res);
                                break;
                            }
                            Ok(Ok(healed_r)) => {
                                let healed_status = healed_r.status().as_u16();
                                let final_err = healed_r.text().await.unwrap_or_default();
                                let cat = classify_provider_error(Some(healed_status), &final_err);
                                emit_terminal_error(rt, workspace_dir, session_id, cat, &final_err);
                                terminal_error = true;
                                exited_early = true;
                                break;
                            }
                            Ok(Err(retry_e)) => {
                                let msg_str = retry_e.to_string();
                                let cat = classify_provider_error(None, &msg_str);
                                emit_terminal_error(rt, workspace_dir, session_id, cat, &msg_str);
                                terminal_error = true;
                                exited_early = true;
                                break;
                            }
                        }
                    }

                    let header_forbids = matches!(
                        should_retry_hdr.as_deref(),
                        Some("false") | Some("0")
                    );
                    if !header_forbids && attempt < crate::session::retry::RETRY_MAX_RETRIES {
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
                            rt.emit_event(
                                workspace_dir,
                                "session.retry.scheduled",
                                json!({
                                    "sessionID": session_id,
                                    "attempt": attempt + 1,
                                    "message": retry_msg,
                                    "next": next_at
                                }),
                            );
                            rt.emit_event(
                                workspace_dir,
                                "session.status",
                                json!({
                                    "sessionID": session_id,
                                    "status": {
                                        "type": "retry",
                                        "attempt": attempt + 1,
                                        "message": retry_msg,
                                        "next": next_at
                                    }
                                }),
                            );
                            if !sleep_abortable(rt, session_id, wait_ms).await {
                                aborted = true;
                                exited_early = true;
                                break;
                            }
                            continue;
                        }
                    }

                    let cat = classify_provider_error(Some(status_code), &err_txt);
                    emit_terminal_error(rt, workspace_dir, session_id, cat, &err_txt);
                    terminal_error = true;
                    exited_early = true;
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
                        if !sleep_abortable(rt, session_id, 300).await {
                            aborted = true;
                            exited_early = true;
                            break;
                        }
                        continue;
                    }

                    let max_transport_retries = if e.is_timeout() {
                        3
                    } else {
                        crate::session::retry::RETRY_MAX_RETRIES
                    };
                    if attempt < max_transport_retries {
                        let retry_msg = crate::session::retry::is_retryable_error(
                            None,
                            &err_str,
                            &err_str,
                        )
                        .unwrap_or_else(|| format!("Connection error: {}", err_str));
                        attempt += 1;
                        let jitter = (now_ms() % 1000) as f64 / 1000.0;
                        let wait_ms = if e.is_timeout() {
                            500
                        } else {
                            crate::session::retry::retry_delay_ms(attempt, None, None, jitter)
                        };
                        let next_at = now_ms() + wait_ms;
                        arunika_contracts::paths::log_engine(
                            "ai",
                            &format!(
                                "⏳ Connection error ({}), retrying in {}ms (attempt {}/{})...",
                                retry_msg,
                                wait_ms,
                                attempt,
                                max_transport_retries
                            ),
                        );
                        rt.emit_event(
                            workspace_dir,
                            "session.retry.scheduled",
                            json!({
                                "sessionID": session_id,
                                "attempt": attempt + 1,
                                "message": retry_msg,
                                "next": next_at
                            }),
                        );
                        rt.emit_event(
                            workspace_dir,
                            "session.status",
                            json!({
                                "sessionID": session_id,
                                "status": {
                                    "type": "retry",
                                    "attempt": attempt + 1,
                                    "message": retry_msg,
                                    "next": next_at
                                }
                            }),
                        );
                        if !sleep_abortable(rt, session_id, wait_ms).await {
                            aborted = true;
                            exited_early = true;
                            break;
                        }
                        continue;
                    }

                    let cat = classify_provider_error(None, &err_str);
                    emit_terminal_error(rt, workspace_dir, session_id, cat, &err_str);
                    terminal_error = true;
                    exited_early = true;
                    break;
                }
            }
        }
        let Some(sse_res) = sse_res_opt else {
            break;
        };
        let msg = sse_res.msg;
        let streamed_rsn_id = sse_res.rsn_part_id;
        let had_streamed_reasoning = sse_res.had_streamed_reasoning;
        let streamed_txt_id = sse_res.txt_part_id;
        let step_usage = sse_res.usage;
        let step_cost = compute_step_cost(&cfg, provider_id, model_id, &step_usage);
        last_usage = step_usage.clone();
        last_cost = step_cost;
        step_retry_attempt = attempt;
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
            let r_part_id = if had_streamed_reasoning {
                streamed_rsn_id.unwrap_or_else(|| gen_id("rsn"))
            } else {
                streamed_rsn_id.unwrap_or_else(|| {
                    let id = gen_id("rsn");
                    rt.emit_event(
                        workspace_dir,
                        "session.next.reasoning.started",
                        json!({
                            "sessionID": session_id,
                            "messageID": assistant_msg_id,
                            "id": id
                        }),
                    );
                    rt.emit_event(
                        workspace_dir,
                        "session.next.reasoning.delta",
                        json!({
                            "sessionID": session_id,
                            "messageID": assistant_msg_id,
                            "id": id,
                            "delta": msg_reasoning
                        }),
                    );
                    rt.emit_event(
                        workspace_dir,
                        "session.next.reasoning.ended",
                        json!({
                            "sessionID": session_id,
                            "messageID": assistant_msg_id,
                            "id": id,
                            "text": msg_reasoning
                        }),
                    );
                    id
                })
            };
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

        let raw_finish = match sse_res.finish_reason.as_deref().unwrap_or("stop") {
            "content_filter" => "content-filter",
            "tool_calls" => "tool-calls",
            other => other,
        };
        let step_finish = if !tool_calls.is_empty() {
            "tool-calls"
        } else {
            raw_finish
        };

        if step_finish == "content-filter" {
            emit_terminal_error(
                rt,
                workspace_dir,
                session_id,
                "provider.content-filter",
                "Content filtered by provider",
            );
            terminal_error = true;
            exited_early = true;
            break;
        }

        if tool_calls.is_empty() {
            if step_finish == "length" {
                last_finish = "length".to_string();
                rt.emit_event(
                    workspace_dir,
                    "session.next.step.ended",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "finish": "length",
                        "cost": step_cost,
                        "tokens": step_usage.to_json()
                    }),
                );
                if length_continuations < 2 {
                    length_continuations += 1;
                    if !msg_text.is_empty() {
                        let a_msg = json!({ "role": "assistant", "content": msg_text });
                        chat_messages.push(a_msg.clone());
                        turn_messages.push(a_msg);
                    }
                    let cont_msg = json!({ "role": "user", "content": "Continue." });
                    chat_messages.push(cont_msg.clone());
                    turn_messages.push(cont_msg);
                    final_text = msg_text;
                    streamed_final_text_id = streamed_txt_id;
                    continue;
                }
                emit_terminal_error(
                    rt,
                    workspace_dir,
                    session_id,
                    "provider.length",
                    "Response truncated due to max length",
                );
                terminal_error = true;
                exited_early = true;
                break;
            }

            if !matches!(step_finish, "stop" | "tool-calls") {
                if step_retry_attempt < crate::session::retry::RETRY_MAX_RETRIES {
                    step_retry_attempt += 1;
                    continue;
                }
                emit_terminal_error(
                    rt,
                    workspace_dir,
                    session_id,
                    "provider.error",
                    &format!("Unexpected finish reason: {}", step_finish),
                );
                terminal_error = true;
                exited_early = true;
                break;
            }

            last_finish = "stop".to_string();
            final_text = msg_text;
            streamed_final_text_id = streamed_txt_id;
            exited_early = true;
            break;
        }

        last_finish = "tool-calls".to_string();
        chat_messages.push(msg.clone());
        turn_messages.push(msg.clone());


        let batch = execute_step_tool_calls(
            rt,
            session_id,
            workspace_dir,
            provider_id,
            model_id,
            &assistant_msg_id,
            depth,
            is_last_step,
            tool_calls,
            &mut agent,
            &mut tools_def,
            &mut doom_loop_detector,
            &mut content_parts,
            &mut chat_messages,
            &mut turn_messages,
        )
        .await;
        if batch.max_step_rejected_tools {
            max_step_rejected_tools = true;
        }
        if batch.aborted {
            aborted = true;
        }
        if batch.exited_early {
            exited_early = true;
            break;
        }
        if batch.aborted {
            break;
        }

        rt.emit_event(
            workspace_dir,
            "session.next.step.ended",
            json!({
                "sessionID": session_id,
                "messageID": assistant_msg_id,
                "finish": "tool-calls",
                "cost": step_cost,
                "tokens": step_usage.to_json()
            }),
        );

        let step_ctx = (step_usage.input + step_usage.cache_read + step_usage.cache_write) as usize;
        if step_ctx >= compaction_threshold {
            rt.with_store(|store| {
                if let Some(s) = store.sessions.get_mut(session_id) {
                    s["lastInputTokens"] = json!(step_ctx);
                }
                rt.save_store(store);
            });
            if let Ok(summary) = run_compaction_llm_call(
                rt,
                &client,
                &base_url,
                &api_key,
                model_id,
                session_id,
                workspace_dir,
                &chat_messages,
                true,
            )
            .await
            {
                let mut rebuilt = Vec::new();
                if let Some(sys) = chat_messages.first() {
                    rebuilt.push(sys.clone());
                }
                rebuilt.push(json!({ "role": "assistant", "content": summary }));
                chat_messages = rebuilt;
                turn_messages.clear();
                compacted_mid_turn = true;
            }
        }
    }

    finalize_agent_turn(FinalizeTurnParams {
        rt,
        cfg: &cfg,
        client: &client,
        base_url: &base_url,
        api_key: &api_key,
        session_id,
        workspace_dir,
        provider_id,
        model_id,
        assistant_msg_id: &assistant_msg_id,
        agent: &agent,
        started_ms,
        compaction_threshold,
        bg_threshold,
        aborted,
        terminal_error,
        exited_early,
        max_step_rejected_tools,
        last_finish: &last_finish,
        last_usage: &last_usage,
        last_cost,
        streamed_final_text_id,
        final_text,
        content_parts,
        chat_messages,
    })
    .await
    })
}
