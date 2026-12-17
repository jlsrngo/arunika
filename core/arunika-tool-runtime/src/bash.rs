
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

use super::resolve_isolated_path;
use arunika_contracts::ToolHost;

pub fn bash_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "bash",
            "description": include_str!("prompt/bash.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "Shell command to execute. For document fallback, execute python scripts located in .arunika/scratch/*.py (e.g. 'python .arunika/scratch/recap.py')."
                    },
                    "workdir": {
                        "type": "string",
                        "description": "Relative working directory inside workspace. Defaults to '.arunika/scratch'."
                    },
                    "timeout": {
                        "type": "number",
                        "description": "Optional timeout in milliseconds (default 120000, max 600000)."
                    },
                    "description": {
                        "type": "string",
                        "description": "Clear, concise description of what this command does in 5-10 words."
                    }
                },
                "required": ["command"]
            }
        }
    })
}

pub async fn execute_bash(
    host: &dyn ToolHost,
    session_id: &str,
    workspace_dir: &str,
    arguments: &Value,
) -> Value {
    let command = arguments
        .get("command")
        .or_else(|| arguments.get("cmd"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    if command.is_empty() {
        return json!({ "error": "Command is required" });
    }

    let scratch_dir = Path::new(workspace_dir).join(".arunika").join("scratch");
    let _ = std::fs::create_dir_all(&scratch_dir);

    let workdir = if let Some(wd) = arguments.get("workdir").and_then(|v| v.as_str()) {
        match resolve_isolated_path(workspace_dir, wd) {
            Ok(p) => p,
            Err(e) => return json!({ "error": e }),
        }
    } else {
        scratch_dir.clone()
    };

    let timeout_ms = arguments
        .get("timeout")
        .and_then(|v| v.as_u64())
        .unwrap_or(120_000)
        .clamp(100, 600_000);

    let cmd_str = command.to_string();
    let cwd = workdir.clone();
    let session_id_owned = session_id.to_string();
    let workspace_dir_owned = workspace_dir.to_string();

    let blocking = tokio::task::spawn_blocking(move || {
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;
        #[cfg(windows)]
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd.exe");
            c.args(["/C", &cmd_str]);
            c
        } else {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", &cmd_str]);
            c
        };

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        cmd.current_dir(&cwd);
        cmd.env("PYTHONIOENCODING", "utf-8");
        cmd.env("PYTHONUTF8", "1");

        cmd.output()
    });

    let res = match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), blocking).await {
        Ok(join_res) => join_res
            .unwrap_or_else(|e| Err(std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))),
        Err(_) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("Command timed out after {}ms", timeout_ms),
        )),
    };

    let _ = std::fs::remove_dir_all(&scratch_dir);

    match res {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let exit_code = output.status.code().unwrap_or(-1);

            let combined_output = if !stdout.is_empty() && !stderr.is_empty() {
                format!("{}\n\n[stderr]\n{}", stdout, stderr)
            } else if !stdout.is_empty() {
                stdout
            } else if !stderr.is_empty() {
                stderr
            } else {
                "(no output)".to_string()
            };

            host.event_sink().emit(
                &workspace_dir_owned,
                "command.executed",
                json!({
                    "command": command,
                    "exitCode": exit_code,
                    "sessionID": session_id_owned
                }),
            );

            json!({
                "ok": output.status.success(),
                "exitCode": exit_code,
                "output": combined_output
            })
        }
        Err(e) => json!({ "error": format!("Failed to execute command: {}", e) }),
    }
}
