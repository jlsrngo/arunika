use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Models,
    Cli,
    Apps,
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
