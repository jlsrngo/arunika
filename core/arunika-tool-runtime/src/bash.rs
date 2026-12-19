use serde_json::{json, Value};
use std::path::Path;

use super::resolve_isolated_path;
use arunika_contracts::ToolHost;

struct KillTreeGuard(Option<u32>);

impl Drop for KillTreeGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.0.take() {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &pid.to_string()])
                    .creation_flags(0x08000000)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            #[cfg(not(windows))]
            {
                let _ = std::process::Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
    }
}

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
    call_id: &str,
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
    if workspace_dir.trim().is_empty() {
        return json!({
            "error": "workspace_not_set",
            "status": "workspace_not_set"
        });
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

    #[cfg(windows)]
    let mut cmd = {
        let mut c = tokio::process::Command::new("cmd.exe");
        c.arg("/C").raw_arg(command);
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = tokio::process::Command::new("/bin/sh");
        c.args(["-c", command]);
        c
    };

    cmd.current_dir(&workdir);
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd.env("PYTHONUTF8", "1");
    for (k, v) in super::plugin::shell_env_vars(workspace_dir, session_id, call_id).await {
        cmd.env(k, v);
    }
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);

    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&scratch_dir);
            return json!({ "error": format!("Failed to execute command: {}", e) });
        }
    };

    let mut guard = KillTreeGuard(child.id());
    let res = match tokio::time::timeout(
        std::time::Duration::from_millis(timeout_ms),
        child.wait_with_output(),
    )
    .await
    {
        Ok(out_res) => {
            guard.0 = None;
            out_res
        }
        Err(_) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("Command timed out after {}ms", timeout_ms),
        )),
    };

    drop(guard);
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
                workspace_dir,
                "command.executed",
                json!({
                    "command": command,
                    "exitCode": exit_code,
                    "sessionID": session_id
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
