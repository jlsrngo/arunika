use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum McpTransportKind {
    #[default]
    Local,
    Remote,
}

impl McpTransportKind {
    pub fn label(self) -> &'static str {
        match self {
            McpTransportKind::Local => "Local",
            McpTransportKind::Remote => "Remote",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpServerConfigItem {
    pub name: String,
    pub enabled: bool,
    pub timeout_ms: u64,
    pub transport: McpTransportKind,
    pub command: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpServerStatusItem {
    pub name: String,
    pub status: String,
    pub error: Option<String>,
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpServerItem {
    pub name: String,
    pub enabled: bool,
    pub configured: bool,
    pub transport: McpTransportKind,
    pub timeout_ms: u64,
    pub command: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub status: String,
    pub error: Option<String>,
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpToolItem {
    pub full_name: String,
    pub server: String,
    pub remote_name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpResourceItem {
    pub key: String,
    pub server: String,
    pub name: String,
    pub uri: String,
    pub description: String,
    pub mime_type: String,
}

pub const DEFAULT_MCP_TIMEOUT_MS: u64 = 15_000;
pub const MIN_MCP_TIMEOUT_MS: u64 = 1_000;
pub const MAX_MCP_TIMEOUT_MS: u64 = 300_000;

pub fn mcp_status_label(status: &str) -> &'static str {
    match status {
        "connected" => "Connected",
        "disabled" => "Disabled",
        "needs_auth" => "Needs Auth",
        "failed" => "Failed",
        _ => "Unknown",
    }
}

pub fn encode_mcp_path_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn parse_command_line(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in input.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            has_token = true;
        } else if ch.is_whitespace() {
            if has_token || !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
                has_token = false;
            }
        } else {
            current.push(ch);
            has_token = true;
        }
    }
    if has_token || !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

pub fn format_command_line(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|token| {
            if token.is_empty()
                || token
                    .chars()
                    .any(|c| c.is_whitespace() || c == '"' || c == '\'')
            {
                format!("\"{}\"", token.replace('"', "'"))
            } else {
                token.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_key_value_lines(input: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (idx, raw_line) in input.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!(
                "Line {} must use KEY=VALUE format: {}",
                idx + 1,
                line
            ));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(format!("Line {} has an empty key.", idx + 1));
        }
        out.push((key.to_string(), value.trim().to_string()));
    }
    Ok(out)
}

pub fn format_key_value_lines(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn parse_mcp_settings(settings: &Value) -> Vec<McpServerConfigItem> {
    let Some(map) = settings.get("mcp").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, val) in map {
        let enabled = val.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        let timeout_ms = val
            .get("timeout")
            .or_else(|| val.get("timeoutMs"))
            .and_then(|v| v.as_u64())
            .unwrap_or(DEFAULT_MCP_TIMEOUT_MS)
            .clamp(MIN_MCP_TIMEOUT_MS, MAX_MCP_TIMEOUT_MS);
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
            let environment =
                parse_json_string_map(val.get("environment").or_else(|| val.get("env")));
            out.push(McpServerConfigItem {
                name: name.clone(),
                enabled,
                timeout_ms,
                transport: McpTransportKind::Local,
                command,
                environment,
                url: String::new(),
                headers: Vec::new(),
            });
        } else if kind == "remote" || val.get("url").is_some() {
            let url = val
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if url.is_empty() {
                continue;
            }
            let headers = parse_json_string_map(val.get("headers"));
            out.push(McpServerConfigItem {
                name: name.clone(),
                enabled,
                timeout_ms,
                transport: McpTransportKind::Remote,
                command: Vec::new(),
                environment: Vec::new(),
                url,
                headers,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn parse_json_string_map(val: Option<&Value>) -> Vec<(String, String)> {
    let Some(obj) = val.and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    obj.iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
        .collect()
}

pub fn parse_mcp_status(val: &Value) -> (Vec<McpServerStatusItem>, Vec<McpToolItem>) {
    let mut servers = Vec::new();
    if let Some(arr) = val.get("servers").and_then(|v| v.as_array()) {
        for item in arr {
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let status = item
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            let error = item
                .get("error")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let tools = item
                .get("tools")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| t.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            servers.push(McpServerStatusItem {
                name,
                status,
                error,
                tools,
            });
        }
    }
    let mut tools = Vec::new();
    if let Some(arr) = val.get("tools").and_then(|v| v.as_array()) {
        for item in arr {
            let server = item
                .get("server")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let remote_name = item
                .get("remote_name")
                .or_else(|| item.get("remoteName"))
                .or_else(|| item.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let full_name = item
                .get("full_name")
                .or_else(|| item.get("fullName"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("mcp_{}_{}", server, remote_name));
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            tools.push(McpToolItem {
                full_name,
                server,
                remote_name,
                description,
            });
        }
    }
    (servers, tools)
}

pub fn parse_mcp_resources(val: &Value) -> Vec<McpResourceItem> {
    let Some(arr) = val.get("resources").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let uri = item
                .get("uri")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if uri.is_empty() {
                return None;
            }
            let server = item
                .get("server")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&uri)
                .to_string();
            let key = item
                .get("key")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{}:{}", server, uri));
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mime_type = item
                .get("mimeType")
                .or_else(|| item.get("mime_type"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Some(McpResourceItem {
                key,
                server,
                name,
                uri,
                description,
                mime_type,
            })
        })
        .collect()
}

pub fn merge_mcp_servers(
    configs: &[McpServerConfigItem],
    statuses: &[McpServerStatusItem],
) -> Vec<McpServerItem> {
    let mut out = Vec::new();
    for status in statuses {
        if let Some(cfg) = configs.iter().find(|c| c.name == status.name) {
            out.push(McpServerItem {
                name: cfg.name.clone(),
                enabled: cfg.enabled,
                configured: true,
                transport: cfg.transport,
                timeout_ms: cfg.timeout_ms,
                command: cfg.command.clone(),
                environment: cfg.environment.clone(),
                url: cfg.url.clone(),
                headers: cfg.headers.clone(),
                status: status.status.clone(),
                error: status.error.clone(),
                tools: status.tools.clone(),
            });
        } else {
            out.push(McpServerItem {
                name: status.name.clone(),
                enabled: status.status != "disabled",
                configured: false,
                transport: McpTransportKind::Local,
                timeout_ms: DEFAULT_MCP_TIMEOUT_MS,
                command: Vec::new(),
                environment: Vec::new(),
                url: String::new(),
                headers: Vec::new(),
                status: status.status.clone(),
                error: status.error.clone(),
                tools: status.tools.clone(),
            });
        }
    }
    for cfg in configs {
        if out.iter().any(|s| s.name == cfg.name) {
            continue;
        }
        out.push(McpServerItem {
            name: cfg.name.clone(),
            enabled: cfg.enabled,
            configured: true,
            transport: cfg.transport,
            timeout_ms: cfg.timeout_ms,
            command: cfg.command.clone(),
            environment: cfg.environment.clone(),
            url: cfg.url.clone(),
            headers: cfg.headers.clone(),
            status: if cfg.enabled {
                "unknown".to_string()
            } else {
                "disabled".to_string()
            },
            error: None,
            tools: Vec::new(),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn validate_mcp_form(
    mode: McpTransportKind,
    name: &str,
    command_line: &str,
    url: &str,
    kv_text: &str,
    timeout_text: &str,
    enabled: bool,
) -> Result<McpServerConfigItem, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Server name is required.".to_string());
    }
    if !clean_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(
            "Server name may only contain letters, numbers, '-', '_' and '.'.".to_string(),
        );
    }
    let timeout_ms = if timeout_text.trim().is_empty() {
        DEFAULT_MCP_TIMEOUT_MS
    } else {
        timeout_text
            .trim()
            .parse::<u64>()
            .map_err(|_| "Timeout must be a whole number of milliseconds.".to_string())?
    };
    if !(MIN_MCP_TIMEOUT_MS..=MAX_MCP_TIMEOUT_MS).contains(&timeout_ms) {
        return Err(format!(
            "Timeout must be between {} and {} ms.",
            MIN_MCP_TIMEOUT_MS, MAX_MCP_TIMEOUT_MS
        ));
    }
    let pairs = parse_key_value_lines(kv_text)?;
    match mode {
        McpTransportKind::Local => {
            let command = parse_command_line(command_line);
            if command.is_empty() {
                return Err("Command is required for local MCP servers.".to_string());
            }
            Ok(McpServerConfigItem {
                name: clean_name.to_string(),
                enabled,
                timeout_ms,
                transport: McpTransportKind::Local,
                command,
                environment: pairs,
                url: String::new(),
                headers: Vec::new(),
            })
        }
        McpTransportKind::Remote => {
            let clean_url = url.trim();
            if clean_url.is_empty() {
                return Err("URL is required for remote MCP servers.".to_string());
            }
            let lower = clean_url.to_ascii_lowercase();
            let rest = lower
                .strip_prefix("https://")
                .or_else(|| lower.strip_prefix("http://"))
                .unwrap_or("");
            if rest.is_empty() || rest.starts_with('/') || clean_url.contains(char::is_whitespace)
            {
                return Err("URL must start with http:// or https:// and include a host.".to_string());
            }
            Ok(McpServerConfigItem {
                name: clean_name.to_string(),
                enabled,
                timeout_ms,
                transport: McpTransportKind::Remote,
                command: Vec::new(),
                environment: Vec::new(),
                url: clean_url.to_string(),
                headers: pairs,
            })
        }
    }
}

pub fn mcp_server_patch_value(
    item: &McpServerConfigItem,
    old: Option<&McpServerConfigItem>,
) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "type".to_string(),
        Value::String(match item.transport {
            McpTransportKind::Local => "local".to_string(),
            McpTransportKind::Remote => "remote".to_string(),
        }),
    );
    obj.insert("enabled".to_string(), Value::Bool(item.enabled));
    obj.insert("timeout".to_string(), json!(item.timeout_ms));
    match item.transport {
        McpTransportKind::Local => {
            obj.insert("command".to_string(), json!(item.command));
            obj.insert(
                "environment".to_string(),
                key_value_patch(&item.environment, old.map(|o| o.environment.as_slice())),
            );
            if let Some(old_cfg) = old {
                if old_cfg.transport == McpTransportKind::Remote {
                    obj.insert("url".to_string(), Value::Null);
                    obj.insert("headers".to_string(), Value::Null);
                }
            }
        }
        McpTransportKind::Remote => {
            obj.insert("url".to_string(), Value::String(item.url.clone()));
            obj.insert(
                "headers".to_string(),
                key_value_patch(&item.headers, old.map(|o| o.headers.as_slice())),
            );
            if let Some(old_cfg) = old {
                if old_cfg.transport == McpTransportKind::Local {
                    obj.insert("command".to_string(), Value::Null);
                    obj.insert("environment".to_string(), Value::Null);
                }
            }
        }
    }
    Value::Object(obj)
}

pub fn validate_mcp_server_name(
    name: &str,
    existing: &[McpServerConfigItem],
    editing_name: Option<&str>,
) -> Result<(), String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Server name is required.".to_string());
    }
    if let Some(edit) = editing_name {
        if existing
            .iter()
            .any(|item| item.name == clean && item.name != edit)
        {
            return Err(format!("An MCP server named '{}' already exists.", clean));
        }
        return Ok(());
    }
    if existing.iter().any(|item| item.name == clean) {
        return Err(format!("An MCP server named '{}' already exists.", clean));
    }
    Ok(())
}

pub fn mcp_toggle_patch(name: &str, enabled: bool) -> Value {
    let mut mcp = serde_json::Map::new();
    mcp.insert(name.to_string(), json!({ "enabled": enabled }));
    json!({ "mcp": Value::Object(mcp) })
}

pub fn mcp_remove_patch(name: &str) -> Value {
    let mut mcp = serde_json::Map::new();
    mcp.insert(name.to_string(), Value::Null);
    json!({ "mcp": Value::Object(mcp) })
}

pub fn mcp_upsert_patch(
    item: &McpServerConfigItem,
    old: Option<&McpServerConfigItem>,
    editing_name: Option<&str>,
) -> Value {
    let mut mcp = serde_json::Map::new();
    if let Some(old_name) = editing_name {
        if old_name != item.name {
            mcp.insert(old_name.to_string(), Value::Null);
        }
    }
    let merge_old = if editing_name == Some(item.name.as_str()) {
        old
    } else {
        None
    };
    mcp.insert(item.name.clone(), mcp_server_patch_value(item, merge_old));
    json!({ "mcp": Value::Object(mcp) })
}

fn key_value_patch(next: &[(String, String)], old: Option<&[(String, String)]>) -> Value {
    let mut map = serde_json::Map::new();
    for (k, v) in next {
        map.insert(k.clone(), Value::String(v.clone()));
    }
    if let Some(prev) = old {
        for (k, _) in prev {
            if !next.iter().any(|(nk, _)| nk == k) {
                map.insert(k.clone(), Value::Null);
            }
        }
    }
    Value::Object(map)
}

pub fn format_resource_preview(val: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(contents) = val.get("contents").and_then(|v| v.as_array()) {
        for item in contents {
            if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                parts.push(text.to_string());
            } else if let Some(blob) = item.get("blob").and_then(|v| v.as_str()) {
                parts.push(format!("[binary resource: {} base64 characters]", blob.len()));
            } else {
                parts.push(serde_json::to_string_pretty(item).unwrap_or_else(|_| item.to_string()));
            }
        }
    }
    let raw = if parts.is_empty() {
        serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string())
    } else {
        parts.join("\n\n")
    };
    const MAX_PREVIEW_CHARS: usize = 4000;
    if raw.chars().count() > MAX_PREVIEW_CHARS {
        let mut truncated: String = raw.chars().take(MAX_PREVIEW_CHARS).collect();
        truncated.push_str("\n... (truncated)");
        truncated
    } else {
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_status_and_tools_parse() {
        let val = json!({
            "servers": [
                {
                    "name": "filesystem",
                    "status": "connected",
                    "error": null,
                    "tools": ["mcp_filesystem_read_file", "mcp_filesystem_list"]
                },
                { "name": "offline", "status": "disabled", "tools": [] },
                { "name": "remote", "status": "needs_auth", "error": "HTTP 401" },
                { "name": "", "status": "failed" }
            ],
            "tools": [
                {
                    "full_name": "mcp_filesystem_read_file",
                    "server": "filesystem",
                    "remote_name": "read_file",
                    "description": "Read a file",
                    "input_schema": { "type": "object" }
                },
                {
                    "server": "remote",
                    "name": "search",
                    "description": "Search docs"
                }
            ]
        });
        let (servers, tools) = parse_mcp_status(&val);
        assert_eq!(servers.len(), 3);
        assert_eq!(servers[0].status, "connected");
        assert_eq!(servers[0].tools.len(), 2);
        assert_eq!(servers[1].status, "disabled");
        assert_eq!(servers[2].error.as_deref(), Some("HTTP 401"));
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].remote_name, "read_file");
        assert_eq!(tools[0].full_name, "mcp_filesystem_read_file");
        assert_eq!(tools[1].full_name, "mcp_remote_search");
        assert_eq!(tools[1].remote_name, "search");
        assert_eq!(mcp_status_label("connected"), "Connected");
        assert_eq!(mcp_status_label("needs_auth"), "Needs Auth");
        assert_eq!(mcp_status_label("disabled"), "Disabled");
        assert_eq!(mcp_status_label("failed"), "Failed");
        assert_eq!(mcp_status_label("other"), "Unknown");
    }

    #[test]
    fn mcp_resources_and_preview_parse() {
        let val = json!({
            "resources": [
                {
                    "key": "filesystem:file:///readme.md",
                    "server": "filesystem",
                    "name": "README",
                    "uri": "file:///readme.md",
                    "description": "Project readme",
                    "mimeType": "text/markdown"
                },
                {
                    "server": "docs",
                    "uri": "docs://guide",
                    "mime_type": "text/plain"
                },
                { "server": "docs", "uri": "   " }
            ]
        });
        let resources = parse_mcp_resources(&val);
        assert_eq!(resources.len(), 2);
        assert_eq!(resources[0].mime_type, "text/markdown");
        assert_eq!(resources[0].key, "filesystem:file:///readme.md");
        assert_eq!(resources[1].key, "docs:docs://guide");
        assert_eq!(resources[1].name, "docs://guide");
        assert_eq!(resources[1].mime_type, "text/plain");

        let preview = format_resource_preview(&json!({
            "contents": [
                { "text": "hello" },
                { "blob": "AQID" }
            ]
        }));
        assert_eq!(preview, "hello\n\n[binary resource: 4 base64 characters]");
        let raw_preview = format_resource_preview(&json!({ "ok": true }));
        assert!(raw_preview.contains("\"ok\": true"));
        let long_text = "a".repeat(4100);
        let truncated = format_resource_preview(&json!({
            "contents": [{ "text": long_text }]
        }));
        assert!(truncated.ends_with("... (truncated)"));
        assert!(truncated.chars().count() < 4100);
    }

    #[test]
    fn mcp_settings_parse_merge_and_patch() {
        let settings = json!({
            "mcp": {
                "zeta": {
                    "type": "remote",
                    "url": "https://mcp.example.com/sse",
                    "headers": { "Authorization": "Bearer tok" },
                    "enabled": false,
                    "timeout": 2500
                },
                "alpha": {
                    "command": ["npx", "-y", "server"],
                    "environment": { "API_KEY": "secret" }
                },
                "bad_local": { "type": "local", "command": [] },
                "bad_remote": { "type": "remote", "url": " " }
            }
        });
        let configs = parse_mcp_settings(&settings);
        assert_eq!(configs.len(), 2);
        assert_eq!(configs[0].name, "alpha");
        assert_eq!(configs[0].transport, McpTransportKind::Local);
        assert_eq!(configs[0].command, vec!["npx", "-y", "server"]);
        assert_eq!(
            configs[0].environment,
            vec![("API_KEY".to_string(), "secret".to_string())]
        );
        assert!(configs[0].enabled);
        assert_eq!(configs[0].timeout_ms, DEFAULT_MCP_TIMEOUT_MS);
        assert_eq!(configs[1].name, "zeta");
        assert_eq!(configs[1].transport, McpTransportKind::Remote);
        assert_eq!(configs[1].url, "https://mcp.example.com/sse");
        assert_eq!(configs[1].headers[0].0, "Authorization");
        assert!(!configs[1].enabled);
        assert_eq!(configs[1].timeout_ms, 2500);

        let statuses = vec![
            McpServerStatusItem {
                name: "alpha".to_string(),
                status: "connected".to_string(),
                error: None,
                tools: vec!["mcp_alpha_ping".to_string()],
            },
            McpServerStatusItem {
                name: "external".to_string(),
                status: "failed".to_string(),
                error: Some("boom".to_string()),
                tools: Vec::new(),
            },
        ];
        let merged = merge_mcp_servers(&configs, &statuses);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].name, "alpha");
        assert_eq!(merged[0].status, "connected");
        assert!(merged[0].configured);
        assert_eq!(merged[1].name, "external");
        assert!(!merged[1].configured);
        assert_eq!(merged[1].error.as_deref(), Some("boom"));
        assert_eq!(merged[2].name, "zeta");
        assert_eq!(merged[2].status, "disabled");

        let toggle = mcp_toggle_patch("zeta", true);
        assert_eq!(toggle, json!({ "mcp": { "zeta": { "enabled": true } } }));
        let remove = mcp_remove_patch("zeta");
        assert_eq!(remove, json!({ "mcp": { "zeta": null } }));

        let updated = McpServerConfigItem {
            name: "alpha2".to_string(),
            enabled: true,
            timeout_ms: 5000,
            transport: McpTransportKind::Local,
            command: vec!["node".to_string(), "srv.js".to_string()],
            environment: vec![("NEW".to_string(), "1".to_string())],
            url: String::new(),
            headers: Vec::new(),
        };
        let upsert = mcp_upsert_patch(&updated, Some(&configs[0]), Some("alpha"));
        assert!(upsert["mcp"]["alpha"].is_null());
        assert_eq!(upsert["mcp"]["alpha2"]["type"], "local");
        assert_eq!(upsert["mcp"]["alpha2"]["timeout"], 5000);
        assert_eq!(upsert["mcp"]["alpha2"]["environment"]["NEW"], "1");
        assert!(upsert["mcp"]["alpha2"]["environment"].get("API_KEY").is_none());

        let edited_same = McpServerConfigItem {
            name: "alpha".to_string(),
            enabled: true,
            timeout_ms: 4000,
            transport: McpTransportKind::Remote,
            command: Vec::new(),
            environment: Vec::new(),
            url: "https://remote.example.com/mcp".to_string(),
            headers: vec![("X-Key".to_string(), "v".to_string())],
        };
        let same_patch = mcp_upsert_patch(&edited_same, Some(&configs[0]), Some("alpha"));
        assert_eq!(same_patch["mcp"]["alpha"]["type"], "remote");
        assert!(same_patch["mcp"]["alpha"]["command"].is_null());
        assert!(same_patch["mcp"]["alpha"]["environment"].is_null());
        assert_eq!(same_patch["mcp"]["alpha"]["headers"]["X-Key"], "v");
    }

    #[test]
    fn mcp_form_validation_add_toggle_and_names() {
        let local = validate_mcp_form(
            McpTransportKind::Local,
            "fs-server",
            "npx -y \"@modelcontextprotocol/server-filesystem\" \"C:\\My Docs\"",
            "",
            "ROOT=C:\\workspace\nDEBUG=true",
            "15000",
            true,
        )
        .unwrap();
        assert_eq!(local.command.len(), 4);
        assert_eq!(local.command[3], "C:\\My Docs");
        assert_eq!(local.environment.len(), 2);
        assert_eq!(
            format_command_line(&local.command),
            "npx -y @modelcontextprotocol/server-filesystem \"C:\\My Docs\""
        );
        assert_eq!(
            parse_command_line(&format_command_line(&local.command)),
            local.command
        );

        let default_timeout =
            validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "", "", false).unwrap();
        assert_eq!(default_timeout.timeout_ms, DEFAULT_MCP_TIMEOUT_MS);
        assert!(!default_timeout.enabled);

        assert!(validate_mcp_form(McpTransportKind::Local, "", "echo hi", "", "", "", true).is_err());
        assert!(
            validate_mcp_form(
                McpTransportKind::Local,
                "bad name",
                "echo hi",
                "",
                "",
                "",
                true
            )
            .is_err()
        );
        assert!(validate_mcp_form(McpTransportKind::Local, "fs", "   ", "", "", "", true).is_err());
        assert!(
            validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "", "abc", true)
                .is_err()
        );
        assert!(
            validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "", "500", true)
                .is_err()
        );
        assert!(
            validate_mcp_form(
                McpTransportKind::Local,
                "fs",
                "echo hi",
                "",
                "",
                "999999",
                true
            )
            .is_err()
        );
        assert!(
            validate_mcp_form(
                McpTransportKind::Local,
                "fs",
                "echo hi",
                "",
                "NO_EQUALS",
                "",
                true
            )
            .is_err()
        );
        assert!(
            validate_mcp_form(
                McpTransportKind::Local,
                "fs",
                "echo hi",
                "",
                "=value",
                "",
                true
            )
            .is_err()
        );

        assert!(validate_mcp_form(McpTransportKind::Remote, "r", "", "", "", "", true).is_err());
        assert!(
            validate_mcp_form(
                McpTransportKind::Remote,
                "r",
                "",
                "ftp://host/mcp",
                "",
                "",
                true
            )
            .is_err()
        );
        assert!(
            validate_mcp_form(McpTransportKind::Remote, "r", "", "https://", "", "", true).is_err()
        );
        let remote = validate_mcp_form(
            McpTransportKind::Remote,
            "remote-docs",
            "",
            "https://mcp.example.com/mcp",
            "Authorization=Bearer abc\nX-Org=arunika",
            "30000",
            true,
        )
        .unwrap();
        assert_eq!(remote.url, "https://mcp.example.com/mcp");
        assert_eq!(remote.headers.len(), 2);
        assert!(remote.command.is_empty());

        let existing = vec![McpServerConfigItem {
            name: "fs".to_string(),
            ..Default::default()
        }];
        assert!(validate_mcp_server_name("fs", &existing, None).is_err());
        assert!(validate_mcp_server_name("fs", &existing, Some("fs")).is_ok());
        assert!(validate_mcp_server_name("fs", &existing, Some("other")).is_err());
        assert!(validate_mcp_server_name("other", &existing, Some("other")).is_ok());
        assert!(validate_mcp_server_name("new", &existing, None).is_ok());
        assert!(validate_mcp_server_name("  ", &existing, None).is_err());
    }

    #[test]
    fn mcp_path_segment_and_key_value_format() {
        assert_eq!(encode_mcp_path_segment("my server/x"), "my%20server%2Fx");
        assert_eq!(encode_mcp_path_segment("a_b-c.d~e"), "a_b-c.d~e");
        let pairs = parse_key_value_lines(" A = 1 \nB=two=three\n").unwrap();
        assert_eq!(
            pairs,
            vec![
                ("A".to_string(), "1".to_string()),
                ("B".to_string(), "two=three".to_string())
            ]
        );
        assert_eq!(format_key_value_lines(&pairs), "A=1\nB=two=three");
    }
}
