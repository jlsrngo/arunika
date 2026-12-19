use crate::LlmRuntime;
use serde_json::{json, Value};

#[derive(Debug, Clone, Default)]
pub(super) struct StepUsage {
    pub(super) input: u64,
    pub(super) output: u64,
    pub(super) reasoning: u64,
    pub(super) cache_read: u64,
    pub(super) cache_write: u64,
}

impl StepUsage {
    pub(super) fn from_value(u: &Value) -> Self {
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

    pub(super) fn to_json(&self) -> Value {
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

pub(super) fn emit_terminal_error(
    rt: &LlmRuntime,
    workspace_dir: &str,
    session_id: &str,
    cat: &str,
    message: &str,
) {
    let err_obj = json!({ "type": cat, "message": message });
    let trimmed = message.trim();
    let display_msg = if trimmed.starts_with("Error from AI provider:") {
        trimmed.to_string()
    } else if trimmed.is_empty() {
        format!("Error from AI provider: {}", cat)
    } else {
        format!("Error from AI provider: {}", trimmed)
    };
    let now = arunika_contracts::paths::now_ms();
    let err_msg_id = arunika_contracts::paths::gen_id("msg");
    let assistant_err = json!({
        "id": err_msg_id,
        "type": "assistant",
        "role": "assistant",
        "isError": true,
        "error": err_obj,
        "text": display_msg,
        "content": [{ "type": "text", "text": display_msg }],
        "time": { "created": now, "start": now, "end": now }
    });
    rt.with_store(|store| {
        store
            .messages
            .entry(session_id.to_string())
            .or_default()
            .push(assistant_err.clone());
        rt.save_store(store);
    });
    rt.emit_event(
        workspace_dir,
        "message.updated",
        json!({
            "sessionID": session_id,
            "messageID": err_msg_id,
            "info": assistant_err
        }),
    );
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

pub(super) fn provider_timeout_ms(cfg: &Value, provider_id: &str) -> u64 {
    cfg.pointer(&format!("/provider/{}/options/timeout", provider_id))
        .or_else(|| cfg.pointer(&format!("/providers/{}/options/timeout", provider_id)))
        .and_then(|v| v.as_u64())
        .filter(|&t| t > 0)
        .unwrap_or(120_000)
}

pub(super) fn compute_step_cost(cfg: &Value, provider_id: &str, model_id: &str, usage: &StepUsage) -> f64 {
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

pub(super) fn classify_provider_error(status: Option<u16>, err_txt: &str) -> &'static str {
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

pub(super) async fn sleep_abortable(rt: &LlmRuntime, session_id: &str, total_ms: u64) -> bool {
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

pub(super) async fn send_abortable(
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

pub(super) async fn run_tool_abortable<F, T>(rt: &LlmRuntime, session_id: &str, fut: F) -> Result<T, ()>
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_classifies_provider_errors() {
        assert_eq!(classify_provider_error(Some(401), "bad key"), "provider.auth");
        assert_eq!(classify_provider_error(Some(429), "slow down"), "provider.rate-limit");
        assert_eq!(classify_provider_error(Some(413), "too big"), "provider.payload-too-large");
        assert_eq!(classify_provider_error(Some(503), "down"), "provider.server");
        assert_eq!(classify_provider_error(None, "reset"), "provider.transport");
        assert_eq!(
            classify_provider_error(Some(400), "violated safety content_filter"),
            "provider.content-filter"
        );
    }

    #[test]
    fn telemetry_computes_tiered_step_cost_and_timeout() {
        let cfg = json!({
            "provider": {
                "p1": {
                    "options": { "timeout": 45000 },
                    "models": {
                        "m1": {
                            "cost": [
                                { "input": 1.0, "output": 2.0 },
                                { "tier": { "size": 100000 }, "input": 3.0, "output": 6.0 }
                            ]
                        }
                    }
                }
            }
        });
        assert_eq!(provider_timeout_ms(&cfg, "p1"), 45000);
        assert_eq!(provider_timeout_ms(&cfg, "missing"), 120_000);
        let small = StepUsage { input: 500, output: 1000, ..Default::default() };
        assert!((compute_step_cost(&cfg, "p1", "m1", &small) - 0.0025).abs() < 1e-9);
        let large = StepUsage { input: 100_000, output: 1000, ..Default::default() };
        assert!((compute_step_cost(&cfg, "p1", "m1", &large) - 0.306).abs() < 1e-9);
    }
}
