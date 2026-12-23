use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistorySessionItem {
    pub id: String,
    pub title: String,
    pub directory: String,
    pub updated_ms: u64,
    pub message_count: usize,
    pub group_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryFilterTab {
    #[default]
    All,
    Active,
    Empty,
}

impl HistoryFilterTab {
    pub fn label(self) -> String {
        match self {
            HistoryFilterTab::All => rust_i18n::t!("history.filter_all").to_string(),
            HistoryFilterTab::Active => rust_i18n::t!("history.filter_active").to_string(),
            HistoryFilterTab::Empty => rust_i18n::t!("history.filter_empty").to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryDateFilter {
    #[default]
    All,
    Today,
    Yesterday,
    EarlierThisWeek,
    EarlierThisMonth,
    Older,
}

impl HistoryDateFilter {
    pub const ALL_OPTIONS: [HistoryDateFilter; 6] = [
        HistoryDateFilter::All,
        HistoryDateFilter::Today,
        HistoryDateFilter::Yesterday,
        HistoryDateFilter::EarlierThisWeek,
        HistoryDateFilter::EarlierThisMonth,
        HistoryDateFilter::Older,
    ];

    pub fn label(self) -> String {
        match self {
            HistoryDateFilter::All => rust_i18n::t!("history.date_all").to_string(),
            HistoryDateFilter::Today => rust_i18n::t!("history.date_today").to_string(),
            HistoryDateFilter::Yesterday => rust_i18n::t!("history.date_yesterday").to_string(),
            HistoryDateFilter::EarlierThisWeek => {
                rust_i18n::t!("history.date_this_week").to_string()
            }
            HistoryDateFilter::EarlierThisMonth => {
                rust_i18n::t!("history.date_this_month").to_string()
            }
            HistoryDateFilter::Older => rust_i18n::t!("history.date_older").to_string(),
        }
    }
}

pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn civil_year_month(days: i64) -> (i64, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32)
}

pub fn classify_date_bucket(updated_ms: u64, now_ms: u64) -> HistoryDateFilter {
    const MS_PER_DAY: u64 = 86_400_000;
    let item_day = (updated_ms / MS_PER_DAY) as i64;
    let today_day = (now_ms / MS_PER_DAY) as i64;
    if item_day >= today_day {
        return HistoryDateFilter::Today;
    }
    if item_day + 1 == today_day {
        return HistoryDateFilter::Yesterday;
    }
    let weekday_mon0 = (today_day + 3).rem_euclid(7);
    let week_start = today_day - weekday_mon0;
    if item_day >= week_start {
        return HistoryDateFilter::EarlierThisWeek;
    }
    if civil_year_month(item_day) == civil_year_month(today_day) {
        return HistoryDateFilter::EarlierThisMonth;
    }
    HistoryDateFilter::Older
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryFlatRow {
    GroupHeader {
        label: String,
        count: usize,
        collapsed: bool,
    },
    Session(HistorySessionItem),
}

pub fn parse_history_sessions(values: &[Value]) -> Vec<HistorySessionItem> {
    let mut items: Vec<HistorySessionItem> = values
        .iter()
        .filter_map(|v| {
            let id = v.get("id").and_then(|s| s.as_str())?.to_string();
            let title = v
                .get("title")
                .and_then(|s| s.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("Untitled Session")
                .to_string();
            let directory = v
                .get("directory")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let updated_ms = v
                .pointer("/time/updated")
                .or_else(|| v.pointer("/time/created"))
                .and_then(|n| n.as_u64())
                .unwrap_or(0);
            let message_count = v
                .get("messageCount")
                .or_else(|| v.get("messagesCount"))
                .and_then(|n| n.as_u64())
                .map(|n| n as usize)
                .unwrap_or_else(|| {
                    if title == "Untitled Session" || title.starts_with("New Chat") {
                        0
                    } else {
                        1
                    }
                });
            let group_label = std::path::Path::new(&directory)
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Global Workspace")
                .to_string();
            Some(HistorySessionItem {
                id,
                title,
                directory,
                updated_ms,
                message_count,
                group_label,
            })
        })
        .collect();
    items.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
    items
}

pub fn filter_and_group_sessions(
    sessions: &[HistorySessionItem],
    query: &str,
    tab: HistoryFilterTab,
    collapsed: &HashSet<String>,
) -> Vec<HistoryFlatRow> {
    filter_and_group_sessions_with_date(
        sessions,
        query,
        tab,
        HistoryDateFilter::All,
        now_unix_ms(),
        collapsed,
    )
}

pub fn filter_and_group_sessions_with_date(
    sessions: &[HistorySessionItem],
    query: &str,
    tab: HistoryFilterTab,
    date_filter: HistoryDateFilter,
    now_ms: u64,
    collapsed: &HashSet<String>,
) -> Vec<HistoryFlatRow> {
    let q = query.trim().to_lowercase();
    let mut grouped: BTreeMap<String, Vec<HistorySessionItem>> = BTreeMap::new();
    for s in sessions {
        let tab_ok = match tab {
            HistoryFilterTab::All => true,
            HistoryFilterTab::Active => s.message_count > 0,
            HistoryFilterTab::Empty => s.message_count == 0,
        };
        if !tab_ok {
            continue;
        }
        if date_filter != HistoryDateFilter::All
            && classify_date_bucket(s.updated_ms, now_ms) != date_filter
        {
            continue;
        }
        if !q.is_empty()
            && !s.title.to_lowercase().contains(&q)
            && !s.directory.to_lowercase().contains(&q)
            && !s.id.to_lowercase().contains(&q)
        {
            continue;
        }
        grouped.entry(s.group_label.clone()).or_default().push(s.clone());
    }

    let mut rows = Vec::new();
    for (label, list) in grouped {
        let is_collapsed = collapsed.contains(&label);
        rows.push(HistoryFlatRow::GroupHeader {
            label,
            count: list.len(),
            collapsed: is_collapsed,
        });
        if !is_collapsed {
            for item in list {
                rows.push(HistoryFlatRow::Session(item));
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn history_grouping_and_filters_behave_accurately() {
        let raw = vec![
            json!({
                "id": "s1",
                "title": "Reconcile March Bank",
                "directory": "E:\\ARUNAKI",
                "messageCount": 4,
                "time": { "updated": 200 }
            }),
            json!({
                "id": "s2",
                "title": "New Chat",
                "directory": "E:\\ARUNAKI",
                "messageCount": 0,
                "time": { "updated": 100 }
            }),
        ];
        let parsed = parse_history_sessions(&raw);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "s1");

        let collapsed = HashSet::new();
        let active_rows =
            filter_and_group_sessions(&parsed, "", HistoryFilterTab::Active, &collapsed);
        assert_eq!(active_rows.len(), 2);

        let empty_rows =
            filter_and_group_sessions(&parsed, "", HistoryFilterTab::Empty, &collapsed);
        assert_eq!(empty_rows.len(), 2);
    }

    #[test]
    fn history_date_buckets_match_windows_explorer_groups() {
        const MS_PER_DAY: u64 = 86_400_000;
        let now_ms = 20_810 * MS_PER_DAY + 3_600_000;
        assert_eq!(
            classify_date_bucket(now_ms, now_ms),
            HistoryDateFilter::Today
        );
        assert_eq!(
            classify_date_bucket(now_ms - MS_PER_DAY, now_ms),
            HistoryDateFilter::Yesterday
        );
        assert_eq!(
            classify_date_bucket(now_ms - 2 * MS_PER_DAY, now_ms),
            HistoryDateFilter::EarlierThisWeek
        );
        assert_eq!(
            classify_date_bucket(now_ms - 10 * MS_PER_DAY, now_ms),
            HistoryDateFilter::EarlierThisMonth
        );
        assert_eq!(
            classify_date_bucket(now_ms - 40 * MS_PER_DAY, now_ms),
            HistoryDateFilter::Older
        );
    }
}
