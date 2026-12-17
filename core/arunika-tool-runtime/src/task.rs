use serde_json::{json, Value};

pub fn task_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "task",
            "description": include_str!("prompt/task.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "description": {
                        "type": "string",
                        "description": "A short (3-5 words) description of the task"
                    },
                    "prompt": {
                        "type": "string",
                        "description": "The task for the agent to perform"
                    },
                    "subagent_type": {
                        "type": "string",
                        "enum": ["general", "explore"],
                        "description": "The type of specialized agent to use for this task"
                    },
                    "task_id": {
                        "type": "string",
                        "description": "Optional existing subagent session ID to resume"
                    }
                },
                "required": ["description", "prompt", "subagent_type"]
            }
        }
    })
}
