use arunika_contracts::paths::arunika_config_dir;
use rhai::{Dynamic, Engine, EvalAltResult, Position, Scope};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

use super::mcp;

const MAX_SCRIPT_CHARS: usize = 50_000;
const MAX_OPERATIONS: u64 = 500_000;
const EXECUTION_TIMEOUT_MS: u64 = 30_000;

pub fn code_mode_enabled() -> bool {
    if let Ok(v) = std::env::var("ARUNIKA_CODE_MODE") {
        let v = v.trim().to_ascii_lowercase();
        if !v.is_empty() {
            return matches!(v.as_str(), "1" | "true" | "yes" | "on");
        }
    }
    let cfg_path = arunika_config_dir().join("arunika.json");
    let Ok(raw) = std::fs::read_to_string(cfg_path) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    val.get("experimentalCodeMode")
        .or_else(|| val.pointer("/experimental/codeMode"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn execute_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "execute",
            "description": "Run a confined orchestration script with access to connected MCP tools. Scripts use Rhai syntax (JavaScript-like). Call `mcp(\"server.tool\", #{ arg: value })` to invoke a connected MCP tool and return its JSON result. Use `mcp_tools()` to list available tool names. Example: let rows = mcp(\"server.list_items\", #{ limit: 5 }); rows",
            "parameters": {
                "type": "object",
                "properties": {
                    "code": {
                        "type": "string",
                        "description": "Script body executed by the confined interpreter."
                    }
                },
                "required": ["code"]
            }
        }
    })
}

pub async fn execute_code_mode(workspace_dir: &str, arguments: &Value) -> Value {
    let Some(code) = arguments
        .get("code")
        .or_else(|| arguments.get("script"))
        .and_then(|v| v.as_str())
    else {
        return json!({ "error": "code is required" });
    };
    if code.len() > MAX_SCRIPT_CHARS {
        return json!({
            "error": format!("Script too large: {} chars exceeds {} limit", code.len(), MAX_SCRIPT_CHARS)
        });
    }
    let (_, tools) = mcp::discover_mcp_tools(workspace_dir).await;
    if tools.is_empty() {
        return json!({ "error": "Code mode requires at least one connected MCP tool" });
    }
    let ws = workspace_dir.to_string();
    let code_owned = code.to_string();
    let handle = Handle::current();
    let joined = tokio::task::spawn_blocking(move || {
        run_script(&handle, &ws, &tools, &code_owned)
    })
    .await;
    match joined {
        Ok(result) => result,
        Err(e) => json!({ "ok": false, "error": format!("Code mode execution task failed: {}", e) }),
    }
}

fn run_script(
    handle: &Handle,
    workspace_dir: &str,
    tools: &[mcp::McpToolSpec],
    code: &str,
) -> Value {
    let mut engine = Engine::new();
    let _ = engine.set_max_operations(MAX_OPERATIONS);
    let _ = engine.set_max_expr_depths(64, 32);
    engine.set_max_string_size(1_000_000);
    engine.set_max_array_size(10_000);
    engine.set_max_map_size(10_000);

    let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let logs_print = logs.clone();
    engine.on_print(move |s| {
        if let Ok(mut l) = logs_print.lock() {
            if l.len() < 200 {
                l.push(s.to_string());
            }
        }
    });

    let started = Instant::now();
    engine.on_progress(move |_| {
        if started.elapsed() > Duration::from_millis(EXECUTION_TIMEOUT_MS) {
            Some(Dynamic::from(format!(
                "Execution timed out after {}ms",
                EXECUTION_TIMEOUT_MS
            )))
        } else {
            None
        }
    });

    let catalog: Arc<Vec<(Vec<String>, mcp::McpToolSpec)>> = Arc::new(
        tools
            .iter()
            .map(|spec| {
                let mut aliases = vec![
                    spec.full_name.clone(),
                    spec.remote_name.clone(),
                    format!("{}.{}", spec.server, spec.remote_name),
                ];
                let lower_remote = spec.remote_name.to_lowercase();
                let lower_full = spec.full_name.to_lowercase();
                aliases.push(lower_remote);
                aliases.push(lower_full);
                aliases.sort();
                aliases.dedup();
                (aliases, spec.clone())
            })
            .collect(),
    );
    let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    {
        let catalog = catalog.clone();
        let calls = calls.clone();
        let handle = handle.clone();
        let ws = workspace_dir.to_string();
        engine.register_fn(
            "mcp",
            move |name: &str, args: Dynamic| -> Result<Dynamic, Box<EvalAltResult>> {
                let spec = catalog
                    .iter()
                    .find_map(|(aliases, spec)| {
                        aliases
                            .iter()
                            .any(|a| a.eq_ignore_ascii_case(name))
                            .then(|| spec.clone())
                    })
                    .ok_or_else(|| {
                        let available: Vec<String> = catalog
                            .iter()
                            .map(|(_, s)| s.full_name.clone())
                            .collect();
                        Box::new(EvalAltResult::ErrorRuntime(
                            format!(
                                "Unknown MCP tool '{}'. Available: {}",
                                name,
                                available.join(", ")
                            )
                            .into(),
                            Position::NONE,
                        ))
                    })?;
                let args_json: Value = if args.is_unit() {
                    json!({})
                } else {
                    rhai::serde::from_dynamic(&args).map_err(|e| {
                        Box::new(EvalAltResult::ErrorRuntime(
                            format!("Invalid arguments for '{}': {}", name, e).into(),
                            Position::NONE,
                        ))
                    })?
                };
                if let Ok(mut c) = calls.lock() {
                    if c.len() >= 100 {
                        return Err(Box::new(EvalAltResult::ErrorRuntime(
                            "MCP tool call limit exceeded (100)".into(),
                            Position::NONE,
                        )));
                    }
                    c.push(spec.full_name.clone());
                }
                let out = handle.block_on(mcp::call_mcp_tool(&ws, &spec, &args_json));
                rhai::serde::to_dynamic(&out).map_err(|e| {
                    Box::new(EvalAltResult::ErrorRuntime(
                        format!("Failed to convert MCP result: {}", e).into(),
                        Position::NONE,
                    ))
                })
            },
        );
    }
    {
        let catalog = catalog.clone();
        engine.register_fn("mcp_tools", move || -> rhai::Array {
            catalog
                .iter()
                .map(|(_, s)| Dynamic::from(s.full_name.clone()))
                .collect()
        });
    }

    let mut scope = Scope::new();
    let eval = engine.eval_with_scope::<Dynamic>(&mut scope, code);
    let tool_calls = calls.lock().map(|c| c.clone()).unwrap_or_default();
    let log_lines = logs.lock().map(|l| l.clone()).unwrap_or_default();
    match eval {
        Ok(val) => {
            let result: Value = if val.is_unit() {
                Value::Null
            } else {
                rhai::serde::from_dynamic(&val).unwrap_or_else(|_| json!(val.to_string()))
            };
            json!({
                "ok": true,
                "result": result,
                "toolCalls": tool_calls,
                "logs": log_lines
            })
        }
        Err(e) => json!({
            "ok": false,
            "error": e.to_string(),
            "toolCalls": tool_calls,
            "logs": log_lines
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_execute_tool_definition_schema() {
        let def = execute_tool_definition();
        assert_eq!(def["function"]["name"], "execute");
        assert_eq!(def["function"]["parameters"]["required"][0], "code");
    }

    #[tokio::test]
    async fn test_confined_script_success_logs_and_limits() {
        let handle = Handle::current();
        let out = run_script(&handle, ".", &[], "print(\"hello\"); let x = 2; x * 21");
        assert_eq!(out["ok"], true);
        assert_eq!(out["result"], 42);
        assert_eq!(out["logs"][0], "hello");

        let err = run_script(&handle, ".", &[], "mcp(\"missing.tool\", #{})");
        assert_eq!(err["ok"], false);
        assert!(err["error"].as_str().unwrap_or("").contains("Unknown MCP tool"));

        let loop_out = run_script(&handle, ".", &[], "loop {}");
        assert_eq!(loop_out["ok"], false);

        let missing = execute_code_mode(".", &json!({})).await;
        assert!(missing["error"].as_str().unwrap_or("").contains("code is required"));
    }
}
