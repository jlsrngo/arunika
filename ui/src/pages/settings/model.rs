use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Models,
    Cli,
    Apps,
    Mcp,
    Pairing,
    Automation,
    Messaging,
    Account,
}

impl SettingsTab {
    pub fn all() -> &'static [SettingsTab] {
        &[
            SettingsTab::Models,
            SettingsTab::Cli,
            SettingsTab::Apps,
            SettingsTab::Mcp,
            SettingsTab::Pairing,
            SettingsTab::Automation,
            SettingsTab::Messaging,
            SettingsTab::Account,
        ]
    }

    pub fn id(self) -> &'static str {
        match self {
            SettingsTab::Models => "models",
            SettingsTab::Cli => "cli",
            SettingsTab::Apps => "apps",
            SettingsTab::Mcp => "mcp",
            SettingsTab::Pairing => "pairing",
            SettingsTab::Automation => "automation",
            SettingsTab::Messaging => "messaging",
            SettingsTab::Account => "account",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Models => "Model Providers",
            SettingsTab::Cli => "Connection CLI",
            SettingsTab::Apps => "Connection Apps",
            SettingsTab::Mcp => "MCP Servers",
            SettingsTab::Pairing => "Pairing & Remote",
            SettingsTab::Automation => "Office Automation",
            SettingsTab::Messaging => "Messaging Apps",
            SettingsTab::Account => "Account & License",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderItem {
    pub id: String,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub models: Vec<String>,
    pub active: bool,
    pub priority: u64,
    pub is_cli: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliQuotaWindow {
    pub label: String,
    pub remaining: f64,
    pub exhausted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliSourceItem {
    pub id: String,
    pub display_name: String,
    pub vendor: String,
    pub login_command: String,
    pub docs_url: String,
    pub version: String,
    pub models: Vec<String>,
    pub default_model: String,
    pub connected: bool,
    pub active: bool,
    pub expired: bool,
    pub account_email: String,
    pub quota_summary: String,
    pub expires_at: Option<u64>,
    pub has_refresh_token: bool,
    pub quota_windows: Vec<CliQuotaWindow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficeAutomationPrefs {
    pub auto_open_office: bool,
    pub auto_backup: bool,
    pub desktop_notification: bool,
    pub smart_compaction: bool,
}

impl Default for OfficeAutomationPrefs {
    fn default() -> Self {
        Self {
            auto_open_office: false,
            auto_backup: true,
            desktop_notification: true,
            smart_compaction: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PosStatusInfo {
    pub connected: bool,
    pub store_name: String,
    pub operator_name: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MessagingStatusInfo {
    pub telegram_connected: bool,
    pub bot_username: String,
    pub whatsapp_connected: bool,
    pub whatsapp_phone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AccountProfile {
    pub id: String,
    pub email: String,
    pub name: String,
    pub plan: String,
}

pub fn provider_presets() -> &'static [(&'static str, &'static str, &'static str)] {
    &[
        ("openai", "OpenAI", "https://api.openai.com/v1"),
        ("anthropic", "Anthropic", "https://api.anthropic.com/v1"),
        (
            "google",
            "Google Gemini",
            "https://generativelanguage.googleapis.com/v1beta/openai",
        ),
        ("groq", "Groq", "https://api.groq.com/openai/v1"),
        ("openrouter", "OpenRouter", "https://openrouter.ai/api/v1"),
        ("ollama", "Ollama Local", "http://127.0.0.1:11434/v1"),
        ("custom", "Custom OpenAI-Compatible", ""),
    ]
}

pub fn cli_catalog_descriptors() -> &'static [(&'static str, &'static str, &'static str, &'static str, &'static str)] {
    &[
        ("claude", "Claude Code", "Anthropic", "claude auth login", "https://claude.ai"),
        ("codex", "Codex CLI", "OpenAI", "codex login", "https://chatgpt.com"),
        ("antigravity", "Antigravity CLI", "Google DeepMind", "agy", "https://antigravity.google.com"),
        ("opencode", "OpenCode CLI", "OpenCode", "opencode auth login", "https://opencode.ai"),
        ("kiro", "Kiro CLI", "AWS", "kiro login", "https://kiro.dev"),
        ("groq", "Groq", "Groq", "groq auth", "https://console.groq.com/docs"),
    ]
}

pub fn default_cli_models(id: &str) -> Vec<String> {
    let list: &[&str] = match id {
        "claude" => &["claude-sonnet-4-6", "claude-opus-4-6", "claude-haiku-4-5"],
        "codex" => &[
            "gpt-5.6-terra",
            "gpt-5.4",
            "gpt-5.4-mini",
            "gpt-5.3-codex",
            "gpt-5.2-codex",
            "gpt-5.2",
            "gpt-5.1-codex-max",
            "gpt-5.1-codex-mini",
        ],
        "antigravity" => &[
            "gemini-3.8-pro-high",
            "gemini-3.8-pro-low",
            "gemini-3.8-flash-high",
            "gemini-3.8-flash-medium",
            "gemini-3.8-flash-low",
            "gemini-3.8-flash-minimal",
            "claude-sonnet-4-6-agy",
            "claude-opus-4-6-thinking",
            "gpt-oss-120b-medium",
        ],
        "opencode" => &[
            "opencode/big-pickle",
            "opencode/mimo-v2-pro-free",
            "opencode/mimo-v2-omni-free",
            "opencode/nemotron-3-super-free",
            "opencode/minimax-m2.5-free",
            "opencode/gpt-5-nano",
        ],
        "kiro" => &[
            "kiro/auto",
            "kiro/claude-opus-4.6",
            "kiro/claude-sonnet-4.6",
            "kiro/claude-sonnet-4.5",
            "kiro/claude-haiku-4.5",
            "kiro/deepseek-3.2",
            "kiro/minimax-m2.5",
            "kiro/glm-5",
            "kiro/qwen3-coder-next",
        ],
        _ => &[],
    };
    list.iter().map(|s| (*s).to_string()).collect()
}

pub fn format_cli_model_label(model_id: &str) -> String {
    let trimmed = model_id
        .split('/')
        .next_back()
        .unwrap_or(model_id)
        .trim();
    if trimmed.is_empty() {
        return "Select model".to_string();
    }
    trimmed.to_string()
}

pub fn parse_providers_list(val: &Value) -> Vec<ProviderItem> {
    let arr = val
        .get("data")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in arr {
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if id.is_empty() {
            continue;
        }
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(&id)
            .to_string();
        let provider_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("openai")
            .to_string();
        let base_url = item
            .get("baseUrl")
            .or_else(|| item.get("baseURL"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let api_key = item
            .get("apiKey")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let model = item
            .get("model")
            .or_else(|| item.get("defaultModel"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut models: Vec<String> = item
            .get("models")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.as_str().map(str::trim).filter(|s| !s.is_empty()))
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default();
        if models.is_empty() && !model.is_empty() {
            models.push(model.clone());
        }
        let active = item.get("active").and_then(|v| v.as_bool()).unwrap_or(true);
        let priority = item.get("priority").and_then(|v| v.as_u64()).unwrap_or(1);
        let is_cli = item
            .get("isCli")
            .and_then(|v| v.as_bool())
            .unwrap_or_else(|| id == "local-cli" || provider_type == "local-cli");
        out.push(ProviderItem {
            id,
            name,
            provider_type,
            base_url,
            api_key,
            model,
            models,
            active,
            priority,
            is_cli,
        });
    }
    out
}

pub fn parse_cli_sources(val: &Value) -> Vec<CliSourceItem> {
    let sources = val.get("sources").and_then(|v| v.as_object());
    let data = val.get("data").and_then(|v| v.as_object());
    let active_cli = val
        .get("activeCli")
        .or_else(|| data.and_then(|d| d.get("activeCli")))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let registry = data
        .and_then(|d| d.get("registry"))
        .and_then(|v| v.as_array());
    cli_catalog_descriptors()
        .iter()
        .map(|(id, name, vendor, cmd, default_docs)| {
            let entry = sources.and_then(|m| m.get(*id));
            let slot = data.and_then(|d| d.get(*id));
            let reg_entry = registry.and_then(|arr| {
                arr.iter()
                    .find(|item| item.get("id").and_then(|v| v.as_str()) == Some(*id))
            });
            let connected = entry
                .and_then(|e| e.get("connected"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let expired = entry
                .and_then(|e| e.get("expired"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let account_email = entry
                .and_then(|e| e.get("accountEmail").or_else(|| e.get("accountInfo")))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let version = slot
                .and_then(|s| s.get("version").or_else(|| s.get("agyVersion")))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let docs_url = reg_entry
                .and_then(|r| r.get("docsUrl"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(*default_docs)
                .to_string();
            let models: Vec<String> = if connected {
                entry
                    .and_then(|e| e.get("models"))
                    .and_then(|v| v.as_array())
                    .or_else(|| slot.and_then(|s| s.get("models")).and_then(|v| v.as_array()))
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()))
                            .map(|s| s.to_string())
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let default_model = models.first().cloned().unwrap_or_default();
            let quota_summary = format_quota_summary(entry.and_then(|e| e.get("quota")));
            let expires_at = entry
                .and_then(|e| e.get("expiresAt"))
                .and_then(|v| v.as_u64());
            let has_refresh_token = entry
                .and_then(|e| e.get("hasRefreshToken"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let quota_windows = parse_windows_from_quota_value(entry.and_then(|e| e.get("quota")));
            CliSourceItem {
                id: (*id).to_string(),
                display_name: (*name).to_string(),
                vendor: (*vendor).to_string(),
                login_command: (*cmd).to_string(),
                docs_url,
                version,
                models,
                default_model,
                connected,
                active: active_cli.as_deref() == Some(*id),
                expired,
                account_email,
                quota_summary,
                expires_at,
                has_refresh_token,
                quota_windows,
            }
        })
        .collect()
}

fn parse_windows_from_quota_value(quota: Option<&Value>) -> Vec<CliQuotaWindow> {
    let Some(q) = quota else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = q.get("windows").and_then(|v| v.as_array()) {
        for w in arr {
            let label = w
                .get("label")
                .or_else(|| w.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("Usage")
                .to_string();
            let remaining = w
                .get("remaining")
                .or_else(|| w.get("remainingPercent"))
                .or_else(|| w.get("remaining_percent"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                .clamp(0.0, 100.0);
            let exhausted = w
                .get("exhausted")
                .and_then(|v| v.as_bool())
                .unwrap_or(remaining <= 0.0);
            out.push(CliQuotaWindow {
                label,
                remaining,
                exhausted,
            });
        }
    }
    out
}

pub fn parse_cli_quota_buckets(
    val: &Value,
) -> std::collections::HashMap<String, Vec<CliQuotaWindow>> {
    let mut map = std::collections::HashMap::new();
    let Some(list) = val.get("data").and_then(|v| v.as_array()) else {
        return map;
    };
    for entry in list {
        let Some(provider) = entry.get("provider").and_then(|v| v.as_str()) else {
            continue;
        };
        let mut windows = Vec::new();
        if let Some(buckets) = entry.get("buckets").and_then(|v| v.as_array()) {
            for b in buckets {
                let label = b
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Usage")
                    .to_string();
                let remaining = b
                    .get("remaining")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    .clamp(0.0, 100.0);
                let exhausted = b
                    .get("exhausted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(remaining <= 0.0);
                windows.push(CliQuotaWindow {
                    label,
                    remaining,
                    exhausted,
                });
            }
        }
        map.insert(provider.to_string(), windows);
    }
    map
}

pub fn format_expiry_date(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{:02}/{:02}/{}", d, m, year)
}

fn format_quota_summary(quota: Option<&Value>) -> String {
    let Some(q) = quota else {
        return String::new();
    };
    if q.is_null() {
        return String::new();
    }
    if let Some(pct) = q
        .get("remainingPercent")
        .or_else(|| q.get("remaining_percent"))
        .and_then(|v| v.as_f64())
    {
        return format!("{:.0}% remaining", pct);
    }
    if let Some(label) = q.get("plan").or_else(|| q.get("status")).and_then(|v| v.as_str()) {
        return label.to_string();
    }
    if q.get("available").and_then(|v| v.as_bool()) == Some(true) {
        return "Quota healthy".to_string();
    }
    String::new()
}

pub fn parse_automation_prefs(settings: &Value) -> OfficeAutomationPrefs {
    let office = settings.get("office");
    OfficeAutomationPrefs {
        auto_open_office: office
            .and_then(|o| o.get("autoOpenOffice"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        auto_backup: office
            .and_then(|o| o.get("autoBackup"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        desktop_notification: office
            .and_then(|o| o.get("desktopNotification"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        smart_compaction: office
            .and_then(|o| o.get("smartCompaction"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
    }
}

pub fn automation_prefs_patch(prefs: &OfficeAutomationPrefs) -> Value {
    json!({
        "office": {
            "autoOpenOffice": prefs.auto_open_office,
            "autoBackup": prefs.auto_backup,
            "desktopNotification": prefs.desktop_notification,
            "smartCompaction": prefs.smart_compaction,
        }
    })
}

pub fn is_free_model(model_id: &str) -> bool {
    let lower = model_id.to_ascii_lowercase();
    lower.ends_with(":free") || lower.contains("-free") || lower.contains("/free")
}

pub fn model_family_tag(model_id: &str) -> &'static str {
    let lower = model_id.to_ascii_lowercase();
    if lower.contains("claude") {
        "Claude"
    } else if lower.contains("gemini") {
        "Gemini"
    } else if lower.contains("gpt") || lower.contains("codex") || lower.starts_with("o1") || lower.starts_with("o3") {
        "GPT"
    } else if lower.contains("glm") {
        "GLM"
    } else if lower.contains("nemotron") {
        "Nemotron"
    } else if lower.contains("grok") {
        "Grok"
    } else if lower.contains("kimi") {
        "Kimi"
    } else if lower.contains("deepseek") {
        "DeepSeek"
    } else if lower.contains("qwen") {
        "Qwen"
    } else if lower.contains("llama") {
        "Llama"
    } else {
        "Other"
    }
}

pub fn mask_secret(secret: &str) -> String {
    if secret.is_empty() {
        return "(not set)".to_string();
    }
    if secret.len() <= 8 {
        return "••••••••".to_string();
    }
    format!("{}••••{}", &secret[..4], &secret[secret.len() - 4..])
}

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
            if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') {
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
            let environment = parse_json_string_map(
                val.get("environment").or_else(|| val.get("env")),
            );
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

fn key_value_patch(
    next: &[(String, String)],
    old: Option<&[(String, String)]>,
) -> Value {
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
                parts.push(
                    serde_json::to_string_pretty(item).unwrap_or_else(|_| item.to_string()),
                );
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PairingChallengeItem {
    pub id: String,
    pub code: String,
    pub label: String,
    pub scopes: Vec<String>,
    pub created_ms: u64,
    pub expires_ms: u64,
    pub attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PairedDeviceItem {
    pub id: String,
    pub name: String,
    pub token_prefix: String,
    pub scopes: Vec<String>,
    pub created_ms: u64,
    pub last_used_ms: Option<u64>,
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PairingSummary {
    pub challenges: Vec<PairingChallengeItem>,
    pub devices: Vec<PairedDeviceItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemoteAccessStatusItem {
    pub enabled: bool,
    pub bind_hostname: String,
    pub listen_url: Option<String>,
    pub public_url: Option<String>,
    pub allowed_origins: Vec<String>,
    pub require_pairing: bool,
    pub auth_configured: bool,
    pub paired_devices_count: usize,
    pub pending_challenges_count: usize,
    pub updated_ms: u64,
}

pub const MIN_PAIRING_TTL_SECS: u64 = 30;
pub const MAX_PAIRING_TTL_SECS: u64 = 3600;
pub const DEFAULT_PAIRING_TTL_SECS: u64 = 300;
pub const MAX_PAIRING_ATTEMPTS: u32 = 5;

pub fn pairing_ttl_presets() -> &'static [(&'static str, u64)] {
    &[("1m", 60), ("5m", 300), ("15m", 900), ("1h", 3600)]
}

pub fn pairing_scope_catalog() -> &'static [(&'static str, &'static str, &'static str)] {
    &[
        ("read", "Read", "Read workspace files and sessions"),
        ("write", "Write", "Modify files and run tasks"),
        ("pty", "PTY", "Access terminal sessions"),
        ("automation", "Automation", "Manage scheduled automations"),
        ("admin", "Admin", "Full administrative control"),
    ]
}

pub fn default_pairing_scopes() -> Vec<String> {
    vec!["read".to_string(), "write".to_string()]
}

pub fn scope_label(scope: &str) -> &'static str {
    match scope {
        "read" => "Read",
        "write" => "Write",
        "pty" => "PTY",
        "automation" => "Automation",
        "admin" => "Admin",
        _ => "Other",
    }
}

pub fn validate_pairing_ttl(ttl_secs: u64) -> Result<u64, String> {
    if !(MIN_PAIRING_TTL_SECS..=MAX_PAIRING_TTL_SECS).contains(&ttl_secs) {
        return Err(format!(
            "Pairing TTL must be between {} and {} seconds.",
            MIN_PAIRING_TTL_SECS, MAX_PAIRING_TTL_SECS
        ));
    }
    Ok(ttl_secs)
}

pub fn sanitize_pairing_scopes(selected: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for (scope, _, _) in pairing_scope_catalog() {
        if selected
            .iter()
            .any(|s| s.trim().eq_ignore_ascii_case(scope))
        {
            out.push((*scope).to_string());
        }
    }
    if out.is_empty() {
        default_pairing_scopes()
    } else {
        out
    }
}

pub fn pairing_create_payload(
    label: &str,
    scopes: &[String],
    ttl_secs: u64,
) -> Result<Value, String> {
    let ttl = validate_pairing_ttl(ttl_secs)?;
    let clean_label = label.trim();
    let final_label = if clean_label.is_empty() {
        "Remote Client".to_string()
    } else {
        clean_label.chars().take(80).collect()
    };
    Ok(json!({
        "label": final_label,
        "scopes": sanitize_pairing_scopes(scopes),
        "ttl_secs": ttl,
    }))
}

fn parse_scopes_value(val: Option<&Value>) -> Vec<String> {
    val.and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.as_str())
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn parse_pairing_challenge_item(val: &Value) -> Option<PairingChallengeItem> {
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let label = val
        .get("label")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Remote Client".to_string());
    let code = val
        .get("code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let created_ms = val
        .get("createdMs")
        .or_else(|| val.get("created_ms"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let expires_ms = val
        .get("expiresMs")
        .or_else(|| val.get("expires_ms"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let attempts = val
        .get("attempts")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32;
    Some(PairingChallengeItem {
        id,
        code,
        label,
        scopes: parse_scopes_value(val.get("scopes")),
        created_ms,
        expires_ms,
        attempts,
    })
}

fn parse_paired_device_item(val: &Value) -> Option<PairedDeviceItem> {
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let name = val
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown device".to_string());
    let token_prefix = val
        .get("tokenPrefix")
        .or_else(|| val.get("token_prefix"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let created_ms = val
        .get("createdMs")
        .or_else(|| val.get("created_ms"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let last_used_ms = val
        .get("lastUsedMs")
        .or_else(|| val.get("last_used_ms"))
        .and_then(|v| v.as_u64());
    let revoked = val
        .get("revoked")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Some(PairedDeviceItem {
        id,
        name,
        token_prefix,
        scopes: parse_scopes_value(val.get("scopes")),
        created_ms,
        last_used_ms,
        revoked,
    })
}

pub fn parse_pairing_challenge(val: &Value) -> Option<PairingChallengeItem> {
    parse_pairing_challenge_item(val)
}

pub fn parse_pairing_summary(val: &Value) -> PairingSummary {
    let challenges = val
        .get("challenges")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(parse_pairing_challenge_item)
                .collect()
        })
        .unwrap_or_default();
    let devices = val
        .get("devices")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_paired_device_item).collect())
        .unwrap_or_default();
    PairingSummary {
        challenges,
        devices,
    }
}

pub fn parse_remote_access_status(val: &Value) -> RemoteAccessStatusItem {
    let bind_hostname = val
        .get("bindHostname")
        .or_else(|| val.get("bind_hostname"))
        .and_then(|v| v.as_str())
        .unwrap_or("127.0.0.1")
        .to_string();
    let listen_url = val
        .get("listenUrl")
        .or_else(|| val.get("listen_url"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let public_url = val
        .get("publicUrl")
        .or_else(|| val.get("public_url"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let allowed_origins = val
        .get("allowedOrigins")
        .or_else(|| val.get("allowed_origins"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.as_str().map(|x| x.to_string()))
                .collect()
        })
        .unwrap_or_default();
    RemoteAccessStatusItem {
        enabled: val
            .get("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        bind_hostname,
        listen_url,
        public_url,
        allowed_origins,
        require_pairing: val
            .get("requirePairing")
            .or_else(|| val.get("require_pairing"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        auth_configured: val
            .get("authConfigured")
            .or_else(|| val.get("auth_configured"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        paired_devices_count: val
            .get("pairedDevicesCount")
            .or_else(|| val.get("paired_devices_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize,
        pending_challenges_count: val
            .get("pendingChallengesCount")
            .or_else(|| val.get("pending_challenges_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize,
        updated_ms: val
            .get("updatedMs")
            .or_else(|| val.get("updated_ms"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
    }
}

pub fn is_challenge_id(id: &str) -> bool {
    id.starts_with("pair_")
}

pub fn pairing_revoke_path(id: &str) -> String {
    format!("/api/pairing/{}", encode_mcp_path_segment(id))
}

pub fn pairing_attempts_label(attempts: u32) -> String {
    format!("{}/{}", attempts.min(MAX_PAIRING_ATTEMPTS), MAX_PAIRING_ATTEMPTS)
}

pub fn format_pairing_countdown(expires_ms: u64, now_ms: u64) -> String {
    if expires_ms <= now_ms {
        return "Expired".to_string();
    }
    let secs = (expires_ms - now_ms + 999) / 1000;
    if secs >= 3600 {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

pub fn format_pairing_timestamp(ms: u64) -> String {
    crate::pages::tasks::model::format_automation_timestamp(ms)
}

pub fn remote_access_state_label(enabled: bool) -> &'static str {
    if enabled {
        "Enabled"
    } else {
        "Disabled"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
    use arunika_engine::EngineRuntime;

    #[test]
    fn parse_providers_and_cli_sources_extract_expected_fields() {
        let p_val = json!({
            "data": [
                {
                    "id": "openai",
                    "name": "OpenAI",
                    "type": "openai",
                    "baseUrl": "https://api.openai.com/v1",
                    "apiKey": "sk-test12345678",
                    "model": "gpt-4o",
                    "active": true,
                    "priority": 1
                },
                {
                    "id": "local-cli",
                    "name": "Local CLI Bridge",
                    "type": "local-cli",
                    "active": true,
                    "isCli": true
                }
            ]
        });
        let providers = parse_providers_list(&p_val);
        assert_eq!(providers.len(), 2);
        assert_eq!(providers[0].model, "gpt-4o");
        assert!(providers[1].is_cli);
        assert_eq!(mask_secret(&providers[0].api_key), "sk-t••••5678");

        let cli_val = json!({
            "sources": {
                "antigravity": {
                    "connected": true,
                    "expired": false,
                    "accountEmail": "dev@arunika.app",
                    "models": ["gemini-3-flash", "claude-sonnet-5-5-medium"],
                    "quota": { "remainingPercent": 88.0 }
                },
                "codex": {
                    "connected": true,
                    "expired": false,
                    "accountEmail": "dev@openai.test",
                    "models": ["gpt-5.6-terra"]
                },
                "kiro": {
                    "connected": false,
                    "expired": false
                }
            },
            "activeCli": "antigravity",
            "data": {
                "antigravity": { "agyVersion": "1.3.1" },
                "codex": { "version": "0.1.0" },
                "registry": [
                    { "id": "codex", "docsUrl": "https://chatgpt.com/codex" }
                ]
            }
        });
        let clis = parse_cli_sources(&cli_val);
        let agy = clis.iter().find(|c| c.id == "antigravity").unwrap();
        assert!(agy.connected);
        assert!(agy.active);
        assert_eq!(agy.account_email, "dev@arunika.app");
        assert_eq!(agy.quota_summary, "88% remaining");
        assert_eq!(agy.version, "1.3.1");
        assert_eq!(agy.docs_url, "https://antigravity.google.com");
        assert!(!agy.models.is_empty());
        assert_eq!(agy.default_model, "gemini-3-flash");

        let codex = clis.iter().find(|c| c.id == "codex").unwrap();
        assert!(!codex.active);
        assert_eq!(codex.version, "0.1.0");
        assert_eq!(codex.docs_url, "https://chatgpt.com/codex");
        assert_eq!(codex.models, vec!["gpt-5.6-terra"]);

        let kiro = clis.iter().find(|c| c.id == "kiro").unwrap();
        assert!(!kiro.connected);
        assert!(kiro.models.is_empty());
        assert_eq!(format_cli_model_label("kiro/claude-sonnet-4.6"), "claude-sonnet-4.6");

        let quotas = parse_cli_quota_buckets(&json!({
            "data": [{
                "provider": "kiro",
                "ok": true,
                "buckets": [{
                    "label": "Credit (49/50)",
                    "remaining": 98,
                    "exhausted": false
                }]
            }]
        }));
        assert_eq!(quotas.get("kiro").unwrap().len(), 1);
        assert_eq!(quotas["kiro"][0].label, "Credit (49/50)");
        assert_eq!(quotas["kiro"][0].remaining, 98.0);
        assert_eq!(format_expiry_date(1_797_638_400_000), "19/12/2026");
    }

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
        assert_eq!(
            preview,
            "hello\n\n[binary resource: 4 base64 characters]"
        );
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
        assert_eq!(configs[0].environment, vec![("API_KEY".to_string(), "secret".to_string())]);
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
        assert_eq!(format_command_line(&local.command), "npx -y @modelcontextprotocol/server-filesystem \"C:\\My Docs\"");
        assert_eq!(
            parse_command_line(&format_command_line(&local.command)),
            local.command
        );

        let default_timeout = validate_mcp_form(
            McpTransportKind::Local,
            "fs",
            "echo hi",
            "",
            "",
            "",
            false,
        )
        .unwrap();
        assert_eq!(default_timeout.timeout_ms, DEFAULT_MCP_TIMEOUT_MS);
        assert!(!default_timeout.enabled);

        assert!(validate_mcp_form(McpTransportKind::Local, "", "echo hi", "", "", "", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Local, "bad name", "echo hi", "", "", "", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Local, "fs", "   ", "", "", "", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "", "abc", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "", "500", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "", "999999", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "NO_EQUALS", "", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Local, "fs", "echo hi", "", "=value", "", true).is_err());

        assert!(validate_mcp_form(McpTransportKind::Remote, "r", "", "", "", "", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Remote, "r", "", "ftp://host/mcp", "", "", true).is_err());
        assert!(validate_mcp_form(McpTransportKind::Remote, "r", "", "https://", "", "", true).is_err());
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

    #[test]
    fn pairing_ttl_scopes_and_payload_validation() {
        assert_eq!(pairing_ttl_presets(), &[("1m", 60), ("5m", 300), ("15m", 900), ("1h", 3600)]);
        assert_eq!(validate_pairing_ttl(30).unwrap(), 30);
        assert_eq!(validate_pairing_ttl(3600).unwrap(), 3600);
        assert!(validate_pairing_ttl(29).is_err());
        assert!(validate_pairing_ttl(3601).is_err());

        assert_eq!(default_pairing_scopes(), vec!["read".to_string(), "write".to_string()]);
        assert_eq!(
            sanitize_pairing_scopes(&["WRITE".to_string(), "bogus".to_string(), "read".to_string(), "admin".to_string()]),
            vec!["read".to_string(), "write".to_string(), "admin".to_string()]
        );
        assert_eq!(sanitize_pairing_scopes(&[]), default_pairing_scopes());

        let default_payload = pairing_create_payload("   ", &[], 300).unwrap();
        assert_eq!(default_payload["label"], "Remote Client");
        assert_eq!(default_payload["scopes"], json!(["read", "write"]));
        assert_eq!(default_payload["ttl_secs"], 300);

        let custom = pairing_create_payload(
            "  My Phone  ",
            &["write".to_string(), "automation".to_string()],
            60,
        )
        .unwrap();
        assert_eq!(custom["label"], "My Phone");
        assert_eq!(custom["scopes"], json!(["write", "automation"]));
        assert_eq!(custom["ttl_secs"], 60);
        assert!(pairing_create_payload("Phone", &[], 10).is_err());
        assert!(pairing_create_payload("Phone", &[], 4000).is_err());
        assert_eq!(scope_label("pty"), "PTY");
        assert_eq!(scope_label("nope"), "Other");
        assert_eq!(pairing_scope_catalog().len(), 5);
    }

    #[test]
    fn parse_pairing_summary_challenge_and_devices() {
        let summary = json!({
            "challenges": [
                {
                    "id": "pair_1",
                    "label": "Laptop",
                    "scopes": ["read", "write"],
                    "createdMs": 1000,
                    "expiresMs": 301000,
                    "attempts": 2
                },
                { "label": "Missing id" }
            ],
            "devices": [
                {
                    "id": "dev_1",
                    "name": "Pixel 9",
                    "tokenPrefix": "arnk_ab12",
                    "scopes": ["read"],
                    "createdMs": 500,
                    "lastUsedMs": 900,
                    "revoked": false
                },
                {
                    "id": "dev_2",
                    "name": "Old Tablet",
                    "token_prefix": "arnk_old",
                    "scopes": ["write", "admin"],
                    "created_ms": 400,
                    "last_used_ms": null,
                    "revoked": true
                },
                { "name": "No id" }
            ]
        });
        let parsed = parse_pairing_summary(&summary);
        assert_eq!(parsed.challenges.len(), 1);
        assert_eq!(parsed.challenges[0].id, "pair_1");
        assert_eq!(parsed.challenges[0].label, "Laptop");
        assert_eq!(parsed.challenges[0].scopes, vec!["read", "write"]);
        assert_eq!(parsed.challenges[0].attempts, 2);
        assert!(parsed.challenges[0].code.is_empty());
        assert_eq!(parsed.devices.len(), 2);
        assert_eq!(parsed.devices[0].name, "Pixel 9");
        assert_eq!(parsed.devices[0].token_prefix, "arnk_ab12");
        assert_eq!(parsed.devices[0].last_used_ms, Some(900));
        assert!(!parsed.devices[0].revoked);
        assert_eq!(parsed.devices[1].token_prefix, "arnk_old");
        assert_eq!(parsed.devices[1].created_ms, 400);
        assert_eq!(parsed.devices[1].last_used_ms, None);
        assert!(parsed.devices[1].revoked);
        assert!(parse_pairing_summary(&json!({})).challenges.is_empty());
        assert!(parse_pairing_summary(&json!({})).devices.is_empty());

        let created = parse_pairing_challenge(&json!({
            "id": "pair_9",
            "code": "ABCD-EFGH",
            "label": "Phone",
            "scopes": ["read"],
            "createdMs": 1000,
            "expiresMs": 301000,
            "attempts": 0
        }))
        .unwrap();
        assert_eq!(created.code, "ABCD-EFGH");
        assert_eq!(created.expires_ms, 301000);
        assert!(parse_pairing_challenge(&json!({ "code": "NOPE" })).is_none());
    }

    #[test]
    fn parse_remote_access_status_and_pairing_formatting() {
        let status = parse_remote_access_status(&json!({
            "enabled": true,
            "bindHostname": "0.0.0.0",
            "listenUrl": "http://0.0.0.0:8787",
            "publicUrl": "https://arunika.example.com",
            "allowedOrigins": ["https://app.example.com"],
            "requirePairing": true,
            "authConfigured": true,
            "pairedDevicesCount": 2,
            "pendingChallengesCount": 1,
            "updatedMs": 12345
        }));
        assert!(status.enabled);
        assert_eq!(status.bind_hostname, "0.0.0.0");
        assert_eq!(status.listen_url.as_deref(), Some("http://0.0.0.0:8787"));
        assert_eq!(status.public_url.as_deref(), Some("https://arunika.example.com"));
        assert_eq!(status.allowed_origins, vec!["https://app.example.com"]);
        assert!(status.require_pairing);
        assert!(status.auth_configured);
        assert_eq!(status.paired_devices_count, 2);
        assert_eq!(status.pending_challenges_count, 1);
        assert_eq!(status.updated_ms, 12345);

        let fallback = parse_remote_access_status(&json!({}));
        assert!(!fallback.enabled);
        assert_eq!(fallback.bind_hostname, "127.0.0.1");
        assert!(fallback.listen_url.is_none());
        assert!(fallback.require_pairing);
        assert!(!fallback.auth_configured);

        assert!(is_challenge_id("pair_abc"));
        assert!(!is_challenge_id("dev_abc"));
        assert_eq!(pairing_revoke_path("pair_abc"), "/api/pairing/pair_abc");
        assert_eq!(pairing_revoke_path("dev/1"), "/api/pairing/dev%2F1");
        assert_eq!(pairing_attempts_label(2), "2/5");
        assert_eq!(pairing_attempts_label(9), "5/5");
        assert_eq!(remote_access_state_label(true), "Enabled");
        assert_eq!(remote_access_state_label(false), "Disabled");

        let now = 1_700_000_000_000u64;
        assert_eq!(format_pairing_countdown(now, now), "Expired");
        assert_eq!(format_pairing_countdown(now - 1, now), "Expired");
        assert_eq!(format_pairing_countdown(now + 65_000, now), "1:05");
        assert_eq!(format_pairing_countdown(now + 3_600_000, now), "1h 00m");
        assert_eq!(format_pairing_countdown(now + 3_661_000, now), "1h 01m");
        assert_eq!(format_pairing_timestamp(0), "1970-01-01 00:00 UTC");
        assert_eq!(
            format_pairing_timestamp(1_700_000_000_000),
            "2023-11-14 22:13 UTC"
        );
    }

    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
    #[test]
    fn automation_prefs_roundtrip_via_engine_settings() {
        let rt = EngineRuntime::in_memory();
        let prefs = OfficeAutomationPrefs {
            auto_open_office: true,
            auto_backup: false,
            desktop_notification: true,
            smart_compaction: false,
        };
        let _ = rt.patch_settings(&automation_prefs_patch(&prefs));
        let loaded = parse_automation_prefs(&rt.read_settings());
        assert_eq!(loaded, prefs);
    }
}
