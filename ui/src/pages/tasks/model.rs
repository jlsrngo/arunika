use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSubtask {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_column")]
    pub column_id: String,
    #[serde(default)]
    pub target_date: String,
    #[serde(default)]
    pub reminder_time: String,
    #[serde(default)]
    pub attached_file: String,
    #[serde(default)]
    pub subtasks: Vec<TaskSubtask>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

fn default_column() -> String {
    "today".to_string()
}

pub fn active_columns() -> &'static [(&'static str, &'static str)] {
    &[
        ("overdue", "Overdue"),
        ("today", "Today"),
        ("inprogress", "In Progress"),
        ("upcoming", "Upcoming"),
    ]
}

pub fn parse_tasks_response(val: &Value) -> Vec<TaskItem> {
    let arr = val
        .get("tasks")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    arr.into_iter()
        .filter_map(|v| serde_json::from_value::<TaskItem>(v).ok())
        .collect()
}

pub fn filter_tasks<'a>(
    tasks: &'a [TaskItem],
    query: &str,
    include_done_only: bool,
) -> Vec<&'a TaskItem> {
    let q = query.trim().to_lowercase();
    tasks
        .iter()
        .filter(|t| {
            let is_done = t.column_id == "done";
            if include_done_only && !is_done {
                return false;
            }
            if !include_done_only && is_done {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            t.title.to_lowercase().contains(&q)
                || t.description.to_lowercase().contains(&q)
                || t.attached_file.to_lowercase().contains(&q)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AutomationItem {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub directory: String,
    #[serde(default, alias = "intervalSecs")]
    pub interval_secs: u64,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, alias = "createdMs")]
    pub created_ms: u64,
    #[serde(default, alias = "lastRunMs")]
    pub last_run_ms: Option<u64>,
    #[serde(default, alias = "nextRunMs")]
    pub next_run_ms: Option<u64>,
    #[serde(default, alias = "lastStatus")]
    pub last_status: Option<String>,
    #[serde(default, alias = "lastOutput")]
    pub last_output: Option<String>,
}

pub const MIN_AUTOMATION_INTERVAL_SECS: u64 = 60;
pub const DEFAULT_AUTOMATION_INTERVAL_SECS: u64 = 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationFormData {
    pub name: String,
    pub prompt: String,
    pub directory: String,
    pub interval_secs: u64,
}

pub fn automation_interval_presets() -> &'static [(&'static str, u64)] {
    &[
        ("5m", 300),
        ("15m", 900),
        ("1h", 3600),
        ("6h", 21600),
        ("24h", 86400),
    ]
}

pub fn parse_automation_item(val: &Value) -> Option<AutomationItem> {
    let item: AutomationItem = serde_json::from_value(val.clone()).ok()?;
    if item.id.trim().is_empty() {
        return None;
    }
    Some(item)
}

pub fn parse_automations(val: &Value) -> Vec<AutomationItem> {
    let arr = if let Some(items) = val.as_array() {
        items
    } else if let Some(items) = val
        .get("automations")
        .or_else(|| val.get("data"))
        .or_else(|| val.get("items"))
        .and_then(|v| v.as_array())
    {
        items
    } else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(parse_automation_item)
        .collect()
}

pub fn encode_automation_path_segment(raw: &str) -> String {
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

pub fn format_interval_label(secs: u64) -> String {
    if secs < 60 {
        return format!("{}s", secs);
    }
    if secs % 3600 == 0 {
        format!("{}h", secs / 3600)
    } else if secs % 60 == 0 {
        format!("{}m", secs / 60)
    } else {
        format!("{}m {}s", secs / 60, secs % 60)
    }
}

fn civil_from_days(days: i64) -> (i64, u64, u64) {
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
    (year, m, d)
}

pub fn format_automation_timestamp(ms: u64) -> String {
    let total_secs = ms / 1000;
    let days = (total_secs / 86_400) as i64;
    let secs_of_day = total_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02} UTC",
        year, month, day, hour, minute
    )
}

pub fn format_next_run_label(next_run_ms: Option<u64>, enabled: bool, now_ms: u64) -> String {
    if !enabled {
        return rust_i18n::t!("tasks.next_paused").to_string();
    }
    let Some(next) = next_run_ms else {
        return rust_i18n::t!("tasks.next_not_scheduled").to_string();
    };
    if next <= now_ms {
        return rust_i18n::t!("tasks.next_due_now").to_string();
    }
    let secs = (next - now_ms + 999) / 1000;
    rust_i18n::t!("tasks.next_in", interval = format_interval_label(secs)).to_string()
}

pub fn format_last_run_label(last_run_ms: Option<u64>, now_ms: u64) -> String {
    match last_run_ms {
        None => rust_i18n::t!("tasks.last_never").to_string(),
        Some(t) if t <= now_ms => {
            let secs = (now_ms - t) / 1000;
            if secs < 5 {
                rust_i18n::t!("tasks.last_just_now").to_string()
            } else {
                rust_i18n::t!("tasks.last_ago", interval = format_interval_label(secs)).to_string()
            }
        }
        Some(t) => format_automation_timestamp(t),
    }
}

pub fn automation_status_label(status: Option<&str>) -> String {
    match status
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("ok") | Some("success") => rust_i18n::t!("tasks.status_ok").to_string(),
        Some("error") | Some("failed") => rust_i18n::t!("tasks.status_error").to_string(),
        Some("running") => rust_i18n::t!("tasks.status_running").to_string(),
        Some("") | None => rust_i18n::t!("tasks.status_never").to_string(),
        _ => rust_i18n::t!("tasks.status_unknown").to_string(),
    }
}

pub fn automation_status_ok(status: Option<&str>) -> bool {
    matches!(
        status
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref(),
        Some("ok") | Some("success")
    )
}

pub fn automation_status_failed(status: Option<&str>) -> bool {
    matches!(
        status
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref(),
        Some("error") | Some("failed")
    )
}

pub fn format_last_output_snippet(output: Option<&str>, max_chars: usize) -> String {
    let Some(raw) = output else {
        return String::new();
    };
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    let count = collapsed.chars().count();
    if count <= max_chars {
        return collapsed;
    }
    let keep = max_chars.saturating_sub(3);
    let mut out: String = collapsed.chars().take(keep).collect();
    out.push_str("...");
    out
}

pub fn parse_custom_interval_secs(raw: &str) -> Result<u64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Interval seconds is required.".to_string());
    }
    let secs = trimmed
        .parse::<u64>()
        .map_err(|_| "Interval must be a whole number of seconds.".to_string())?;
    if secs < MIN_AUTOMATION_INTERVAL_SECS {
        return Err(format!(
            "Interval must be at least {} seconds.",
            MIN_AUTOMATION_INTERVAL_SECS
        ));
    }
    Ok(secs)
}

pub fn validate_automation_form(
    name: &str,
    prompt: &str,
    directory: &str,
    interval_secs: u64,
) -> Result<AutomationFormData, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Automation name is required.".to_string());
    }
    let clean_prompt = prompt.trim();
    if clean_prompt.is_empty() {
        return Err("Automation prompt is required.".to_string());
    }
    if interval_secs < MIN_AUTOMATION_INTERVAL_SECS {
        return Err(format!(
            "Interval must be at least {} seconds.",
            MIN_AUTOMATION_INTERVAL_SECS
        ));
    }
    Ok(AutomationFormData {
        name: clean_name.to_string(),
        prompt: clean_prompt.to_string(),
        directory: directory.trim().to_string(),
        interval_secs,
    })
}

pub fn automation_create_payload(data: &AutomationFormData, enabled: bool) -> Value {
    serde_json::json!({
        "name": data.name,
        "prompt": data.prompt,
        "directory": data.directory,
        "interval_secs": data.interval_secs,
        "enabled": enabled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_and_filter_tasks_preserve_columns_and_subtasks() {
        let val = json!({
            "ok": true,
            "tasks": [
                {
                    "id": "t1",
                    "title": "Audit Invoice Q1",
                    "description": "Cross-check Excel ledger",
                    "columnId": "today",
                    "targetDate": "2026-12-19",
                    "reminderTime": "09:00",
                    "attachedFile": "reports/q1.xlsx",
                    "subtasks": [{ "id": "st1", "title": "Export PDF", "completed": false }]
                },
                {
                    "id": "t2",
                    "title": "Old Archive",
                    "columnId": "done"
                }
            ]
        });
        let tasks = parse_tasks_response(&val);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].subtasks.len(), 1);
        assert_eq!(filter_tasks(&tasks, "ledger", false).len(), 1);
        assert_eq!(filter_tasks(&tasks, "", true).len(), 1);
    }

    #[test]
    fn parse_automations_handles_list_and_wrapper() {
        let list = json!([
            {
                "id": "auto_1",
                "name": "Daily summary",
                "prompt": "Summarize today's notes",
                "directory": "C:\\workspace",
                "interval_secs": 3600,
                "enabled": true,
                "created_ms": 1_700_000_000_000u64,
                "last_run_ms": null,
                "next_run_ms": 1_700_003_600_000u64,
                "last_status": null,
                "last_output": null
            },
            {
                "id": "auto_2",
                "name": "Hourly inbox",
                "prompt": "Check inbox",
                "directory": "",
                "interval_secs": 900,
                "enabled": false,
                "created_ms": 1000,
                "last_run_ms": 2000,
                "next_run_ms": null,
                "last_status": "ok",
                "last_output": "All clear"
            },
            { "id": "  ", "name": "Ignored" },
            { "name": "No id" }
        ]);
        let items = parse_automations(&list);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Daily summary");
        assert_eq!(items[0].interval_secs, 3600);
        assert!(items[0].enabled);
        assert_eq!(items[0].next_run_ms, Some(1_700_003_600_000));
        assert_eq!(items[1].last_status.as_deref(), Some("ok"));
        assert_eq!(items[1].last_output.as_deref(), Some("All clear"));

        let wrapped = json!({
            "automations": [
                {
                    "id": "auto_3",
                    "name": "Camel",
                    "prompt": "p",
                    "directory": "d",
                    "intervalSecs": 300,
                    "enabled": true,
                    "createdMs": 10,
                    "lastRunMs": 20,
                    "nextRunMs": 30,
                    "lastStatus": "error",
                    "lastOutput": "boom"
                }
            ]
        });
        let parsed = parse_automations(&wrapped);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].interval_secs, 300);
        assert_eq!(parsed[0].last_run_ms, Some(20));
        assert_eq!(parsed[0].next_run_ms, Some(30));
        assert_eq!(parsed[0].last_status.as_deref(), Some("error"));
        assert!(parse_automations(&json!({})).is_empty());
        assert!(parse_automation_item(&json!({ "name": "missing id" })).is_none());
    }

    #[test]
    fn automation_interval_timestamp_and_labels() {
        assert_eq!(format_interval_label(30), "30s");
        assert_eq!(format_interval_label(60), "1m");
        assert_eq!(format_interval_label(90), "1m 30s");
        assert_eq!(format_interval_label(300), "5m");
        assert_eq!(format_interval_label(3600), "1h");
        assert_eq!(format_interval_label(86400), "24h");
        assert_eq!(format_automation_timestamp(0), "1970-01-01 00:00 UTC");
        assert_eq!(
            format_automation_timestamp(1_700_000_000_000),
            "2023-11-14 22:13 UTC"
        );

        let now = 1_700_000_000_000u64;
        assert_eq!(
            format_next_run_label(Some(now + 300_000), true, now),
            "in 5m"
        );
        assert_eq!(
            format_next_run_label(Some(now + 90_000), true, now),
            "in 1m 30s"
        );
        assert_eq!(format_next_run_label(Some(now), true, now), "Due now");
        assert_eq!(format_next_run_label(Some(now - 1000), true, now), "Due now");
        assert_eq!(format_next_run_label(None, true, now), "Not scheduled");
        assert_eq!(format_next_run_label(Some(now + 300_000), false, now), "Paused");

        assert_eq!(format_last_run_label(None, now), "Never");
        assert_eq!(format_last_run_label(Some(now), now), "Just now");
        assert_eq!(format_last_run_label(Some(now - 300_000), now), "5m ago");
        assert_eq!(format_last_run_label(Some(now - 90_000), now), "1m 30s ago");

        assert_eq!(automation_status_label(None), "Never run");
        assert_eq!(automation_status_label(Some("ok")), "OK");
        assert_eq!(automation_status_label(Some("ERROR")), "Error");
        assert_eq!(automation_status_label(Some("other")), "Unknown");
        assert!(automation_status_ok(Some("ok")));
        assert!(!automation_status_ok(Some("error")));
        assert!(automation_status_failed(Some("failed")));
        assert!(!automation_status_failed(None));
    }

    #[test]
    fn automation_snippet_and_form_validation() {
        assert_eq!(format_last_output_snippet(None, 20), "");
        assert_eq!(format_last_output_snippet(Some("   \n  "), 20), "");
        assert_eq!(
            format_last_output_snippet(Some("  hello\n\n world \t again "), 40),
            "hello world again"
        );
        assert_eq!(
            format_last_output_snippet(Some("abcdefghij"), 8),
            "abcde..."
        );
        assert_eq!(format_last_output_snippet(Some("short"), 8), "short");

        let data = validate_automation_form(
            "  Daily summary ",
            "  Summarize notes ",
            " C:\\workspace ",
            60,
        )
        .unwrap();
        assert_eq!(data.name, "Daily summary");
        assert_eq!(data.prompt, "Summarize notes");
        assert_eq!(data.directory, "C:\\workspace");
        assert_eq!(data.interval_secs, 60);
        assert!(validate_automation_form("", "p", "", 60).is_err());
        assert!(validate_automation_form("n", "  ", "", 60).is_err());
        let err = validate_automation_form("n", "p", "", 59).unwrap_err();
        assert!(err.contains("60"));
        assert!(validate_automation_form("n", "p", "", 300).is_ok());

        assert!(parse_custom_interval_secs("").is_err());
        assert!(parse_custom_interval_secs("abc").is_err());
        assert!(parse_custom_interval_secs("59").is_err());
        assert_eq!(parse_custom_interval_secs(" 60 ").unwrap(), 60);
        assert_eq!(parse_custom_interval_secs("900").unwrap(), 900);

        let payload = automation_create_payload(&data, true);
        assert_eq!(payload["name"], "Daily summary");
        assert_eq!(payload["prompt"], "Summarize notes");
        assert_eq!(payload["directory"], "C:\\workspace");
        assert_eq!(payload["interval_secs"], 60);
        assert_eq!(payload["enabled"], true);

        assert_eq!(encode_automation_path_segment("auto_1"), "auto_1");
        assert_eq!(encode_automation_path_segment("a/b c"), "a%2Fb%20c");
    }
}
