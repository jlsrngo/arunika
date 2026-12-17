use serde_json::{json, Value};

use arunika_contracts::ToolHost;

pub fn plan_enter_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "plan_enter",
            "description": include_str!("prompt/plan-enter.txt"),
            "parameters": {
                "type": "object",
                "properties": {}
            }
        }
    })
}

pub fn plan_exit_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "plan_exit",
            "description": include_str!("prompt/plan-exit.txt"),
            "parameters": {
                "type": "object",
                "properties": {}
            }
        }
    })
}

fn first_answer_label(reply: &Value) -> String {
    reply
        .pointer("/answers/0/0")
        .or_else(|| reply.pointer("/0/0"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase()
}

pub async fn execute_plan_enter(
    host: &dyn ToolHost,
    session_id: &str,
    assistant_msg_id: &str,
    call_id: &str,
    workspace_dir: &str,
) -> Value {
    let questions = vec![json!({
        "question": "Would you like to switch to the plan agent and create a plan before implementing?",
        "header": "Plan Agent",
        "custom": false,
        "options": [
            { "label": "Yes", "description": "Switch to plan agent to research and design a plan" },
            { "label": "No", "description": "Stay with build agent and continue" }
        ]
    })];

    let reply = host
        .ask_question(session_id, assistant_msg_id, call_id, questions, workspace_dir)
        .await;
    if reply.get("rejected").and_then(|v| v.as_bool()).unwrap_or(false)
        || first_answer_label(&reply) == "no"
    {
        return json!({ "error": "User declined switching to plan agent" });
    }

    json!({
        "title": "Switching to plan agent",
        "switched_agent": "plan",
        "output": "User confirmed switching to plan agent. A plan file will be created at .arunika/plans/."
    })
}

pub async fn execute_plan_exit(
    host: &dyn ToolHost,
    session_id: &str,
    assistant_msg_id: &str,
    call_id: &str,
    workspace_dir: &str,
) -> Value {
    let questions = vec![json!({
        "question": "Plan is complete. Would you like to switch to the build agent and start implementing?",
        "header": "Build Agent",
        "custom": false,
        "options": [
            { "label": "Yes", "description": "Switch to build agent and start implementing the plan" },
            { "label": "No", "description": "Stay with plan agent to continue refining the plan" }
        ]
    })];

    let reply = host
        .ask_question(session_id, assistant_msg_id, call_id, questions, workspace_dir)
        .await;
    if reply.get("rejected").and_then(|v| v.as_bool()).unwrap_or(false)
        || first_answer_label(&reply) == "no"
    {
        return json!({ "error": "User declined switching to build agent" });
    }

    json!({
        "title": "Switching to build agent",
        "switched_agent": "build",
        "output": "User approved switching to build agent. You can now edit files and execute the plan."
    })
}
