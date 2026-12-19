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
    pub active: bool,
    pub priority: u64,
    pub is_cli: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliSourceItem {
    pub id: String,
    pub display_name: String,
    pub vendor: String,
    pub login_command: String,
    pub connected: bool,
    pub expired: bool,
    pub account_email: String,
    pub quota_summary: String,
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

pub fn cli_catalog_descriptors() -> &'static [(&'static str, &'static str, &'static str, &'static str)] {
    &[
        ("claude", "Claude Code", "Anthropic", "claude auth login"),
        ("codex", "Codex CLI", "OpenAI", "codex login"),
        ("antigravity", "Antigravity CLI", "Google DeepMind", "agy"),
        ("opencode", "OpenCode CLI", "OpenCode", "opencode auth login"),
        ("kiro", "Kiro CLI", "AWS", "kiro login"),
        ("groq", "Groq", "Groq", "groq auth"),
    ]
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
            active,
            priority,
            is_cli,
        });
    }
    out
}

pub fn parse_cli_sources(val: &Value) -> Vec<CliSourceItem> {
    let sources = val.get("sources").and_then(|v| v.as_object());
    cli_catalog_descriptors()
        .iter()
        .map(|(id, name, vendor, cmd)| {
            let entry = sources.and_then(|m| m.get(*id));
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
            let quota_summary = format_quota_summary(entry.and_then(|e| e.get("quota")));
            CliSourceItem {
                id: (*id).to_string(),
                display_name: (*name).to_string(),
                vendor: (*vendor).to_string(),
                login_command: (*cmd).to_string(),
                connected,
                expired,
                account_email,
                quota_summary,
            }
        })
        .collect()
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
                    "quota": { "remainingPercent": 88.0 }
                }
            }
        });
        let clis = parse_cli_sources(&cli_val);
        let agy = clis.iter().find(|c| c.id == "antigravity").unwrap();
        assert!(agy.connected);
        assert_eq!(agy.account_email, "dev@arunika.app");
        assert_eq!(agy.quota_summary, "88% remaining");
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
