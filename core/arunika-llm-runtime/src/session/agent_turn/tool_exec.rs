use super::subagent::{execute_task_subagent, spawn_parent_wakeup_after_idle, take_parent_wake_payload};
use super::telemetry::run_tool_abortable;
use crate::LlmRuntime;
use arunika_contracts::paths::{gen_id, now_ms};
use arunika_contracts::ToolExecutionContext;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) struct ToolBatchOutcome {
    pub(super) aborted: bool,
    pub(super) exited_early: bool,
    pub(super) max_step_rejected_tools: bool,
}

pub(super) async fn execute_step_tool_calls(
    rt: &Arc<LlmRuntime>,
    session_id: &str,
    workspace_dir: &str,
    provider_id: &str,
    model_id: &str,
    assistant_msg_id: &str,
    depth: usize,
    is_last_step: bool,
    tool_calls: Vec<Value>,
    agent: &mut crate::session::agent::ResolvedAgent,
    tools_def: &mut Vec<Value>,
    doom_loop_detector: &mut crate::session::doom_loop::DoomLoopDetector,
    content_parts: &mut Vec<Value>,
    chat_messages: &mut Vec<Value>,
    turn_messages: &mut Vec<Value>,
) -> ToolBatchOutcome {
    let mut aborted = false;
    let mut exited_early = false;
    let max_step_rejected_tools = false;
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
            return ToolBatchOutcome {
                aborted,
                exited_early: true,
                max_step_rejected_tools: true,
            };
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
            let mut fn_name = rt
                .tools()
                .resolve_tool_name(
                    tc.pointer("/function/name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("tool"),
                );
            let args_str = tc
                .pointer("/function/arguments")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");

            let args_val = match rt.tools().repair_tool_args(args_str) {
                Ok(val) => val,
                Err(err) => {
                    let original = fn_name.clone();
                    arunika_contracts::paths::log_engine(
                        "tool",
                        &format!("⚠️ JSON argument syntax error for tool '{}': {}", original, err),
                    );
                    fn_name = "invalid".to_string();
                    json!({ "tool": original, "error": err })
                }
            };
            let args_str = serde_json::to_string(&args_val).unwrap_or_else(|_| args_str.to_string());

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

            let loop_warning = doom_loop_detector.check_and_record(&fn_name, &args_str);
            let perm_check = agent.check_tool_permission_in(Some(workspace_dir), &fn_name, &args_val);
            let mut tool_aborted = false;
            let (tool_out, is_blocked) = if let Err(perm_err) = perm_check {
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
                                        assistant_msg_id: assistant_msg_id.to_string(),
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
                                assistant_msg_id: assistant_msg_id.to_string(),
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
                *agent = crate::session::agent::resolve_agent(workspace_dir, next_agent_name);
                *tools_def = rt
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

    ToolBatchOutcome {
        aborted,
        exited_early,
        max_step_rejected_tools,
    }
}
