use super::run_agent_turn_with_context;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};
use serde_json::{json, Value};
use std::sync::Arc;

const MAX_SUBAGENT_DEPTH: usize = 1;
const MAX_CONCURRENT_SUBAGENTS: usize = 4;

pub(super) fn unregister_aborted_child(rt: &LlmRuntime, parent_sid: &str, child_sid: &str) {
    rt.with_store(|store| {
        if let Some(p) = store.sessions.get_mut(parent_sid) {
            if let Some(arr) = p.get_mut("activeSubagents").and_then(|v| v.as_array_mut()) {
                arr.retain(|v| v.as_str() != Some(child_sid));
            }
            if p.as_object()
                .map(|o| o.contains_key("pendingSubagentWake"))
                .unwrap_or(false)
            {
                if let Some(obj) = p.as_object_mut() {
                    obj.remove("pendingSubagentWake");
                }
            }
            rt.save_store(store);
        }
    });
}

pub(super) fn parse_provider_model(raw: &str, fallback_pid: &str) -> (String, String) {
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

pub(super) fn take_parent_wake_payload(s: &mut Value) -> Option<(String, String, String, String)> {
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

pub(super) fn spawn_parent_wakeup_after_idle(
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

pub(super) async fn record_and_maybe_wake_parent(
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

pub(super) async fn execute_task_subagent(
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

    let sub_agent = crate::session::agent::resolve_agent(workspace_dir, subagent_type);
    if sub_agent.mode != crate::session::agent::AgentMode::Subagent {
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

    let parent_agent = crate::session::agent::resolve_agent(workspace_dir, parent_agent_name);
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

    let limit_exceeded = rt.with_store(|store| {
        store
            .sessions
            .get(parent_session_id)
            .and_then(|p| p.get("activeSubagents"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                let already_present = arr
                    .iter()
                    .any(|v| v.as_str() == Some(child_session_id.as_str()));
                let active_other_count = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .filter(|sid| *sid != child_session_id.as_str() && rt.is_active_run(sid))
                    .count();
                !already_present && active_other_count >= MAX_CONCURRENT_SUBAGENTS
            })
            .unwrap_or(false)
    });
    if limit_exceeded {
        return json!({
            "error": format!(
                "Subagent concurrency limit ({}) reached for session '{}'",
                MAX_CONCURRENT_SUBAGENTS, parent_session_id
            )
        });
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subagent_parses_provider_and_model_prefix() {
        assert_eq!(
            parse_provider_model("anthropic/claude-sonnet-4", "openai"),
            ("anthropic".to_string(), "claude-sonnet-4".to_string())
        );
        assert_eq!(
            parse_provider_model("gpt-5", "openai"),
            ("openai".to_string(), "gpt-5".to_string())
        );
    }

    #[tokio::test]
    async fn subagent_enforces_depth_and_concurrency_limits() {
        struct LocalHost {
            store: std::sync::Mutex<arunika_contracts::SessionStoreData>,
            runs: std::sync::Mutex<std::collections::HashMap<String, bool>>,
        }
        impl arunika_contracts::LlmHostContext for LocalHost {
            fn with_session_store(
                &self,
                f: &mut dyn FnMut(&mut arunika_contracts::SessionStoreData),
            ) {
                f(&mut self.store.lock().unwrap_or_else(|e| e.into_inner()));
            }
            fn set_active_run(&self, session_id: &str, running: bool) {
                let mut g = self.runs.lock().unwrap_or_else(|e| e.into_inner());
                if running {
                    g.insert(session_id.to_string(), true);
                } else {
                    g.remove(session_id);
                }
            }
            fn is_active_run(&self, session_id: &str) -> bool {
                self.runs.lock().unwrap_or_else(|e| e.into_inner()).get(session_id).copied().unwrap_or(false)
            }
        }
        struct LocalTools;
        impl arunika_contracts::ToolExecutor for LocalTools {
            fn tool_definitions(&self) -> Vec<Value> {
                Vec::new()
            }
            fn repair_tool_args(&self, raw: &str) -> Result<Value, String> {
                Ok(json!({ "raw": raw }))
            }
            fn bound_output(&self, _tool_name: &str, output: &str) -> (String, bool) {
                (output.to_string(), false)
            }
            fn execute<'a>(
                &'a self,
                _ctx: arunika_contracts::ToolExecutionContext,
                _name: &'a str,
                _args: &'a Value,
            ) -> arunika_contracts::BoxFuture<'a, Value> {
                Box::pin(async { json!({}) })
            }
        }

        let host = Arc::new(LocalHost {
            store: std::sync::Mutex::new(arunika_contracts::SessionStoreData::default()),
            runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        });
        let rt = Arc::new(LlmRuntime::new(host, Arc::new(LocalTools)));

        let depth_err = execute_task_subagent(
            &rt,
            "ses_parent",
            ".",
            "openai",
            "gpt-5",
            "build",
            &json!({ "prompt": "do work", "subagent_type": "general" }),
            MAX_SUBAGENT_DEPTH,
        )
        .await;
        assert!(depth_err["error"]
            .as_str()
            .unwrap_or("")
            .contains("depth limit"));

        rt.with_store(|s| {
            s.sessions.insert(
                "ses_parent".to_string(),
                json!({
                    "id": "ses_parent",
                    "activeSubagents": ["c1", "c2", "c3", "c4"]
                }),
            );
        });
        for cid in ["c1", "c2", "c3", "c4"] {
            rt.set_active_run(cid, true);
        }

        let conc_err = execute_task_subagent(
            &rt,
            "ses_parent",
            ".",
            "openai",
            "gpt-5",
            "build",
            &json!({ "prompt": "5th child", "subagent_type": "general" }),
            0,
        )
        .await;
        assert!(conc_err["error"]
            .as_str()
            .unwrap_or("")
            .contains("concurrency limit"));

        unregister_aborted_child(&rt, "ses_parent", "c4");
        rt.with_store(|s| {
            let active = s.sessions["ses_parent"]["activeSubagents"]
                .as_array()
                .unwrap();
            assert_eq!(active.len(), 3);
        });
    }
}
