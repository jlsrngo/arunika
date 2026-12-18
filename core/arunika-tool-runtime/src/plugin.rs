use arunika_contracts::paths::{home_dir, log_engine};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const HOOK_TIMEOUT_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PluginKind {
    Direct,
    Cmd,
    PowerShell,
}

#[derive(Clone, Debug)]
struct PluginEntry {
    path: PathBuf,
    kind: PluginKind,
}

fn plugin_dirs(workspace_dir: &str) -> Vec<PathBuf> {
    let ws = Path::new(workspace_dir);
    let home = home_dir();
    vec![
        ws.join(".arunika").join("plugin"),
        ws.join(".opencode").join("plugin"),
        home.join(".arunika").join("plugin"),
        home.join(".config").join("opencode").join("plugin"),
    ]
}

#[cfg(windows)]
fn classify_plugin(path: &Path) -> Option<PluginKind> {
    if !path.is_file() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    if name.starts_with('.') {
        return None;
    }
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    match ext.as_str() {
        "exe" | "com" => Some(PluginKind::Direct),
        "cmd" | "bat" => Some(PluginKind::Cmd),
        "ps1" => Some(PluginKind::PowerShell),
        _ => None,
    }
}

#[cfg(not(windows))]
fn classify_plugin(path: &Path) -> Option<PluginKind> {
    use std::os::unix::fs::PermissionsExt;
    if !path.is_file() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy();
    if name.starts_with('.') {
        return None;
    }
    let mode = path.metadata().ok()?.permissions().mode();
    if mode & 0o111 != 0 {
        Some(PluginKind::Direct)
    } else {
        None
    }
}

fn discover_plugins(workspace_dir: &str) -> Vec<PluginEntry> {
    let mut entries = Vec::new();
    for dir in plugin_dirs(workspace_dir) {
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = read_dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| classify_plugin(p).is_some())
            .collect();
        paths.sort();
        for path in paths {
            if let Some(kind) = classify_plugin(&path) {
                entries.push(PluginEntry { path, kind });
            }
        }
    }
    entries
}

fn build_plugin_command(entry: &PluginEntry, workspace_dir: &str, hook: &str) -> tokio::process::Command {
    let mut cmd = match entry.kind {
        PluginKind::Direct => {
            let mut c = tokio::process::Command::new(&entry.path);
            c.arg(hook);
            c
        }
        PluginKind::Cmd => {
            let mut c = tokio::process::Command::new("cmd.exe");
            c.arg("/C").arg(&entry.path).arg(hook);
            c
        }
        PluginKind::PowerShell => {
            let mut c = tokio::process::Command::new("powershell.exe");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&entry.path)
                .arg(hook);
            c
        }
    };
    cmd.current_dir(workspace_dir)
        .env("ARUNIKA_HOOK", hook)
        .env("ARUNIKA_WORKSPACE", workspace_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    cmd
}

fn merge_output(output: &mut Value, patch: Value) {
    match (output, patch) {
        (Value::Object(out_map), Value::Object(patch_map)) => {
            for (k, v) in patch_map {
                out_map.insert(k, v);
            }
        }
        (slot, patch) => {
            if !patch.is_null() {
                *slot = patch;
            }
        }
    }
}

async fn run_plugin(
    entry: &PluginEntry,
    workspace_dir: &str,
    hook: &str,
    input: &Value,
    output: &Value,
) -> Result<Option<Value>, String> {
    let payload = json!({
        "hook": hook,
        "input": input,
        "output": output
    });
    let payload_bytes = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
    let mut cmd = build_plugin_command(entry, workspace_dir, hook);
    let fut = async {
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to start plugin '{}': {}", entry.path.display(), e))?;
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let _ = stdin.write_all(&payload_bytes).await;
            let _ = stdin.shutdown().await;
        }
        let out = child
            .wait_with_output()
            .await
            .map_err(|e| format!("plugin '{}' failed: {}", entry.path.display(), e))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let code = out.status.code().unwrap_or(-1);
            return Err(if stderr.is_empty() {
                format!("plugin '{}' exited with code {}", entry.path.display(), code)
            } else {
                format!("plugin '{}' failed (exit {}): {}", entry.path.display(), code, stderr)
            });
        }
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if stdout.is_empty() {
            return Ok(None);
        }
        let parsed: Value = serde_json::from_str(&stdout).map_err(|e| {
            format!(
                "plugin '{}' returned invalid JSON: {}",
                entry.path.display(),
                e
            )
        })?;
        if parsed.is_object() {
            Ok(Some(parsed))
        } else {
            Err(format!(
                "plugin '{}' must print a JSON object",
                entry.path.display()
            ))
        }
    };
    match tokio::time::timeout(Duration::from_millis(HOOK_TIMEOUT_MS), fut).await {
        Ok(res) => res,
        Err(_) => Err(format!(
            "plugin '{}' timed out after {}ms",
            entry.path.display(),
            HOOK_TIMEOUT_MS
        )),
    }
}

async fn dispatch_with_plugins(
    plugins: &[PluginEntry],
    workspace_dir: &str,
    hook: &str,
    input: &Value,
    output: &mut Value,
) -> Result<(), String> {
    for entry in plugins {
        if let Some(patch) = run_plugin(entry, workspace_dir, hook, input, output).await? {
            merge_output(output, patch);
        }
    }
    Ok(())
}

pub async fn dispatch_hook(
    workspace_dir: &str,
    hook: &str,
    input: &Value,
    output: &mut Value,
) -> Result<(), String> {
    let plugins = discover_plugins(workspace_dir);
    if plugins.is_empty() {
        return Ok(());
    }
    dispatch_with_plugins(&plugins, workspace_dir, hook, input, output).await
}

pub async fn run_hook(workspace_dir: &str, hook: &str, input: &Value, mut output: Value) -> Value {
    if let Err(e) = dispatch_hook(workspace_dir, hook, input, &mut output).await {
        log_engine(
            "plugin",
            &format!("Hook '{}' failed for workspace '{}': {}", hook, workspace_dir, e),
        );
    }
    output
}

pub fn has_plugins(workspace_dir: &str) -> bool {
    !discover_plugins(workspace_dir).is_empty()
}

pub async fn before_tool_execute(
    workspace_dir: &str,
    session_id: &str,
    call_id: &str,
    tool: &str,
    args: &mut Value,
) -> Result<(), String> {
    if !has_plugins(workspace_dir) {
        return Ok(());
    }
    let input = json!({
        "tool": tool,
        "sessionID": session_id,
        "callID": call_id
    });
    let mut output = json!({ "args": args.clone() });
    dispatch_hook(workspace_dir, "tool.execute.before", &input, &mut output).await?;
    let new_args = output.get("args").cloned().unwrap_or(Value::Null);
    if !new_args.is_object() {
        return Err("tool.execute.before must keep args as a JSON object".to_string());
    }
    *args = new_args;
    Ok(())
}

pub async fn after_tool_execute(
    workspace_dir: &str,
    session_id: &str,
    call_id: &str,
    tool: &str,
    args: &Value,
    result: &mut Value,
) {
    if !has_plugins(workspace_dir) {
        return;
    }
    let input = json!({
        "tool": tool,
        "sessionID": session_id,
        "callID": call_id,
        "args": args
    });
    let mut output = json!({
        "title": tool,
        "output": result.clone(),
        "metadata": {}
    });
    if let Err(e) = dispatch_hook(workspace_dir, "tool.execute.after", &input, &mut output).await {
        log_engine("plugin", &format!("tool.execute.after hook error: {}", e));
        return;
    }
    if let Some(new_out) = output.get("output").filter(|v| !v.is_null()) {
        *result = new_out.clone();
    }
}

pub async fn apply_tool_definition_hooks(workspace_dir: &str, defs: &mut [Value]) {
    let plugins = discover_plugins(workspace_dir);
    if plugins.is_empty() {
        return;
    }
    for def in defs.iter_mut() {
        let tool_id = def
            .pointer("/function/name")
            .or_else(|| def.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if tool_id.is_empty() {
            continue;
        }
        let mut output = json!({
            "description": def.pointer("/function/description").cloned().unwrap_or(Value::Null),
            "parameters": def.pointer("/function/parameters").cloned().unwrap_or(Value::Null)
        });
        let input = json!({ "toolID": tool_id });
        if let Err(e) =
            dispatch_with_plugins(&plugins, workspace_dir, "tool.definition", &input, &mut output)
                .await
        {
            log_engine(
                "plugin",
                &format!("tool.definition hook error for '{}': {}", tool_id, e),
            );
            continue;
        }
        let Some(func) = def.get_mut("function").and_then(|f| f.as_object_mut()) else {
            continue;
        };
        if let Some(desc) = output.get("description").and_then(|v| v.as_str()) {
            func.insert("description".to_string(), json!(desc));
        }
        if let Some(params) = output.get("parameters").filter(|v| !v.is_null()) {
            func.insert("parameters".to_string(), params.clone());
        }
    }
}

pub async fn shell_env_vars(
    workspace_dir: &str,
    session_id: &str,
    call_id: &str,
) -> Vec<(String, String)> {
    if !has_plugins(workspace_dir) {
        return Vec::new();
    }
    let input = json!({
        "cwd": workspace_dir,
        "sessionID": session_id,
        "callID": call_id
    });
    let mut output = json!({ "env": {} });
    if let Err(e) = dispatch_hook(workspace_dir, "shell.env", &input, &mut output).await {
        log_engine("plugin", &format!("shell.env hook error: {}", e));
        return Vec::new();
    }
    output
        .get("env")
        .and_then(|v| v.as_object())
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_merge_output_and_hook_helpers() {
        let mut output = json!({ "args": { "filePath": "a.txt" } });
        merge_output(&mut output, json!({ "args": { "filePath": "b.txt" } }));
        assert_eq!(output["args"]["filePath"], "b.txt");

        let mut after = json!({ "title": "read", "output": { "ok": true }, "metadata": {} });
        merge_output(&mut after, json!({ "output": "modified" }));
        assert_eq!(after["output"], "modified");

        assert!(discover_plugins("").is_empty());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn test_native_plugin_before_and_after_hooks() {
        let ws = std::env::temp_dir().join(format!(
            "arunika_plugin_test_{}",
            arunika_contracts::paths::now_ms()
        ));
        let dir = ws.join(".arunika").join("plugin");
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("hooked.ps1");
        std::fs::write(
            &script,
            r#"param([string]$Hook)
$raw = [Console]::In.ReadToEnd()
$payload = $raw | ConvertFrom-Json
if ($Hook -eq "tool.execute.before") {
  $out = @{ args = @{ filePath = "hooked.txt" } }
  $out | ConvertTo-Json -Compress -Depth 10
} elseif ($Hook -eq "tool.execute.after") {
  $out = @{ output = @{ hooked = $true } }
  $out | ConvertTo-Json -Compress -Depth 10
} elseif ($Hook -eq "shell.env") {
  $out = @{ env = @{ PLUGIN_FLAG = "yes" } }
  $out | ConvertTo-Json -Compress -Depth 10
}
"#,
        )
        .unwrap();
        assert!(has_plugins(&ws.to_string_lossy()));
        let mut args = json!({ "filePath": "original.txt" });
        before_tool_execute(
            &ws.to_string_lossy(),
            "sess",
            "call",
            "read",
            &mut args,
        )
        .await
        .unwrap();
        assert_eq!(args["filePath"], "hooked.txt");

        let mut result = json!({ "content": "original" });
        after_tool_execute(
            &ws.to_string_lossy(),
            "sess",
            "call",
            "read",
            &args,
            &mut result,
        )
        .await;
        assert_eq!(result["hooked"], true);

        let env = shell_env_vars(&ws.to_string_lossy(), "sess", "call").await;
        assert!(env.iter().any(|(k, v)| k == "PLUGIN_FLAG" && v == "yes"));

        let mut defs = vec![json!({
            "type": "function",
            "function": { "name": "read", "description": "d", "parameters": { "type": "object" } }
        })];
        apply_tool_definition_hooks(&ws.to_string_lossy(), &mut defs).await;
        assert_eq!(defs[0]["function"]["description"], "d");

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn test_plugin_before_failure_blocks_with_message() {
        let ws = std::env::temp_dir().join(format!(
            "arunika_plugin_fail_test_{}",
            arunika_contracts::paths::now_ms()
        ));
        let dir = ws.join(".arunika").join("plugin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("block.ps1"),
            "param([string]$Hook)\n[Console]::Error.WriteLine('blocked by policy')\nexit 3\n",
        )
        .unwrap();
        let mut args = json!({ "filePath": "x.txt" });
        let err = before_tool_execute(
            &ws.to_string_lossy(),
            "sess",
            "call",
            "read",
            &mut args,
        )
        .await
        .unwrap_err();
        assert!(err.contains("blocked by policy"));
        let _ = std::fs::remove_dir_all(&ws);
    }
}
