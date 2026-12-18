use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const DEFAULT_MCP_TIMEOUT_MS: u64 = 15_000;
const MAX_LIST_PAGES: usize = 1_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum McpTransport {
    Local {
        command: Vec<String>,
        #[serde(default)]
        environment: HashMap<String, String>,
    },
    Remote {
        url: String,
        #[serde(default)]
        headers: HashMap<String, String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    pub enabled: bool,
    pub timeout_ms: u64,
    pub transport: McpTransport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolSpec {
    pub full_name: String,
    pub server: String,
    pub remote_name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerStatus {
    pub name: String,
    pub status: String,
    pub error: Option<String>,
    pub tools: Vec<String>,
}

pub fn sanitize_mcp_ident(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn make_mcp_tool_name(server: &str, tool: &str) -> String {
    format!(
        "mcp_{}_{}",
        sanitize_mcp_ident(server),
        sanitize_mcp_ident(tool)
    )
}

pub fn make_mcp_resource_key(server: &str, uri: &str) -> String {
    let escaped = server.replace('%', "%25").replace(':', "%3A");
    format!("{}:{}", escaped, uri)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceSpec {
    pub key: String,
    pub server: String,
    pub name: String,
    pub uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthTokens {
    pub access_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthClientInfo {
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id_issued_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret_expires_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpAuthEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<McpOAuthTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_info: Option<McpOAuthClientInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_verifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth_state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
}

fn home_dir() -> PathBuf {
    if let Ok(p) = std::env::var("USERPROFILE") {
        return PathBuf::from(p);
    }
    if let Ok(p) = std::env::var("HOME") {
        return PathBuf::from(p);
    }
    PathBuf::from(".")
}

static MCP_AUTH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn mcp_auth_path() -> PathBuf {
    if let Ok(p) = std::env::var("ARUNIKA_MCP_AUTH_PATH") {
        if !p.trim().is_empty() {
            return PathBuf::from(p.trim());
        }
    }
    let primary = arunika_contracts::paths::arunika_data_dir().join("mcp-auth.json");
    if primary.exists() {
        return primary;
    }
    let legacy = home_dir().join(".local").join("share").join("opencode").join("mcp-auth.json");
    if legacy.exists() {
        return legacy;
    }
    primary
}

fn read_mcp_auth_map_unlocked(path: &Path) -> HashMap<String, McpAuthEntry> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, McpAuthEntry>>(&raw).unwrap_or_default()
}

fn write_mcp_auth_map_unlocked(path: &Path, map: &HashMap<String, McpAuthEntry>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

pub fn read_mcp_auth_all() -> HashMap<String, McpAuthEntry> {
    let _guard = MCP_AUTH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read_mcp_auth_map_unlocked(&mcp_auth_path())
}

pub fn get_mcp_auth(mcp_name: &str) -> Option<McpAuthEntry> {
    read_mcp_auth_all().remove(mcp_name)
}

pub fn get_mcp_auth_for_url(mcp_name: &str, server_url: &str) -> Option<McpAuthEntry> {
    let entry = get_mcp_auth(mcp_name)?;
    if entry.server_url.as_deref()? == server_url {
        Some(entry)
    } else {
        None
    }
}

pub fn set_mcp_auth(
    mcp_name: &str,
    mut entry: McpAuthEntry,
    server_url: Option<&str>,
) -> Result<(), String> {
    let _guard = MCP_AUTH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = mcp_auth_path();
    let mut map = read_mcp_auth_map_unlocked(&path);
    if let Some(url) = server_url {
        entry.server_url = Some(url.to_string());
    }
    map.insert(mcp_name.to_string(), entry);
    write_mcp_auth_map_unlocked(&path, &map)
}

pub fn remove_mcp_auth(mcp_name: &str) -> Result<(), String> {
    let _guard = MCP_AUTH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = mcp_auth_path();
    let mut map = read_mcp_auth_map_unlocked(&path);
    map.remove(mcp_name);
    write_mcp_auth_map_unlocked(&path, &map)
}

pub fn update_mcp_tokens(
    mcp_name: &str,
    tokens: McpOAuthTokens,
    server_url: Option<&str>,
) -> Result<(), String> {
    let _guard = MCP_AUTH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = mcp_auth_path();
    let mut map = read_mcp_auth_map_unlocked(&path);
    let entry = map.entry(mcp_name.to_string()).or_default();
    entry.tokens = Some(tokens);
    if let Some(url) = server_url {
        entry.server_url = Some(url.to_string());
    }
    write_mcp_auth_map_unlocked(&path, &map)
}

pub fn update_mcp_oauth_pending(
    mcp_name: &str,
    code_verifier: &str,
    oauth_state: &str,
    server_url: &str,
    client_info: Option<McpOAuthClientInfo>,
) -> Result<(), String> {
    let _guard = MCP_AUTH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = mcp_auth_path();
    let mut map = read_mcp_auth_map_unlocked(&path);
    let entry = map.entry(mcp_name.to_string()).or_default();
    entry.code_verifier = Some(code_verifier.to_string());
    entry.oauth_state = Some(oauth_state.to_string());
    entry.server_url = Some(server_url.to_string());
    if client_info.is_some() {
        entry.client_info = client_info;
    }
    write_mcp_auth_map_unlocked(&path, &map)
}

pub fn effective_remote_headers(
    server_name: &str,
    url: &str,
    headers: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut merged = headers.clone();
    let has_auth = merged
        .keys()
        .any(|k| k.eq_ignore_ascii_case("authorization"));
    if !has_auth {
        if let Some(entry) = get_mcp_auth_for_url(server_name, url) {
            if let Some(tokens) = entry.tokens {
                if !tokens.access_token.trim().is_empty() {
                    merged.insert(
                        "Authorization".to_string(),
                        format!("Bearer {}", tokens.access_token),
                    );
                }
            }
        }
    }
    merged
}

fn merge_mcp_map(target: &mut serde_json::Map<String, Value>, cfg: &Value) {
    if let Some(mcp_obj) = cfg.get("mcp").and_then(|v| v.as_object()) {
        for (k, v) in mcp_obj {
            target.insert(k.clone(), v.clone());
        }
    }
}

pub fn render_mcp_instructions(pairs: &[(String, String)]) -> Option<String> {
    let mut sorted: Vec<&(String, String)> = pairs
        .iter()
        .filter(|(name, text)| !name.trim().is_empty() && !text.trim().is_empty())
        .collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut lines = vec!["<mcp_instructions>".to_string()];
    for (name, text) in sorted {
        lines.push(format!("  <server name=\"{}\">", name));
        for line in text.split('\n') {
            lines.push(format!("    {}", line));
        }
        lines.push("  </server>".to_string());
    }
    lines.push("</mcp_instructions>".to_string());
    Some(lines.join("\n"))
}

pub fn extract_mcp_instructions(cfg: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(mcp_obj) = cfg.get("mcp").and_then(|v| v.as_object()) {
        for (name, val) in mcp_obj {
            let enabled = val.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            if !enabled {
                continue;
            }
            if let Some(text) = val.get("instructions").and_then(|v| v.as_str()) {
                if !text.trim().is_empty() {
                    out.push((name.clone(), text.to_string()));
                }
            }
        }
    }
    out
}

pub fn mcp_instructions_block(workspace_dir: &str) -> Option<String> {
    let mut merged = serde_json::Map::new();
    let home = home_dir();
    let mut candidates = vec![
        home.join(".config").join("arunika").join("arunika.json"),
        home.join(".arunika").join("arunika.json"),
        home.join(".config").join("opencode").join("opencode.json"),
    ];
    if !workspace_dir.trim().is_empty() {
        let root = Path::new(workspace_dir);
        candidates.push(root.join("opencode.json"));
        candidates.push(root.join(".opencode").join("opencode.json"));
        candidates.push(root.join("arunika.json"));
        candidates.push(root.join(".arunika").join("arunika.json"));
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for path in candidates {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                let mut local = serde_json::Map::new();
                merge_mcp_map(&mut local, &val);
                for (k, v) in local {
                    merged.insert(k, v);
                }
                for (name, text) in extract_mcp_instructions(&val) {
                    if let Some(existing) = pairs.iter_mut().find(|(n, _)| *n == name) {
                        existing.1 = text;
                    } else {
                        pairs.push((name, text));
                    }
                }
            }
        }
    }
    for (name, val) in &merged {
        if val.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
            pairs.retain(|(n, _)| n != name);
        }
    }
    render_mcp_instructions(&pairs)
}

pub fn parse_mcp_servers_from_value(mcp_map: &serde_json::Map<String, Value>) -> Vec<McpServerConfig> {
    let mut out = Vec::new();
    for (name, val) in mcp_map {
        let enabled = val.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        let timeout_ms = val
            .get("timeout")
            .and_then(|v| v.as_u64())
            .unwrap_or(DEFAULT_MCP_TIMEOUT_MS)
            .clamp(1_000, 300_000);
        let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "local" || val.get("command").is_some() {
            let command: Vec<String> = val
                .get("command")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            if command.is_empty() {
                continue;
            }
            let mut environment = HashMap::new();
            let env_val = val.get("environment").or_else(|| val.get("env"));
            if let Some(env_obj) = env_val.and_then(|v| v.as_object()) {
                for (ek, ev) in env_obj {
                    if let Some(s) = ev.as_str() {
                        environment.insert(ek.clone(), s.to_string());
                    }
                }
            }
            out.push(McpServerConfig {
                name: name.clone(),
                enabled,
                timeout_ms,
                transport: McpTransport::Local {
                    command,
                    environment,
                },
            });
        } else if kind == "remote" || val.get("url").is_some() {
            let Some(url) = val.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            let mut headers = HashMap::new();
            if let Some(h_obj) = val.get("headers").and_then(|v| v.as_object()) {
                for (hk, hv) in h_obj {
                    if let Some(s) = hv.as_str() {
                        headers.insert(hk.clone(), s.to_string());
                    }
                }
            }
            out.push(McpServerConfig {
                name: name.clone(),
                enabled,
                timeout_ms,
                transport: McpTransport::Remote {
                    url: url.to_string(),
                    headers,
                },
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn load_mcp_servers(workspace_dir: &str) -> Vec<McpServerConfig> {
    let mut merged = serde_json::Map::new();
    let home = home_dir();
    let mut candidates = vec![
        home.join(".config").join("arunika").join("arunika.json"),
        home.join(".arunika").join("arunika.json"),
        home.join(".config").join("opencode").join("opencode.json"),
    ];
    if !workspace_dir.trim().is_empty() {
        let root = Path::new(workspace_dir);
        candidates.push(root.join("opencode.json"));
        candidates.push(root.join(".opencode").join("opencode.json"));
        candidates.push(root.join("arunika.json"));
        candidates.push(root.join(".arunika").join("arunika.json"));
    }
    for path in candidates {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                merge_mcp_map(&mut merged, &val);
            }
        }
    }
    parse_mcp_servers_from_value(&merged)
}

fn parse_sse_or_json_rpc(body: &str, expected_id: u64) -> Result<Value, String> {
    let trimmed = body.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let val: Value = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
        if let Some(err) = val.get("error") {
            return Err(format!("MCP error: {}", err));
        }
        return Ok(val.get("result").cloned().unwrap_or(Value::Null));
    }
    for line in trimmed.lines() {
        let line = line.trim();
        if let Some(data) = line.strip_prefix("data:") {
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(data) {
                if val.get("id").and_then(|v| v.as_u64()) == Some(expected_id)
                    || val.get("result").is_some()
                    || val.get("error").is_some()
                {
                    if let Some(err) = val.get("error") {
                        return Err(format!("MCP error: {}", err));
                    }
                    return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                }
            }
        }
    }
    Err("No matching JSON-RPC result in MCP response".to_string())
}

fn stdio_rpc_session(
    workspace_dir: &str,
    command: &[String],
    environment: &HashMap<String, String>,
    timeout_ms: u64,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let bin = command.first().ok_or_else(|| "Empty MCP command".to_string())?;
    let mut cmd = Command::new(bin);
    cmd.args(&command[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .envs(environment);
    if !workspace_dir.trim().is_empty() {
        cmd.current_dir(workspace_dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn MCP server '{}': {}", bin, e))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Failed to open MCP stdio pipes".to_string());
    };

    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        while let Ok(n) = reader.read_line(&mut line) {
            if n == 0 {
                break;
            }
            if let Ok(val) = serde_json::from_str::<Value>(line.trim()) {
                if tx.send(val).is_err() {
                    break;
                }
            }
            line.clear();
        }
    });

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "arunika", "version": "0.1.0" }
        }
    });
    let init_line = format!("{}\n", init_req);
    if let Err(e) = stdin.write_all(init_line.as_bytes()).and_then(|_| stdin.flush()) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("MCP write failed: {}", e));
    }

    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    let mut init_ok = false;
    while let Some(rem) = deadline.checked_duration_since(std::time::Instant::now()) {
        let Ok(msg) = rx.recv_timeout(rem) else {
            break;
        };
        if msg.get("id").and_then(|v| v.as_u64()) == Some(1) {
            if let Some(err) = msg.get("error") {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("MCP initialize error: {}", err));
            }
            init_ok = true;
            break;
        }
    }
    if !init_ok {
        let _ = child.kill();
        let _ = child.wait();
        return Err("MCP initialize timed out".to_string());
    }

    let initialized_note = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": method,
        "params": params
    });
    let payload = format!("{}\n{}\n", initialized_note, req);
    if let Err(e) = stdin.write_all(payload.as_bytes()).and_then(|_| stdin.flush()) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("MCP request write failed: {}", e));
    }

    let mut result = Err("MCP request timed out".to_string());
    while let Some(rem) = deadline.checked_duration_since(std::time::Instant::now()) {
        let Ok(msg) = rx.recv_timeout(rem) else {
            break;
        };
        if msg.get("id").and_then(|v| v.as_u64()) == Some(2) {
            if let Some(err) = msg.get("error") {
                result = Err(format!("MCP error: {}", err));
            } else {
                result = Ok(msg.get("result").cloned().unwrap_or(Value::Null));
            }
            break;
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    result
}

async fn remote_rpc_session(
    url: &str,
    headers: &HashMap<String, String>,
    timeout_ms: u64,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(format!("Unsupported MCP remote URL scheme: {}", url));
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .map_err(|e| e.to_string())?;

    let mut init_builder = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");
    for (k, v) in headers {
        init_builder = init_builder.header(k.as_str(), v.as_str());
    }
    let init_resp = init_builder
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "arunika", "version": "0.1.0" }
            }
        }))
        .send()
        .await
        .map_err(|e| format!("MCP remote initialize failed: {}", e))?;

    let session_header = init_resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    if !init_resp.status().is_success() {
        return Err(format!("MCP remote initialize HTTP {}", init_resp.status()));
    }
    let init_body = init_resp.text().await.unwrap_or_default();
    let _ = parse_sse_or_json_rpc(&init_body, 1)?;

    let mut notif_builder = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");
    if let Some(ref sid) = session_header {
        notif_builder = notif_builder.header("mcp-session-id", sid);
    }
    for (k, v) in headers {
        notif_builder = notif_builder.header(k.as_str(), v.as_str());
    }
    let _ = notif_builder
        .json(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .send()
        .await;

    let mut req_builder = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");
    if let Some(sid) = session_header {
        req_builder = req_builder.header("mcp-session-id", sid);
    }
    for (k, v) in headers {
        req_builder = req_builder.header(k.as_str(), v.as_str());
    }
    let resp = req_builder
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": method,
            "params": params
        }))
        .send()
        .await
        .map_err(|e| format!("MCP remote request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("MCP remote request HTTP {}", resp.status()));
    }
    let body = resp.text().await.unwrap_or_default();
    parse_sse_or_json_rpc(&body, 2)
}

pub async fn rpc_call(
    workspace_dir: &str,
    server: &McpServerConfig,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    match &server.transport {
        McpTransport::Local {
            command,
            environment,
        } => {
            let ws = workspace_dir.to_string();
            let cmd = command.clone();
            let env = environment.clone();
            let timeout = server.timeout_ms;
            let m = method.to_string();
            tokio::task::spawn_blocking(move || stdio_rpc_session(&ws, &cmd, &env, timeout, &m, params))
                .await
                .map_err(|e| e.to_string())?
        }
        McpTransport::Remote { url, headers } => {
            let auth_headers = effective_remote_headers(&server.name, url, headers);
            remote_rpc_session(url, &auth_headers, server.timeout_ms, method, params).await
        }
    }
}

async fn paginate_rpc(
    workspace_dir: &str,
    server: &McpServerConfig,
    method: &str,
    items_key: &str,
) -> Result<Vec<Value>, String> {
    let mut items = Vec::new();
    let mut seen_cursors = std::collections::HashSet::new();
    let mut cursor: Option<String> = None;

    for _ in 0..MAX_LIST_PAGES {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let res = rpc_call(workspace_dir, server, method, params).await?;
        if let Some(arr) = res.get(items_key).and_then(|v| v.as_array()) {
            items.extend(arr.iter().cloned());
        }
        let Some(next) = res
            .get("nextCursor")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        else {
            return Ok(items);
        };
        if !seen_cursors.insert(next.to_string()) {
            return Err(format!("MCP {} returned duplicate cursor: {}", method, next));
        }
        cursor = Some(next.to_string());
    }

    Err(format!("MCP {} exceeded {} pages", method, MAX_LIST_PAGES))
}

pub async fn discover_mcp_tools(workspace_dir: &str) -> (Vec<McpServerStatus>, Vec<McpToolSpec>) {
    let servers = load_mcp_servers(workspace_dir);
    let mut statuses = Vec::new();
    let mut tools = Vec::new();

    for server in servers {
        if !server.enabled {
            statuses.push(McpServerStatus {
                name: server.name,
                status: "disabled".to_string(),
                error: None,
                tools: Vec::new(),
            });
            continue;
        }
        match paginate_rpc(workspace_dir, &server, "tools/list", "tools").await {
            Ok(arr) => {
                let mut tool_names = Vec::new();
                for t in arr {
                    let Some(remote_name) = t.get("name").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let full_name = make_mcp_tool_name(&server.name, remote_name);
                    let description = t
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let input_schema = t
                        .get("inputSchema")
                        .cloned()
                        .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
                    tool_names.push(full_name.clone());
                    tools.push(McpToolSpec {
                        full_name,
                        server: server.name.clone(),
                        remote_name: remote_name.to_string(),
                        description,
                        input_schema,
                    });
                }
                statuses.push(McpServerStatus {
                    name: server.name,
                    status: "connected".to_string(),
                    error: None,
                    tools: tool_names,
                });
            }
            Err(err) => {
                let status = if err.contains("(401") || err.contains("401 Unauthorized") {
                    "needs_auth".to_string()
                } else {
                    "failed".to_string()
                };
                statuses.push(McpServerStatus {
                    name: server.name,
                    status,
                    error: Some(err),
                    tools: Vec::new(),
                });
            }
        }
    }

    (statuses, tools)
}

pub async fn fetch_prompts_for_server(
    workspace_dir: &str,
    server: &McpServerConfig,
) -> Vec<Value> {
    let Ok(arr) = paginate_rpc(workspace_dir, server, "prompts/list", "prompts").await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in arr {
        let Some(name) = p.get("name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let arguments = p
            .get("arguments")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        let arg_name = x.get("name").and_then(|v| v.as_str())?;
                        if arg_name.is_empty() {
                            return None;
                        }
                        Some(json!({
                            "name": arg_name,
                            "description": x.get("description").cloned().unwrap_or(Value::Null),
                            "required": x.get("required").and_then(|v| v.as_bool()).unwrap_or(false)
                        }))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.push(json!({
            "server": server.name,
            "name": name,
            "description": p.get("description").cloned().unwrap_or(Value::Null),
            "arguments": arguments
        }));
    }
    out
}

pub async fn fetch_prompt_for_server(
    workspace_dir: &str,
    server: &McpServerConfig,
    prompt_name: &str,
    arguments: Value,
) -> Result<String, String> {
    let res = rpc_call(
        workspace_dir,
        server,
        "prompts/get",
        json!({
            "name": prompt_name,
            "arguments": if arguments.is_null() || !arguments.is_object() {
                json!({})
            } else {
                arguments
            }
        }),
    )
    .await?;
    let text = res
        .get("messages")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| {
                    let content = m.get("content")?;
                    if content.get("type").and_then(|v| v.as_str()) == Some("text") {
                        content
                            .get("text")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    Ok(text)
}

pub async fn list_mcp_prompts(workspace_dir: &str) -> Vec<Value> {
    let servers = load_mcp_servers(workspace_dir);
    let mut out = Vec::new();
    for server in servers.iter().filter(|s| s.enabled) {
        out.extend(fetch_prompts_for_server(workspace_dir, server).await);
    }
    out
}

pub async fn get_mcp_prompt(
    workspace_dir: &str,
    server_name: &str,
    prompt_name: &str,
    arguments: Value,
) -> Result<String, String> {
    let servers = load_mcp_servers(workspace_dir);
    let Some(server) = servers
        .iter()
        .find(|s| s.name == server_name && s.enabled)
    else {
        return Err(format!(
            "MCP server '{}' is not configured or disabled.",
            server_name
        ));
    };
    fetch_prompt_for_server(workspace_dir, server, prompt_name, arguments).await
}

pub async fn fetch_resources_for_server(
    workspace_dir: &str,
    server: &McpServerConfig,
) -> Vec<McpResourceSpec> {
    let Ok(arr) = paginate_rpc(workspace_dir, server, "resources/list", "resources").await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for r in arr {
        let Some(uri) = r.get("uri").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let name = r
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(uri)
            .to_string();
        out.push(McpResourceSpec {
            key: make_mcp_resource_key(&server.name, uri),
            server: server.name.clone(),
            name,
            uri: uri.to_string(),
            description: r
                .get("description")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            mime_type: r
                .get("mimeType")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        });
    }
    out
}

pub async fn list_mcp_resources(workspace_dir: &str) -> Vec<McpResourceSpec> {
    let servers = load_mcp_servers(workspace_dir);
    let mut out = Vec::new();
    for server in servers.iter().filter(|s| s.enabled) {
        out.extend(fetch_resources_for_server(workspace_dir, server).await);
    }
    out
}

pub async fn read_mcp_resource(
    workspace_dir: &str,
    server_name: &str,
    uri: &str,
) -> Result<Value, String> {
    let servers = load_mcp_servers(workspace_dir);
    let Some(server) = servers
        .iter()
        .find(|s| s.name == server_name && s.enabled)
    else {
        return Err(format!(
            "MCP server '{}' is not configured or disabled.",
            server_name
        ));
    };
    rpc_call(workspace_dir, server, "resources/read", json!({ "uri": uri })).await
}

fn base64url_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        }
    }
    out
}

fn pkce_challenge(verifier: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(verifier.as_bytes());
    base64url_encode(&digest)
}

fn random_oauth_token(prefix: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(prefix.as_bytes());
    hasher.update(arunika_contracts::paths::gen_id(prefix).as_bytes());
    hasher.update(arunika_contracts::paths::now_ms().to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    base64url_encode(&hasher.finalize())
}

fn url_origin(raw_url: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(raw_url).map_err(|e| format!("Invalid URL: {}", e))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL has no host".to_string())?;
    let port_part = parsed.port().map(|p| format!(":{}", p)).unwrap_or_default();
    Ok(format!("{}://{}{}", parsed.scheme(), host, port_part))
}

pub async fn discover_oauth_metadata(server_url: &str) -> Result<(String, String), String> {
    let origin = url_origin(server_url)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let mut auth_server = origin.clone();
    let prm_url = format!("{}/.well-known/oauth-protected-resource", origin);
    if let Ok(resp) = client.get(&prm_url).send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(first) = val
                    .get("authorization_servers")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                {
                    auth_server = first.trim_end_matches('/').to_string();
                }
            }
        }
    }

    let meta_url = format!("{}/.well-known/oauth-authorization-server", auth_server);
    let resp = client
        .get(&meta_url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch OAuth metadata: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!(
            "OAuth metadata discovery returned status {}",
            resp.status()
        ));
    }
    let meta: Value = resp.json().await.map_err(|e| e.to_string())?;
    let auth_endpoint = meta
        .get("authorization_endpoint")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing authorization_endpoint in OAuth metadata".to_string())?
        .to_string();
    let token_endpoint = meta
        .get("token_endpoint")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing token_endpoint in OAuth metadata".to_string())?
        .to_string();
    Ok((auth_endpoint, token_endpoint))
}

pub async fn start_mcp_oauth(
    workspace_dir: &str,
    server_name: &str,
    redirect_uri: &str,
    client_id_override: Option<&str>,
    scope: Option<&str>,
) -> Result<Value, String> {
    let servers = load_mcp_servers(workspace_dir);
    let Some(server) = servers.into_iter().find(|s| s.name == server_name) else {
        return Err(format!("MCP server '{}' not found", server_name));
    };
    let McpTransport::Remote { url, .. } = &server.transport else {
        return Err(format!(
            "MCP server '{}' does not use remote transport",
            server_name
        ));
    };
    let (auth_endpoint, _token_endpoint) = discover_oauth_metadata(url).await?;
    let verifier = random_oauth_token("pkce");
    let challenge = pkce_challenge(&verifier);
    let state = random_oauth_token("state");
    let existing = get_mcp_auth_for_url(server_name, url);
    let client_id = client_id_override
        .map(|s| s.to_string())
        .or_else(|| {
            existing
                .as_ref()
                .and_then(|e| e.client_info.as_ref())
                .map(|c| c.client_id.clone())
        })
        .unwrap_or_else(|| "arunika-mcp-client".to_string());
    let client_info = Some(McpOAuthClientInfo {
        client_id: client_id.clone(),
        client_secret: existing
            .and_then(|e| e.client_info)
            .and_then(|c| c.client_secret),
        client_id_issued_at: None,
        client_secret_expires_at: None,
    });
    update_mcp_oauth_pending(server_name, &verifier, &state, url, client_info)?;

    let mut parsed =
        reqwest::Url::parse(&auth_endpoint).map_err(|e| format!("Invalid auth endpoint: {}", e))?;
    {
        let mut qp = parsed.query_pairs_mut();
        qp.append_pair("response_type", "code");
        qp.append_pair("client_id", &client_id);
        qp.append_pair("redirect_uri", redirect_uri);
        qp.append_pair("state", &state);
        qp.append_pair("code_challenge", &challenge);
        qp.append_pair("code_challenge_method", "S256");
        if let Some(sc) = scope.filter(|s| !s.trim().is_empty()) {
            qp.append_pair("scope", sc);
        }
    }

    Ok(json!({
        "authorizationUrl": parsed.to_string(),
        "state": state,
        "serverUrl": url
    }))
}

pub async fn finish_mcp_oauth(
    workspace_dir: &str,
    server_name: &str,
    code: &str,
    state: &str,
    redirect_uri: &str,
) -> Result<McpOAuthTokens, String> {
    let servers = load_mcp_servers(workspace_dir);
    let Some(server) = servers.into_iter().find(|s| s.name == server_name) else {
        return Err(format!("MCP server '{}' not found", server_name));
    };
    let McpTransport::Remote { url, .. } = &server.transport else {
        return Err(format!(
            "MCP server '{}' does not use remote transport",
            server_name
        ));
    };
    let entry = get_mcp_auth_for_url(server_name, url)
        .ok_or_else(|| format!("No pending OAuth state for '{}'", server_name))?;
    if entry.oauth_state.as_deref() != Some(state) {
        return Err("OAuth state mismatch".to_string());
    }
    let verifier = entry
        .code_verifier
        .ok_or_else(|| "Missing PKCE code_verifier".to_string())?;
    let client_id = entry
        .client_info
        .as_ref()
        .map(|c| c.client_id.clone())
        .unwrap_or_else(|| "arunika-mcp-client".to_string());
    let (_auth_endpoint, token_endpoint) = discover_oauth_metadata(url).await?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.to_string()),
        ("redirect_uri", redirect_uri.to_string()),
        ("client_id", client_id),
        ("code_verifier", verifier),
    ];
    if let Some(secret) = entry.client_info.and_then(|c| c.client_secret) {
        form.push(("client_secret", secret));
    }
    let resp = client
        .post(&token_endpoint)
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Token exchange failed: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Token endpoint returned {}: {}", status, body));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing access_token in token response".to_string())?
        .to_string();
    let expires_at = val
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .map(|secs| arunika_contracts::paths::now_ms() / 1000 + secs);
    let tokens = McpOAuthTokens {
        access_token,
        refresh_token: val
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        expires_at,
        scope: val
            .get("scope")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
    };

    let mut updated = get_mcp_auth_for_url(server_name, url).unwrap_or_default();
    updated.tokens = Some(tokens.clone());
    updated.code_verifier = None;
    updated.oauth_state = None;
    set_mcp_auth(server_name, updated, Some(url))?;
    Ok(tokens)
}

pub fn mcp_tool_to_openai_definition(spec: &McpToolSpec) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": spec.full_name,
            "description": spec.description,
            "parameters": spec.input_schema
        }
    })
}

pub async fn call_mcp_tool(
    workspace_dir: &str,
    spec: &McpToolSpec,
    arguments: &Value,
) -> Value {
    let servers = load_mcp_servers(workspace_dir);
    let Some(server) = servers.into_iter().find(|s| s.name == spec.server && s.enabled) else {
        return json!({ "error": format!("MCP server '{}' is not configured or disabled.", spec.server) });
    };
    match rpc_call(
        workspace_dir,
        &server,
        "tools/call",
        json!({
            "name": spec.remote_name,
            "arguments": arguments
        }),
    )
    .await
    {
        Ok(res) => {
            let text_output = res
                .get("content")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| item.get("text").and_then(|v| v.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            let is_error = res.get("isError").and_then(|v| v.as_bool()).unwrap_or(false);
            if is_error {
                json!({ "error": if text_output.is_empty() { res.to_string() } else { text_output } })
            } else {
                json!({
                    "ok": true,
                    "output": if text_output.is_empty() { res.to_string() } else { text_output },
                    "raw": res
                })
            }
        }
        Err(e) => json!({ "error": format!("MCP tool '{}' failed: {}", spec.full_name, e) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_mcp_servers_local_and_remote() {
        let cfg = json!({
            "fs": {
                "type": "local",
                "command": ["npx", "-y", "@modelcontextprotocol/server-filesystem", "."],
                "environment": { "NODE_ENV": "production" },
                "timeout": 5000
            },
            "docs": {
                "type": "remote",
                "url": "https://mcp.example.com/mcp",
                "enabled": false
            }
        });
        let servers = parse_mcp_servers_from_value(cfg.as_object().unwrap());
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].name, "docs");
        assert!(!servers[0].enabled);
        assert_eq!(servers[1].name, "fs");
        assert!(servers[1].enabled);
        assert_eq!(servers[1].timeout_ms, 5000);
        assert_eq!(make_mcp_tool_name("my.server", "read/file"), "mcp_my_server_read_file");
    }

    #[test]
    fn test_parse_sse_or_json_rpc_handles_both_formats() {
        let json_res = parse_sse_or_json_rpc(r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#, 2).unwrap();
        assert!(json_res.get("tools").is_some());

        let sse_res = parse_sse_or_json_rpc(
            "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"ok\":true}}\n\n",
            2,
        )
        .unwrap();
        assert_eq!(sse_res["ok"], true);
    }

    #[tokio::test]
    async fn test_remote_mcp_initialize_and_tool_call() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let invalid = remote_rpc_session("ftp://bad.local/mcp", &HashMap::new(), 2000, "tools/list", json!({})).await;
        assert!(invalid.is_err());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let (status, headers_extra, body) = if req_str.contains("\"initialize\"") {
                    (
                        "200 OK",
                        "mcp-session-id: sess-mcp-42\r\n",
                        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}"#,
                    )
                } else if req_str.contains("notifications/initialized") {
                    ("202 Accepted", "", "")
                } else if req_str.contains("\"tools/list\"") && req_str.to_lowercase().contains("mcp-session-id: sess-mcp-42") {
                    (
                        "200 OK",
                        "",
                        "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[{\"name\":\"ping\",\"description\":\"Ping tool\",\"inputSchema\":{\"type\":\"object\"}}]}}\n\n",
                    )
                } else {
                    ("400 Bad Request", "", r#"{"error":"missing session header"}"#)
                };
                let resp = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    headers_extra,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let server = McpServerConfig {
            name: "mockremote".to_string(),
            enabled: true,
            timeout_ms: 3000,
            transport: McpTransport::Remote {
                url: format!("http://{}/mcp", addr),
                headers: HashMap::new(),
            },
        };
        let res = rpc_call(".", &server, "tools/list", json!({})).await.unwrap();
        assert_eq!(res["tools"][0]["name"], "ping");
    }

    #[test]
    fn test_render_mcp_instructions_block_and_extract() {
        let cfg = json!({
            "mcp": {
                "zeta": { "type": "remote", "url": "http://x", "instructions": "first\nsecond" },
                "alpha": { "type": "local", "command": ["x"], "instructions": "hello" },
                "off": { "type": "local", "command": ["y"], "enabled": false, "instructions": "hidden" }
            }
        });
        let pairs = extract_mcp_instructions(&cfg);
        assert_eq!(pairs.len(), 2);
        let block = render_mcp_instructions(&pairs).unwrap();
        let expected = "<mcp_instructions>\n  <server name=\"alpha\">\n    hello\n  </server>\n  <server name=\"zeta\">\n    first\n    second\n  </server>\n</mcp_instructions>";
        assert_eq!(block, expected);
        assert!(render_mcp_instructions(&[]).is_none());
    }

    #[tokio::test]
    async fn test_mcp_prompts_list_and_get_over_remote_transport() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..6 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let (status, body) = if req_str.contains("\"initialize\"") {
                    (
                        "200 OK",
                        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}"#,
                    )
                } else if req_str.contains("notifications/initialized") {
                    ("202 Accepted", "")
                } else if req_str.contains("\"prompts/list\"") {
                    (
                        "200 OK",
                        r#"{"jsonrpc":"2.0","id":2,"result":{"prompts":[{"name":"explain","description":"Explain topic","arguments":[{"name":"topic","required":true},{"name":"style"}]}]}}"#,
                    )
                } else if req_str.contains("\"prompts/get\"") && req_str.contains("rust") {
                    (
                        "200 OK",
                        r#"{"jsonrpc":"2.0","id":2,"result":{"messages":[{"role":"user","content":{"type":"text","text":"Explain rust done"}},{"role":"user","content":{"type":"text","text":"Use concise style"}}]}}"#,
                    )
                } else {
                    ("400 Bad Request", r#"{"error":"unexpected request"}"#)
                };
                let resp = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let server = McpServerConfig {
            name: "mockprompts".to_string(),
            enabled: true,
            timeout_ms: 3000,
            transport: McpTransport::Remote {
                url: format!("http://{}/mcp", addr),
                headers: HashMap::new(),
            },
        };
        let prompts = fetch_prompts_for_server(".", &server).await;
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["name"], "explain");
        assert_eq!(prompts[0]["server"], "mockprompts");
        assert_eq!(prompts[0]["arguments"][0]["name"], "topic");

        let text = fetch_prompt_for_server(
            ".",
            &server,
            "explain",
            json!({ "topic": "rust", "style": "concise" }),
        )
        .await
        .unwrap();
        assert_eq!(text, "Explain rust done\nUse concise style");
    }

    #[tokio::test]
    async fn test_mcp_pagination_and_resources_list_and_read() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        assert_eq!(
            make_mcp_resource_key("a:b%c", "file:///readme.md"),
            "a%3Ab%25c:file:///readme.md"
        );

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..12 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let (status, body) = if req_str.contains("\"initialize\"") {
                    (
                        "200 OK",
                        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}"#,
                    )
                } else if req_str.contains("notifications/initialized") {
                    ("202 Accepted", "")
                } else if req_str.contains("\"resources/list\"") && req_str.contains("\"page2\"") {
                    (
                        "200 OK",
                        r#"{"jsonrpc":"2.0","id":2,"result":{"resources":[{"uri":"mem://b","name":"B","mimeType":"text/plain"}]}}"#,
                    )
                } else if req_str.contains("\"resources/list\"") {
                    (
                        "200 OK",
                        r#"{"jsonrpc":"2.0","id":2,"result":{"resources":[{"uri":"mem://a","name":"A"}],"nextCursor":"page2"}}"#,
                    )
                } else if req_str.contains("\"resources/read\"") && req_str.contains("mem://a") {
                    (
                        "200 OK",
                        r#"{"jsonrpc":"2.0","id":2,"result":{"contents":[{"uri":"mem://a","text":"hello resource"}]}}"#,
                    )
                } else {
                    ("400 Bad Request", r#"{"error":"unexpected request"}"#)
                };
                let resp = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let server = McpServerConfig {
            name: "res:srv".to_string(),
            enabled: true,
            timeout_ms: 3000,
            transport: McpTransport::Remote {
                url: format!("http://{}/mcp", addr),
                headers: HashMap::new(),
            },
        };
        let resources = fetch_resources_for_server(".", &server).await;
        assert_eq!(resources.len(), 2);
        assert_eq!(resources[0].key, "res%3Asrv:mem://a");
        assert_eq!(resources[1].uri, "mem://b");
        assert_eq!(resources[1].mime_type.as_deref(), Some("text/plain"));

        let read_res = rpc_call(".", &server, "resources/read", json!({ "uri": "mem://a" }))
            .await
            .unwrap();
        assert_eq!(read_res["contents"][0]["text"], "hello resource");
    }

    #[tokio::test]
    async fn test_mcp_oauth_store_pkce_flow_and_bearer_injection() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let dir = std::env::temp_dir().join(format!(
            "arunika_mcp_oauth_{}",
            arunika_contracts::paths::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let auth_file = dir.join("mcp-auth.json");
        std::env::set_var("ARUNIKA_MCP_AUTH_PATH", &auth_file);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let mcp_url = format!("http://{}/mcp", addr);
        let auth_ep = format!("http://{}/authorize", addr);
        let token_ep = format!("http://{}/token", addr);

        std::thread::spawn(move || {
            for _ in 0..8 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let (status, body): (&str, String) = if req_str.contains("/.well-known/oauth-protected-resource") {
                    ("404 Not Found", "{}".to_string())
                } else if req_str.contains("/.well-known/oauth-authorization-server") {
                    (
                        "200 OK",
                        json!({
                            "authorization_endpoint": auth_ep,
                            "token_endpoint": token_ep
                        })
                        .to_string(),
                    )
                } else if req_str.starts_with("POST /token") {
                    (
                        "200 OK",
                        r#"{"access_token":"tok_oauth_123","refresh_token":"ref_456","expires_in":3600,"scope":"mcp:read"}"#.to_string(),
                    )
                } else {
                    ("400 Bad Request", r#"{"error":"unexpected"}"#.to_string())
                };
                let resp = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        std::fs::write(
            dir.join("arunika.json"),
            json!({
                "mcp": {
                    "oauthsrv": {
                        "type": "remote",
                        "url": mcp_url
                    }
                }
            })
            .to_string(),
        )
        .unwrap();

        let ws = dir.to_string_lossy().to_string();
        let started = start_mcp_oauth(&ws, "oauthsrv", "http://127.0.0.1/cb", None, Some("mcp:read"))
            .await
            .unwrap();
        let state = started["state"].as_str().unwrap().to_string();
        let auth_url = started["authorizationUrl"].as_str().unwrap();
        assert!(auth_url.contains("code_challenge_method=S256"));
        assert!(auth_url.contains(&format!("state={}", state)));

        let tokens = finish_mcp_oauth(&ws, "oauthsrv", "auth_code_1", &state, "http://127.0.0.1/cb")
            .await
            .unwrap();
        assert_eq!(tokens.access_token, "tok_oauth_123");

        let headers = effective_remote_headers("oauthsrv", &mcp_url, &HashMap::new());
        assert_eq!(
            headers.get("Authorization").map(|s| s.as_str()),
            Some("Bearer tok_oauth_123")
        );

        let wrong_url_headers =
            effective_remote_headers("oauthsrv", "http://127.0.0.1:9999/other", &HashMap::new());
        assert!(wrong_url_headers.get("Authorization").is_none());

        remove_mcp_auth("oauthsrv").unwrap();
        assert!(get_mcp_auth("oauthsrv").is_none());
        std::env::remove_var("ARUNIKA_MCP_AUTH_PATH");
        let _ = std::fs::remove_dir_all(dir);
    }
}
