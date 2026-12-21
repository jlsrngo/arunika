use crate::panels::workspace_settings::mcp_model::encode_mcp_path_segment;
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
    pub used: f64,
    pub total: f64,
    pub remaining_value: f64,
    pub unit: String,
    pub unlimited: bool,
    pub reset_at: Option<String>,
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
    pub plan: String,
    pub quota_message: String,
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
        ("9router", "9Router", "9Router", "9router", "https://github.com/decolua/9router"),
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
        "9router" => &[
            "claude-sonnet-4-6",
            "gpt-5.4",
            "gemini-3.8-pro-high",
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
            let slot = data.and_then(|d| {
                d.get(*id).or_else(|| {
                    if *id == "9router" {
                        d.get("nineRouter")
                    } else {
                        None
                    }
                })
            });
            let reg_entry = registry.and_then(|arr| {
                arr.iter().find(|item| {
                    let rid = item.get("id").and_then(|v| v.as_str());
                    rid == Some(*id) || (*id == "9router" && rid == Some("nineRouter"))
                })
            });
            let connected = entry
                .and_then(|e| e.get("connected"))
                .and_then(|v| v.as_bool())
                .or_else(|| {
                    if *id == "9router" {
                        slot.and_then(|s| s.get("running").and_then(|v| v.as_bool()))
                    } else {
                        None
                    }
                })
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
            let quota_obj = entry.and_then(|e| e.get("quota"));
            let quota_summary = format_quota_summary(quota_obj);
            let plan = quota_obj
                .and_then(|q| q.get("plan"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let quota_message = quota_obj
                .and_then(|q| q.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let expires_at = entry
                .and_then(|e| e.get("expiresAt"))
                .and_then(|v| v.as_u64());
            let has_refresh_token = entry
                .and_then(|e| e.get("hasRefreshToken"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let quota_windows = parse_windows_from_quota_value(quota_obj);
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
                plan,
                quota_message,
                expires_at,
                has_refresh_token,
                quota_windows,
            }
        })
        .collect()
}

fn parse_quota_window(w: &Value) -> CliQuotaWindow {
    let label = w
        .get("displayName")
        .or_else(|| w.get("label"))
        .or_else(|| w.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("Usage")
        .to_string();
    let remaining = w
        .get("remainingPercentage")
        .or_else(|| w.get("remainingPercent"))
        .or_else(|| w.get("remaining_percent"))
        .or_else(|| w.get("remaining"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        .clamp(0.0, 100.0);
    let total = w.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let used = w.get("used").and_then(|v| v.as_f64()).unwrap_or_else(|| {
        if total > 0.0 {
            (total * (100.0 - remaining) / 100.0).max(0.0)
        } else {
            (100.0 - remaining).max(0.0)
        }
    });
    let remaining_value = w
        .get("remainingValue")
        .and_then(|v| v.as_f64())
        .unwrap_or_else(|| (total - used).max(0.0));
    let unit = w
        .get("unit")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let unlimited = w.get("unlimited").and_then(|v| v.as_bool()).unwrap_or(false);
    let reset_at = w
        .get("resetAt")
        .or_else(|| w.get("resetsAt"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let exhausted = w
        .get("exhausted")
        .and_then(|v| v.as_bool())
        .unwrap_or(!unlimited && remaining <= 0.0);
    CliQuotaWindow {
        label,
        remaining,
        exhausted,
        used,
        total,
        remaining_value,
        unit,
        unlimited,
        reset_at,
    }
}

fn parse_windows_from_quota_value(quota: Option<&Value>) -> Vec<CliQuotaWindow> {
    let Some(q) = quota else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = q.get("windows").and_then(|v| v.as_array()) {
        for w in arr {
            out.push(parse_quota_window(w));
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
                windows.push(parse_quota_window(b));
            }
        }
        map.insert(provider.to_string(), windows);
    }
    map
}

pub fn apply_cli_quota_meta(sources: &mut [CliSourceItem], val: &Value) {
    let Some(list) = val.get("data").and_then(|v| v.as_array()) else {
        return;
    };
    for entry in list {
        let Some(provider) = entry.get("provider").and_then(|v| v.as_str()) else {
            continue;
        };
        if let Some(src) = sources.iter_mut().find(|s| s.id == provider) {
            if let Some(plan) = entry.get("plan").and_then(|v| v.as_str()) {
                let trimmed = plan.trim();
                if !trimmed.is_empty() {
                    src.plan = trimmed.to_string();
                }
            }
            if let Some(msg) = entry.get("message").and_then(|v| v.as_str()) {
                src.quota_message = msg.trim().to_string();
            } else if entry.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                src.quota_message.clear();
            }
        }
    }
}

pub fn quota_severity(remaining_pct: f64) -> &'static str {
    if remaining_pct > 70.0 {
        "ok"
    } else if remaining_pct >= 30.0 {
        "warn"
    } else {
        "danger"
    }
}

pub fn format_quota_number(v: f64) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    let is_int = (rounded - rounded.round()).abs() < 1e-6;
    let raw = if is_int {
        format!("{:.0}", rounded.round())
    } else {
        let s = format!("{:.2}", rounded);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let (int_part, frac_part) = match raw.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (raw.as_str(), None),
    };
    let neg = int_part.starts_with('-');
    let digits = int_part.trim_start_matches('-');
    let mut out = String::new();
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        out.push('-');
    }
    let formatted_int: String = out.chars().rev().collect();
    match frac_part {
        Some(f) if !f.is_empty() => format!("{}.{}", formatted_int, f),
        _ => formatted_int,
    }
}

pub fn format_quota_usage_line(w: &CliQuotaWindow) -> String {
    if w.unlimited {
        return format!("{} used · Unlimited", format_quota_number(w.used));
    }
    let total_str = if w.total > 0.0 {
        format_quota_number(w.total)
    } else {
        "∞".to_string()
    };
    if w.unit.is_empty() {
        format!("{} / {}", format_quota_number(w.used), total_str)
    } else if w.unit == "%" {
        format!("{} / {}%", format_quota_number(w.used), total_str)
    } else {
        format!(
            "{} / {} {}",
            format_quota_number(w.used),
            total_str,
            w.unit
        )
    }
}

pub fn parse_iso_utc_ms(iso: &str) -> Option<u64> {
    let s = iso.trim();
    if s.len() < 19 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u64 = s.get(5..7)?.parse().ok()?;
    let day: u64 = s.get(8..10)?.parse().ok()?;
    let hour: u64 = s.get(11..13)?.parse().ok()?;
    let min: u64 = s.get(14..16)?.parse().ok()?;
    let sec: u64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 59 {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    if days < 0 {
        return None;
    }
    let secs = (days as i64) * 86_400 + (hour * 3600 + min * 60 + sec) as i64;
    Some((secs as u64) * 1000)
}

pub fn format_quota_countdown_ms(reset_ms: u64, now_ms: u64) -> String {
    if reset_ms <= now_ms {
        return "Resetting soon".to_string();
    }
    let diff_mins = (reset_ms - now_ms) / 60_000;
    let days = diff_mins / 1440;
    let hours = (diff_mins % 1440) / 60;
    let mins = diff_mins % 60;
    if days > 0 {
        format!("{}d {}h", days, hours)
    } else if hours > 0 {
        format!("{}h {}m", hours, mins)
    } else {
        format!("{}m", mins.max(1))
    }
}

pub fn format_quota_reset_label(reset_at: Option<&str>, now_ms: u64) -> String {
    let Some(raw) = reset_at.map(str::trim).filter(|s| !s.is_empty()) else {
        return String::new();
    };
    let Some(reset_ms) = parse_iso_utc_ms(raw) else {
        return raw.to_string();
    };
    let countdown = format_quota_countdown_ms(reset_ms, now_ms);
    let secs = (reset_ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400) as u64;
    let hour24 = sod / 3600;
    let min = (sod % 3600) / 60;
    let ampm = if hour24 >= 12 { "PM" } else { "AM" };
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon_str = MONTHS.get((m as usize).saturating_sub(1)).copied().unwrap_or("Jan");
    format!("Resets in {} ({} {}, {}:{:02} {} UTC)", countdown, mon_str, d, hour12, min, ampm)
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
                "plan": "Kiro Free",
                "buckets": [{
                    "label": "Credits",
                    "used": 12.5,
                    "total": 50.0,
                    "remainingValue": 37.5,
                    "remainingPercentage": 75.0,
                    "remaining": 75,
                    "unit": "credits",
                    "resetAt": "2026-12-25T14:30:00Z",
                    "exhausted": false
                }]
            }]
        }));
        assert_eq!(quotas.get("kiro").unwrap().len(), 1);
        let kw = &quotas["kiro"][0];
        assert_eq!(kw.label, "Credits");
        assert_eq!(kw.remaining, 75.0);
        assert_eq!(format_quota_usage_line(kw), "12.5 / 50 credits");
        assert_eq!(quota_severity(75.0), "ok");
        assert_eq!(quota_severity(50.0), "warn");
        assert_eq!(quota_severity(10.0), "danger");
        assert_eq!(format_quota_number(1000.0), "1,000");
        assert_eq!(
            format_quota_reset_label(Some("2026-12-25T14:30:00Z"), parse_iso_utc_ms("2026-12-25T12:15:00Z").unwrap()),
            "Resets in 2h 15m (Dec 25, 2:30 PM UTC)"
        );
        let mut mutable_clis = clis.clone();
        apply_cli_quota_meta(
            &mut mutable_clis,
            &json!({
                "data": [{
                    "provider": "kiro",
                    "ok": false,
                    "plan": "Kiro Pro",
                    "message": "Usage API unavailable"
                }]
            }),
        );
        let kiro_after = mutable_clis.iter().find(|c| c.id == "kiro").unwrap();
        assert_eq!(kiro_after.plan, "Kiro Pro");
        assert_eq!(kiro_after.quota_message, "Usage API unavailable");
        assert!(clis.iter().any(|c| c.id == "9router"));
        assert!(!clis.iter().any(|c| c.id == "groq"));
        assert_eq!(format_expiry_date(1_797_638_400_000), "19/12/2026");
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
