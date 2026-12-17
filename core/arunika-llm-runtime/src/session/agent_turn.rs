
use crate::bridge::LOCAL_CLI_BRIDGE_PORT;
use crate::provider::read_arunika_config;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};
use arunika_contracts::ToolExecutionContext;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
struct StepUsage {
    input: u64,
    output: u64,
    reasoning: u64,
    cache_read: u64,
    cache_write: u64,
}

impl StepUsage {
    fn from_value(u: &Value) -> Self {
        let input = u
            .get("prompt_tokens")
            .or_else(|| u.get("input_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let output = u
            .get("completion_tokens")
            .or_else(|| u.get("output_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let reasoning = u
            .pointer("/completion_tokens_details/reasoning_tokens")
            .or_else(|| u.get("reasoning_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cache_read = u
            .pointer("/prompt_tokens_details/cached_tokens")
            .or_else(|| u.get("cache_read_input_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cache_write = u
            .get("cache_creation_input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        Self {
            input,
            output,
            reasoning,
            cache_read,
            cache_write,
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "input": self.input,
            "output": self.output,
            "reasoning": self.reasoning,
            "cache": {
                "read": self.cache_read,
                "write": self.cache_write
            }
        })
    }
}

struct SseResponseResult {
    msg: Value,
    rsn_part_id: Option<String>,
    had_streamed_reasoning: bool,
    txt_part_id: Option<String>,
    finish_reason: Option<String>,
    usage: StepUsage,
    interrupted: bool,
    stream_incomplete: bool,
}

fn emit_terminal_error(
    rt: &LlmRuntime,
    workspace_dir: &str,
    session_id: &str,
    cat: &str,
    message: &str,
) {
    let err_obj = json!({ "type": cat, "message": message });
    rt.emit_event(
        workspace_dir,
        "session.step.failed",
        json!({
            "sessionID": session_id,
            "category": cat,
            "error": err_obj
        }),
    );
    rt.emit_event(
        workspace_dir,
        "session.execution.failed",
        json!({
            "sessionID": session_id,
            "category": cat,
            "error": { "type": cat, "message": message }
        }),
    );
}

fn provider_timeout_ms(cfg: &Value, provider_id: &str) -> u64 {
    cfg.pointer(&format!("/provider/{}/options/timeout", provider_id))
        .or_else(|| cfg.pointer(&format!("/providers/{}/options/timeout", provider_id)))
        .and_then(|v| v.as_u64())
        .filter(|&t| t > 0)
        .unwrap_or(120_000)
}

fn compute_step_cost(cfg: &Value, provider_id: &str, model_id: &str, usage: &StepUsage) -> f64 {
    let cost_val = cfg
        .pointer(&format!("/provider/{}/models/{}/cost", provider_id, model_id))
        .or_else(|| cfg.pointer(&format!("/providers/{}/models/{}/cost", provider_id, model_id)));
    let Some(cost_val) = cost_val else {
        return 0.0;
    };

    let selected = if let Some(arr) = cost_val.as_array() {
        let ctx_tokens = usage.input + usage.cache_read + usage.cache_write;
        let mut base_tier: Option<&Value> = None;
        let mut best_tier: Option<(u64, &Value)> = None;
        for entry in arr {
            if let Some(size) = entry.pointer("/tier/size").and_then(|v| v.as_u64()) {
                if ctx_tokens >= size && best_tier.map(|(s, _)| size > s).unwrap_or(true) {
                    best_tier = Some((size, entry));
                }
            } else if base_tier.is_none() {
                base_tier = Some(entry);
            }
        }
        best_tier.map(|(_, e)| e).or(base_tier)
    } else if cost_val.is_object() {
        Some(cost_val)
    } else {
        None
    };

    let Some(tier) = selected else {
        return 0.0;
    };
    let in_rate = tier.get("input").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let out_rate = tier.get("output").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let cr_rate = tier.pointer("/cache/read").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let cw_rate = tier.pointer("/cache/write").and_then(|v| v.as_f64()).unwrap_or(0.0);

    let raw = (usage.input as f64 * in_rate
        + usage.output as f64 * out_rate
        + usage.cache_read as f64 * cr_rate
        + usage.cache_write as f64 * cw_rate)
        / 1_000_000.0;
    (raw * 10_000_000_000.0).round() / 10_000_000_000.0
}

fn classify_provider_error(status: Option<u16>, err_txt: &str) -> &'static str {
    let lower = err_txt.to_lowercase();
    if lower.contains("usage policy")
        || lower.contains("content policy")
        || lower.contains("content-filter")
        || lower.contains("content_filter")
        || lower.contains("safety")
    {
        return "provider.content-filter";
    }
    match status {
        Some(401 | 403) => "provider.auth",
        Some(429) => "provider.rate-limit",
        Some(413) => "provider.payload-too-large",
        None => "provider.transport",
        Some(s) if s >= 500 => "provider.server",
        _ => "provider.error",
    }
}

async fn sleep_abortable(rt: &LlmRuntime, session_id: &str, total_ms: u64) -> bool {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(total_ms);
    loop {
        if !rt.is_active_run(session_id) {
            return false;
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return true;
        }
        let step = (deadline - now).min(std::time::Duration::from_millis(25));
        tokio::time::sleep(step).await;
    }
}

async fn send_abortable(
    rt: &LlmRuntime,
    session_id: &str,
    req: reqwest::RequestBuilder,
) -> Result<Result<reqwest::Response, reqwest::Error>, ()> {
    let mut fut = Box::pin(req.send());
    loop {
        if !rt.is_active_run(session_id) {
            return Err(());
        }
        tokio::select! {
            res = &mut fut => return Ok(res),
            _ = tokio::time::sleep(std::time::Duration::from_millis(25)) => {}
        }
    }
}

fn model_context_limits(cfg: &Value, provider_id: &str, model_id: &str) -> (usize, usize) {
    let lim = cfg
        .pointer(&format!("/provider/{}/models/{}/limit", provider_id, model_id))
        .or_else(|| cfg.pointer(&format!("/providers/{}/models/{}/limit", provider_id, model_id)));
    let ctx = lim
        .and_then(|v| v.get("context"))
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .filter(|&n| n > 0)
        .unwrap_or(crate::session::compaction::DEFAULT_CONTEXT_WINDOW);
    let out = lim
        .and_then(|v| v.get("output"))
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .filter(|&n| n > 0)
        .unwrap_or(16_000);
    (ctx, out)
}

async fn run_compaction_llm_call(
    rt: &LlmRuntime,
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    model_id: &str,
    session_id: &str,
    workspace_dir: &str,
    source_messages: &[Value],
    emit_events: bool,
) -> Result<String, String> {
    use futures_util::StreamExt;

    if emit_events {
        rt.with_store(|store| {
            if let Some(s) = store.sessions.get_mut(session_id) {
                s["inflightCompaction"] = json!(true);
            }
            rt.save_store(store);
        });
        rt.emit_event(
            workspace_dir,
            "session.compaction.started",
            json!({ "sessionID": session_id }),
        );
    }

    let mut last_err = String::from("Compaction failed");
    for shrink in 0..4usize {
        let msgs = crate::session::compaction::build_compaction_llm_messages(
            source_messages,
            shrink,
            crate::session::compaction::COMPACTION_CLIP_CHARS,
        );
        let req_body = json!({
            "model": model_id,
            "messages": msgs,
            "stream": true
        });
        let req_builder = client
            .post(format!("{}/chat/completions", base_url))
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {}", api_key))
            .json(&req_body);

        let resp = if emit_events {
            match send_abortable(rt, session_id, req_builder).await {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => {
                    last_err = e.to_string();
                    break;
                }
                Err(()) => {
                    last_err = "Aborted".to_string();
                    break;
                }
            }
        } else {
            match req_builder.send().await {
                Ok(r) => r,
                Err(e) => {
                    last_err = e.to_string();
                    break;
                }
            }
        };

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let err_txt = resp.text().await.unwrap_or_default();
            last_err = err_txt.clone();
            if status == 400 && crate::session::compaction::is_context_overflow_error(&err_txt) {
                continue;
            }
            break;
        }

        let is_sse = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|ct| ct.to_lowercase().contains("text/event-stream"))
            .unwrap_or(false);

        let mut summary = String::new();
        if !is_sse {
            let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));
            summary = data
                .pointer("/choices/0/message/content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if emit_events && !summary.is_empty() {
                rt.emit_event(
                    workspace_dir,
                    "session.compaction.delta",
                    json!({ "sessionID": session_id, "text": summary }),
                );
            }
        } else {
            let mut buffer = String::new();
            let mut stream = resp.bytes_stream();
            while let Some(chunk_res) = stream.next().await {
                if !rt.is_active_run(session_id) {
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
                    if let Ok(ev) = serde_json::from_str::<Value>(payload) {
                        if let Some(c) = ev
                            .pointer("/choices/0/delta/content")
                            .and_then(|v| v.as_str())
                        {
                            if !c.is_empty() {
                                summary.push_str(c);
                                if emit_events {
                                    rt.emit_event(
                                        workspace_dir,
                                        "session.compaction.delta",
                                        json!({ "sessionID": session_id, "text": c }),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        if summary.trim().is_empty() {
            summary = "Session history compacted.".to_string();
        }

        if emit_events {
            rt.with_store(|store| {
                if let Some(s) = store.sessions.get_mut(session_id) {
                    s["lastInputTokens"] = json!(0);
                    s["inflightCompaction"] = json!(false);
                }
                let msgs = store.messages.entry(session_id.to_string()).or_default();
                for m in msgs.iter_mut() {
                    m["compacted"] = json!(true);
                }
                msgs.push(json!({
                    "id": gen_id("msg"),
                    "type": "assistant",
                    "role": "assistant",
                    "compacted": true,
                    "summary": true,
                    "text": summary,
                    "content": [{ "type": "text", "text": summary }],
                    "time": { "created": now_ms(), "completed": now_ms() }
                }));
                rt.save_store(store);
            });
            rt.emit_event(
                workspace_dir,
                "session.compacted",
                json!({
                    "sessionID": session_id,
                    "originalTurns": source_messages.len(),
                    "compactedTurns": 1
                }),
            );
        }
        return Ok(summary);
    }

    if emit_events {
        rt.with_store(|store| {
            if let Some(s) = store.sessions.get_mut(session_id) {
                s["inflightCompaction"] = json!(false);
            }
            rt.save_store(store);
        });
        rt.emit_event(
            workspace_dir,
            "session.compaction.failed",
            json!({
                "sessionID": session_id,
                "error": { "type": "compaction", "message": last_err }
            }),
        );
    }
    Err(last_err)
}

async fn run_tool_abortable<F, T>(rt: &LlmRuntime, session_id: &str, fut: F) -> Result<T, ()>
where
    F: std::future::Future<Output = T>,
{
    let mut pinned = Box::pin(fut);
    loop {
        if !rt.is_active_run(session_id) {
            return Err(());
        }
        tokio::select! {
            out = &mut pinned => return Ok(out),
            _ = tokio::time::sleep(std::time::Duration::from_millis(25)) => {}
        }
    }
}

fn pop_inbox_items(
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

    if still_active {
        if let Some(ref p_sid) = parent_session_id {
            record_and_maybe_wake_parent(&rt, workspace_dir, p_sid, session_id, &last_output).await;
        }
    }
}

const MAX_SUBAGENT_DEPTH: usize = 1;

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
    let mut agent = super::agent::resolve_agent(workspace_dir, agent_name);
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
                    agent.permission_rules.push(super::agent::OwnedAgentRule {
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

    if let Some(doc_block) = rt.host().workspace_documents_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&doc_block);
    }

    if let Some(skills_block) = rt
        .tools()
        .available_skills_block(workspace_dir)
        .or_else(|| rt.host().available_skills_block(workspace_dir))
    {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&skills_block);
    }

    if let Some(instr_block) = crate::session::instructions::render_instructions_block(workspace_dir) {
        sys_prompt.push_str("\n\n");
        sys_prompt.push_str(&instr_block);
    }

    let living_mem = rt.get_living_memory_for_workspace(workspace_dir);
    if !living_mem.trim().is_empty() {
        sys_prompt.push_str("\n\n<living_memory source=\".arunika/ARUNIKA.md\">\n");
        sys_prompt.push_str(living_mem.trim());
        sys_prompt.push_str("\n</living_memory>");
    }

    let active_kn = rt.host().active_knowledge(workspace_dir);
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
                let candidate = std::path::Path::new(workspace_dir).join(uri);
                if candidate.exists() {
                    let is_img = uri.ends_with(".png")
                        || uri.ends_with(".jpg")
                        || uri.ends_with(".jpeg")
                        || uri.ends_with(".webp")
                        || uri.ends_with(".bmp");
                    if is_img {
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
        })
        .collect();

    let req_timeout_ms = provider_timeout_ms(&cfg, provider_id);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(req_timeout_ms))
        .build()
        .unwrap();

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
    let mut doom_loop_detector = super::doom_loop::DoomLoopDetector::default();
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
        if is_last_step {
            req_body["tool_choice"] = json!("none");
        } else if !tools_def.is_empty() {
            req_body["tools"] = Value::Array(tools_def.clone());
        }

        let mut attempt = step_retry_attempt;
        let mut sse_res_opt: Option<SseResponseResult> = None;
        loop {
            if !rt.is_active_run(session_id) {
                aborted = true;
                exited_early = true;
                break;
            }

            let req_builder = client
                .post(format!("{}/chat/completions", base_url))
                .header("Content-Type", "application/json")
                .header("Authorization", format!("Bearer {}", api_key))
                .json(&req_body);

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

                        let retry_req = client
                            .post(format!("{}/chat/completions", base_url))
                            .header("Content-Type", "application/json")
                            .header("Authorization", format!("Bearer {}", api_key))
                            .json(&req_body);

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

        if is_last_step {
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
                let args_val = rt
                    .tools()
                    .repair_tool_args(args_str)
                    .unwrap_or_else(|_| json!({}));
                let err_msg = "Tools are disabled after the maximum agent steps";
                rt.emit_event(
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
                rt.emit_event(
                    workspace_dir,
                    "session.next.tool.failed",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "id": call_id,
                        "name": fn_name,
                        "content": [{ "type": "text", "text": err_msg }],
                        "error": { "message": err_msg }
                    }),
                );
                content_parts.push(json!({
                    "type": "tool",
                    "id": call_id,
                    "name": fn_name,
                    "state": {
                        "status": "error",
                        "input": args_val,
                        "content": [{ "type": "text", "text": err_msg }]
                    },
                    "time": { "created": now_ms(), "completed": now_ms() }
                }));
            }
            max_step_rejected_tools = true;
            exited_early = true;
            break;
        }

        rt.with_store(|store| {
            if let Some(s) = store.sessions.get_mut(session_id) {
                s["spawningTools"] = json!(true);
            }
            rt.save_store(store);
        });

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

            let (args_val, syntax_error) = match rt.tools().repair_tool_args(args_str) {
                Ok(val) => (val, None),
                Err(err) => (json!({}), Some(err)),
            };

            let tool_start = now_ms();

            rt.emit_event(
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

            rt.with_store(|store| {
                if let Some(s) = store.sessions.get_mut(session_id) {
                    s["inflightTool"] = json!({
                        "callID": call_id,
                        "name": fn_name,
                        "input": args_val
                    });
                }
                rt.save_store(store);
            });

            let loop_warning = doom_loop_detector.check_and_record(&fn_name, args_str);
            let perm_check = agent.check_tool_permission(&fn_name, &args_val);
            let mut tool_aborted = false;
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
                match rt
                    .host()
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
                        let res = if fn_name == "task" || fn_name == "subagent" {
                            run_tool_abortable(
                                rt,
                                session_id,
                                execute_task_subagent(
                                    rt,
                                    session_id,
                                    workspace_dir,
                                    provider_id,
                                    model_id,
                                    &agent.name,
                                    &args_val,
                                    depth,
                                ),
                            )
                            .await
                        } else {
                            run_tool_abortable(
                                rt,
                                session_id,
                                rt.tools().execute(
                                    ToolExecutionContext {
                                        session_id: session_id.to_string(),
                                        assistant_msg_id: assistant_msg_id.clone(),
                                        call_id: call_id.clone(),
                                        workspace_dir: workspace_dir.to_string(),
                                    },
                                    &fn_name,
                                    &args_val,
                                ),
                            )
                            .await
                        };
                        match res {
                            Ok(out) => (out, false),
                            Err(()) => {
                                tool_aborted = true;
                                (json!({ "error": "Aborted", "aborted": true }), true)
                            }
                        }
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
                let res = if fn_name == "task" || fn_name == "subagent" {
                    run_tool_abortable(
                        rt,
                        session_id,
                        execute_task_subagent(
                            rt,
                            session_id,
                            workspace_dir,
                            provider_id,
                            model_id,
                            &agent.name,
                            &args_val,
                            depth,
                        ),
                    )
                    .await
                } else {
                    run_tool_abortable(
                        rt,
                        session_id,
                        rt.tools().execute(
                            ToolExecutionContext {
                                session_id: session_id.to_string(),
                                assistant_msg_id: assistant_msg_id.clone(),
                                call_id: call_id.clone(),
                                workspace_dir: workspace_dir.to_string(),
                            },
                            &fn_name,
                            &args_val,
                        ),
                    )
                    .await
                };
                match res {
                    Ok(out) => (out, false),
                    Err(()) => {
                        tool_aborted = true;
                        (json!({ "error": "Aborted", "aborted": true }), true)
                    }
                }
            };

            rt.with_store(|store| {
                if let Some(s) = store.sessions.get_mut(session_id) {
                    s["inflightTool"] = Value::Null;
                }
                rt.save_store(store);
            });

            if tool_aborted {
                rt.emit_event(
                    workspace_dir,
                    "session.next.tool.failed",
                    json!({
                        "sessionID": session_id,
                        "messageID": assistant_msg_id,
                        "id": call_id,
                        "callID": call_id,
                        "name": fn_name,
                        "content": [{ "type": "text", "text": "Aborted" }],
                        "error": { "message": "Aborted" }
                    }),
                );
                aborted = true;
                exited_early = true;
                break;
            }

            let tool_out_str =
                serde_json::to_string_pretty(&tool_out).unwrap_or_else(|_| "{}".to_string());
            let tool_end = now_ms();
            let tool_dur = tool_end.saturating_sub(tool_start);

            if is_blocked {
                arunika_contracts::paths::log_engine(
                    "tool",
                    &format!("⚠️ Tool '{}' was halted by DoomLoopDetector in {}ms", fn_name, tool_dur),
                );
                rt.emit_event(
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
                rt.emit_event(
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
                rt.tools().bound_output(&fn_name, &tool_out_str);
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
                tools_def = rt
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
                    })
                    .collect();
                rt.with_store(|store| {
                    if let Some(s) = store.sessions.get_mut(session_id) {
                        s["agent"] = json!(agent.name);
                    }
                    rt.save_store(store);
                });
            }
        }

        let maybe_wake = rt.with_store(|store| {
            let mut wake_payload: Option<(String, String, String, String)> = None;
            if let Some(s) = store.sessions.get_mut(session_id) {
                s["spawningTools"] = json!(false);
                let active_empty = s
                    .get("activeSubagents")
                    .and_then(|v| v.as_array())
                    .map(|a| a.is_empty())
                    .unwrap_or(true);
                let completed_non_empty = s
                    .get("completedSubagents")
                    .and_then(|v| v.as_array())
                    .map(|a| !a.is_empty())
                    .unwrap_or(false);
                if active_empty && completed_non_empty {
                    wake_payload = take_parent_wake_payload(s);
                }
            }
            rt.save_store(store);
            wake_payload
        });
        if let Some((dir, pid, mid, ag)) = maybe_wake {
            spawn_parent_wakeup_after_idle(rt.clone(), session_id.to_string(), dir, pid, mid, ag);
        }

        if aborted {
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
        let bg_base = base_url.clone();
        let bg_key = api_key.clone();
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
    })
}

fn parse_provider_model(raw: &str, fallback_pid: &str) -> (String, String) {
    let trimmed = raw.trim();
    if let Some((p, m)) = trimmed.split_once('/') {
        let pid = p.trim();
        let mid = m.trim();
        if !pid.is_empty() && !mid.is_empty() {
            return (pid.to_string(), mid.to_string());
        }
    }
    (fallback_pid.to_string(), trimmed.to_string())
}

fn take_parent_wake_payload(s: &mut Value) -> Option<(String, String, String, String)> {
    let completed = s
        .get_mut("completedSubagents")
        .and_then(|v| v.as_array_mut())
        .map(std::mem::take)
        .unwrap_or_default();
    if completed.is_empty() {
        return None;
    }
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
    let ag = s
        .get("agent")
        .and_then(|v| v.as_str())
        .unwrap_or("build")
        .to_string();

    let mut lines = Vec::with_capacity(completed.len() + 1);
    lines.push("Subagent execution completed:".to_string());
    for entry in completed {
        let cid = entry
            .get("sessionID")
            .and_then(|v| v.as_str())
            .unwrap_or("ses_child");
        let out = entry
            .get("output")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        lines.push(format!("- sessionID {}: {}", cid, out));
    }
    let wake_text = lines.join("\n");
    s["pendingSubagentWake"] = json!(wake_text);
    Some((dir, pid, mid, ag))
}

fn spawn_parent_wakeup_after_idle(
    rt: Arc<LlmRuntime>,
    parent_sid: String,
    dir: String,
    pid: String,
    mid: String,
    ag: String,
) {
    tokio::spawn(async move {
        for _ in 0..200 {
            if !rt.is_active_run(&parent_sid) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        let wake_opt = rt.with_store(|store| {
            let wake_text = store
                .sessions
                .get_mut(&parent_sid)
                .and_then(|s| s.as_object_mut())
                .and_then(|obj| obj.remove("pendingSubagentWake"))
                .and_then(|v| v.as_str().map(|s| s.to_string()))?;
            let msgs = store.messages.entry(parent_sid.clone()).or_default();
            let hist = msgs.clone();
            msgs.push(json!({
                "id": gen_id("msg"),
                "type": "user",
                "role": "user",
                "agent": ag,
                "model": { "providerID": pid, "id": mid },
                "text": wake_text,
                "content": [{ "type": "text", "text": wake_text }],
                "time": { "created": now_ms() }
            }));
            rt.save_store(store);
            Some((wake_text, hist))
        });
        if let Some((wake_text, hist)) = wake_opt {
            rt.set_active_run(&parent_sid, true);
            run_agent_turn_with_context(
                rt,
                &parent_sid,
                &dir,
                &pid,
                &mid,
                &ag,
                &hist,
                &wake_text,
                None,
                0,
                None,
            )
            .await;
        }
    });
}

async fn record_and_maybe_wake_parent(
    rt: &Arc<LlmRuntime>,
    _workspace_dir: &str,
    parent_sid: &str,
    child_sid: &str,
    child_output: &str,
) {
    let maybe_wake = rt.with_store(|store| {
        let Some(p) = store.sessions.get_mut(parent_sid) else {
            return None;
        };
        if let Some(arr) = p.get_mut("activeSubagents").and_then(|v| v.as_array_mut()) {
            arr.retain(|v| v.as_str() != Some(child_sid));
        }
        let completed = p
            .as_object_mut()
            .and_then(|obj| {
                obj.entry("completedSubagents")
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
            });
        if let Some(comp_arr) = completed {
            comp_arr.push(json!({
                "sessionID": child_sid,
                "output": child_output
            }));
        }
        let spawning = p
            .get("spawningTools")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let active_empty = p
            .get("activeSubagents")
            .and_then(|v| v.as_array())
            .map(|a| a.is_empty())
            .unwrap_or(true);
        let out = if !spawning && active_empty {
            take_parent_wake_payload(p)
        } else {
            None
        };
        rt.save_store(store);
        out
    });

    if let Some((dir, pid, mid, ag)) = maybe_wake {
        spawn_parent_wakeup_after_idle(rt.clone(), parent_sid.to_string(), dir, pid, mid, ag);
    }
}

async fn execute_task_subagent(
    rt: &Arc<LlmRuntime>,
    parent_session_id: &str,
    workspace_dir: &str,
    provider_id: &str,
    model_id: &str,
    parent_agent_name: &str,
    args: &Value,
    depth: usize,
) -> Value {
    if depth >= MAX_SUBAGENT_DEPTH {
        return json!({
            "error": format!("Subagent recursion depth limit ({}) reached", MAX_SUBAGENT_DEPTH)
        });
    }

    let subagent_type = args
        .get("agent")
        .or_else(|| args.get("subagent_type"))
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

    let override_model = args
        .get("model")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (target_pid, target_mid) = if let Some(ref ov) = override_model {
        parse_provider_model(ov, provider_id)
    } else if let Some(ref am) = sub_agent.model {
        parse_provider_model(am, provider_id)
    } else {
        (provider_id.to_string(), model_id.to_string())
    };

    let parent_agent = super::agent::resolve_agent(workspace_dir, parent_agent_name);
    let mut parent_deny_rules: Vec<Value> = parent_agent
        .permission_rules
        .iter()
        .filter(|r| r.action == "deny")
        .map(|r| {
            json!({
                "permission": r.permission,
                "pattern": r.pattern
            })
        })
        .collect();

    let requested_sid = args
        .get("sessionID")
        .or_else(|| args.get("session_id"))
        .or_else(|| args.get("task_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let child_session_id = requested_sid.unwrap_or_else(|| gen_id("ses"));
    let child_depth = depth + 1;
    let created_ms = now_ms();

    let (spawn_history, should_spawn) = rt.with_store(|store| {
        if let Some(p_inh) = store
            .sessions
            .get(parent_session_id)
            .and_then(|p| p.get("inheritedDenyRules"))
            .and_then(|v| v.as_array())
        {
            parent_deny_rules.extend(p_inh.iter().cloned());
        }

        if let Some(p_sess) = store.sessions.get_mut(parent_session_id) {
            if let Some(arr) = p_sess
                .as_object_mut()
                .and_then(|obj| {
                    obj.entry("activeSubagents")
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                })
            {
                if !arr.iter().any(|v| v.as_str() == Some(child_session_id.as_str())) {
                    arr.push(json!(child_session_id));
                }
            }
        }

        let already_inflight = store
            .sessions
            .get(&child_session_id)
            .and_then(|s| s.get("inflight"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            && rt.is_active_run(&child_session_id);

        if !store.sessions.contains_key(&child_session_id) {
            store.sessions.insert(
                child_session_id.clone(),
                json!({
                    "id": child_session_id,
                    "parentID": parent_session_id,
                    "depth": child_depth,
                    "title": format!("{} (@{})", description, sub_agent.name),
                    "agent": sub_agent.name,
                    "directory": workspace_dir,
                    "model": { "providerID": target_pid, "id": target_mid },
                    "inheritedDenyRules": parent_deny_rules,
                    "inflight": true,
                    "time": { "created": created_ms, "updated": created_ms }
                }),
            );
        } else if let Some(cs) = store.sessions.get_mut(&child_session_id) {
            cs["model"] = json!({ "providerID": target_pid, "id": target_mid });
            cs["agent"] = json!(sub_agent.name);
            cs["depth"] = json!(child_depth);
            cs["time"]["updated"] = json!(created_ms);
            if !already_inflight {
                cs["inflight"] = json!(true);
            }
        }

        if already_inflight {
            let seq = created_ms;
            if let Some(cs) = store.sessions.get_mut(&child_session_id) {
                let inbox = cs.as_object_mut().and_then(|obj| {
                    obj.entry("inbox")
                        .or_insert_with(|| Value::Array(Vec::new()))
                        .as_array_mut()
                });
                if let Some(arr) = inbox {
                    arr.push(json!({
                        "id": gen_id("inb"),
                        "text": sub_prompt,
                        "delivery": "queue",
                        "enqueuedSeq": seq,
                        "timeCreated": created_ms
                    }));
                }
            }
            rt.save_store(store);
            (Vec::new(), false)
        } else {
            let msgs = store.messages.entry(child_session_id.clone()).or_default();
            let hist = msgs.clone();
            msgs.push(json!({
                "id": gen_id("msg"),
                "type": "user",
                "role": "user",
                "agent": sub_agent.name,
                "model": { "providerID": target_pid, "id": target_mid },
                "text": sub_prompt,
                "content": [{ "type": "text", "text": sub_prompt }],
                "time": { "created": created_ms }
            }));
            rt.save_store(store);
            (hist, true)
        }
    });

    if should_spawn {
        rt.set_active_run(&child_session_id, true);
        let rt_c = rt.clone();
        let c_sid = child_session_id.clone();
        let ws = workspace_dir.to_string();
        let pid = target_pid.clone();
        let mid = target_mid.clone();
        let ag = sub_agent.name.clone();
        let pr = sub_prompt.to_string();
        let p_sid = parent_session_id.to_string();
        tokio::spawn(async move {
            run_agent_turn_with_context(
                rt_c,
                &c_sid,
                &ws,
                &pid,
                &mid,
                &ag,
                &spawn_history,
                &pr,
                None,
                child_depth,
                Some(p_sid),
            )
            .await;
        });
    }

    json!({
        "sessionID": child_session_id,
        "task_id": child_session_id,
        "agent": sub_agent.name,
        "status": "running",
        "output": format!("The subagent is working in background (sessionID: {}).", child_session_id)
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
