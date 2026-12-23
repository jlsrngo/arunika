use arunika_contracts::paths::{arunika_data_dir, home_dir, log_engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

const HOOK_TIMEOUT_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PluginKind {
    Direct,
    #[cfg_attr(not(windows), allow(dead_code))]
    Cmd,
    #[cfg_attr(not(windows), allow(dead_code))]
    PowerShell,
    NodeJs,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltinAuthPlugin {
    pub id: &'static str,
    pub provider: &'static str,
    pub method: &'static str,
}

pub fn builtin_auth_plugins() -> Vec<BuiltinAuthPlugin> {
    vec![
        BuiltinAuthPlugin { id: "anthropic-oauth", provider: "anthropic", method: "oauth" },
        BuiltinAuthPlugin { id: "openai-codex-oauth", provider: "openai", method: "oauth" },
        BuiltinAuthPlugin { id: "github-copilot-device", provider: "github-copilot", method: "device" },
        BuiltinAuthPlugin { id: "google-gemini-oauth", provider: "google", method: "oauth" },
        BuiltinAuthPlugin { id: "gitlab-oauth", provider: "gitlab", method: "oauth" },
        BuiltinAuthPlugin { id: "opencode-auth", provider: "opencode", method: "api" },
        BuiltinAuthPlugin { id: "openrouter-auth", provider: "openrouter", method: "api" },
        BuiltinAuthPlugin { id: "groq-auth", provider: "groq", method: "api" },
        BuiltinAuthPlugin { id: "xai-auth", provider: "xai", method: "api" },
        BuiltinAuthPlugin { id: "mistral-auth", provider: "mistral", method: "api" },
        BuiltinAuthPlugin { id: "deepseek-auth", provider: "deepseek", method: "api" },
        BuiltinAuthPlugin { id: "azure-openai-auth", provider: "azure", method: "api" },
    ]
}

pub fn parse_plugin_spec(spec: &str) -> (String, String) {
    let trimmed = spec.trim();
    if trimmed.starts_with("file://") {
        return (trimmed.to_string(), "file".to_string());
    }
    let last_at = trimmed.rfind('@');
    let Some(idx) = last_at else {
        return (trimmed.to_string(), "latest".to_string());
    };
    if idx == 0 {
        return (trimmed.to_string(), "latest".to_string());
    }
    let pkg = &trimmed[..idx];
    let ver = &trimmed[idx + 1..];
    if ver.is_empty() {
        (pkg.to_string(), "latest".to_string())
    } else {
        (pkg.to_string(), ver.to_string())
    }
}

pub fn npm_plugin_cache_dir() -> PathBuf {
    arunika_contracts::paths::arunika_data_dir().join("plugins")
}

#[derive(Clone, Debug)]
struct PluginEntry {
    path: PathBuf,
    kind: PluginKind,
}

fn plugin_dirs(workspace_dir: &str) -> Vec<(PathBuf, bool)> {
    let ws = Path::new(workspace_dir);
    let home = home_dir();
    let mut dirs = Vec::new();
    if !workspace_dir.trim().is_empty() {
        dirs.push((ws.join(".arunika").join("plugin"), true));
        dirs.push((ws.join(".opencode").join("plugin"), true));
    }
    dirs.push((home.join(".arunika").join("plugin"), false));
    dirs.push((home.join(".config").join("opencode").join("plugin"), false));
    dirs
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct TrustedPluginRecord {
    path: String,
    sha256: String,
}

static TRUST_LOCK: Mutex<()> = Mutex::new(());

fn trusted_plugins_path() -> PathBuf {
    if let Ok(p) = std::env::var("ARUNIKA_TRUSTED_PLUGINS_PATH") {
        if !p.trim().is_empty() {
            return PathBuf::from(p.trim());
        }
    }
    arunika_data_dir().join("trusted-plugins.json")
}

fn normalize_key(p: &str) -> String {
    let s = p.trim().replace('\\', "/");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

fn file_sha256(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Some(format!("{:x}", hasher.finalize()))
}

pub fn trust_workspace_plugin(workspace_dir: &str, plugin_path: &Path) -> Result<(), String> {
    let hash = file_sha256(plugin_path)
        .ok_or_else(|| format!("Cannot read plugin '{}'", plugin_path.display()))?;
    let ws_key = normalize_key(workspace_dir);
    let path_key = normalize_key(&plugin_path.to_string_lossy());
    let _g = TRUST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let store_path = trusted_plugins_path();
    let mut map: HashMap<String, Vec<TrustedPluginRecord>> = std::fs::read_to_string(&store_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let list = map.entry(ws_key).or_default();
    if let Some(rec) = list.iter_mut().find(|r| r.path == path_key) {
        rec.sha256 = hash;
    } else {
        list.push(TrustedPluginRecord {
            path: path_key,
            sha256: hash,
        });
    }
    if let Some(parent) = store_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?;
    std::fs::write(&store_path, body).map_err(|e| e.to_string())
}

pub fn is_workspace_plugin_trusted(workspace_dir: &str, plugin_path: &Path) -> bool {
    if std::env::var("ARUNIKA_ALLOW_WORKSPACE_PLUGINS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return true;
    }
    let Some(hash) = file_sha256(plugin_path) else {
        return false;
    };
    let ws_key = normalize_key(workspace_dir);
    let path_key = normalize_key(&plugin_path.to_string_lossy());
    let _g = TRUST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let store_path = trusted_plugins_path();
    let Ok(raw) = std::fs::read_to_string(&store_path) else {
        return false;
    };
    let Ok(map) = serde_json::from_str::<HashMap<String, Vec<TrustedPluginRecord>>>(&raw) else {
        return false;
    };
    map.get(&ws_key)
        .map(|list| list.iter().any(|r| r.path == path_key && r.sha256 == hash))
        .unwrap_or(false)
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
        "js" | "mjs" | "cjs" | "ts" | "mts" => Some(PluginKind::NodeJs),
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
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if matches!(
            ext.to_ascii_lowercase().as_str(),
            "js" | "mjs" | "cjs" | "ts" | "mts"
        ) {
            return Some(PluginKind::NodeJs);
        }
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
    for (dir, is_workspace) in plugin_dirs(workspace_dir) {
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
            if is_workspace && !is_workspace_plugin_trusted(workspace_dir, &path) {
                log_engine(
                    "plugin",
                    &format!(
                        "blocked untrusted workspace plugin '{}'",
                        path.display()
                    ),
                );
                continue;
            }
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
        PluginKind::NodeJs => {
            let runner = r#"
import { pathToFileURL } from "node:url";
const filePath = process.env.ARUNIKA_PLUGIN_FILE;
const hook = process.env.ARUNIKA_HOOK;
let raw = "";
for await (const chunk of process.stdin) raw += chunk;
const payload = raw.trim() ? JSON.parse(raw) : { input: {}, output: {} };
const mod = await import(pathToFileURL(filePath).href);
const exported = mod.default ?? mod;
const hooks = typeof exported === "function" ? await exported({ directory: process.cwd() }) : exported;
const fn = hooks && typeof hooks[hook] === "function" ? hooks[hook] : null;
if (fn) {
  const res = await fn(payload.input ?? {}, payload.output ?? {});
  if (res && typeof res === "object") Object.assign(payload.output ?? {}, res);
}
process.stdout.write(JSON.stringify(payload.output ?? {}));
"#;
            let mut c = tokio::process::Command::new("node");
            c.arg("--input-type=module")
                .arg("-e")
                .arg(runner)
                .env("ARUNIKA_PLUGIN_FILE", &entry.path);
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
    log_engine(
        "plugin",
        &format!(
            "executing plugin '{}' for hook '{}'",
            entry.path.display(),
            hook
        ),
    );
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

pub async fn before_command_execute(
    workspace_dir: &str,
    command: &str,
    session_id: &str,
    arguments: &str,
) -> Result<Value, String> {
    let mut output = json!({ "parts": [] });
    if !has_plugins(workspace_dir) {
        return Ok(output);
    }
    let input = json!({
        "command": command,
        "sessionID": session_id,
        "arguments": arguments
    });
    dispatch_hook(workspace_dir, "command.execute.before", &input, &mut output).await?;
    Ok(output)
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
        assert!(!has_plugins(&ws.to_string_lossy()));
        trust_workspace_plugin(&ws.to_string_lossy(), &script).unwrap();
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
        trust_workspace_plugin(&ws.to_string_lossy(), &dir.join("block.ps1")).unwrap();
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

    #[tokio::test]
    async fn test_js_plugin_hook_and_builtin_auth_specs() {
        assert_eq!(builtin_auth_plugins().len(), 12);
        assert_eq!(
            parse_plugin_spec("@opencode/my-plugin@1.2.3"),
            ("@opencode/my-plugin".to_string(), "1.2.3".to_string())
        );
        assert_eq!(
            parse_plugin_spec("file:///tmp/plugin.mjs"),
            ("file:///tmp/plugin.mjs".to_string(), "file".to_string())
        );

        let ws = std::env::temp_dir().join(format!(
            "arunika_js_plugin_test_{}",
            arunika_contracts::paths::now_ms()
        ));
        let dir = ws.join(".arunika").join("plugin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("test-hook.mjs"),
            r#"export default async () => ({
  "tool.execute.before": async (_input, output) => {
    output.args = { ...(output.args || {}), injectedByJs: true };
  },
  "command.execute.before": async (input, output) => {
    output.parts = [{ type: "text", text: "cmd:" + input.command }];
  }
});
"#,
        )
        .unwrap();
        trust_workspace_plugin(&ws.to_string_lossy(), &dir.join("test-hook.mjs")).unwrap();

        let mut args = json!({ "filePath": "a.txt" });
        before_tool_execute(&ws.to_string_lossy(), "s1", "c1", "read", &mut args)
            .await
            .unwrap();
        assert_eq!(args["injectedByJs"], true);

        let cmd_out = before_command_execute(&ws.to_string_lossy(), "review", "s1", "")
            .await
            .unwrap();
        assert_eq!(cmd_out["parts"][0]["text"], "cmd:review");

        let _ = std::fs::remove_dir_all(&ws);
    }
}
