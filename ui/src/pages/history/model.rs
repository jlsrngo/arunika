use serde_json::Value;
use std::collections::HashSet;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryDateGroup {
    Today,
    Yesterday,
    EarlierThisWeek,
    LastWeek,
    LastMonth,
    ALongTimeAgo,
}

impl HistoryDateGroup {
    pub const ORDER: [HistoryDateGroup; 6] = [
        HistoryDateGroup::Today,
        HistoryDateGroup::Yesterday,
        HistoryDateGroup::EarlierThisWeek,
        HistoryDateGroup::LastWeek,
        HistoryDateGroup::LastMonth,
        HistoryDateGroup::ALongTimeAgo,
    ];

    pub fn label(self) -> String {
        match self {
            HistoryDateGroup::Today => rust_i18n::t!("history.date_today").to_string(),
            HistoryDateGroup::Yesterday => rust_i18n::t!("history.date_yesterday").to_string(),
            HistoryDateGroup::EarlierThisWeek => {
                rust_i18n::t!("history.date_this_week").to_string()
            }
            HistoryDateGroup::LastWeek => rust_i18n::t!("history.date_last_week").to_string(),
            HistoryDateGroup::LastMonth => rust_i18n::t!("history.date_last_month").to_string(),
            HistoryDateGroup::ALongTimeAgo => rust_i18n::t!("history.date_long_ago").to_string(),
        }
    }

    pub fn index(self) -> usize {
        match self {
            HistoryDateGroup::Today => 0,
            HistoryDateGroup::Yesterday => 1,
            HistoryDateGroup::EarlierThisWeek => 2,
            HistoryDateGroup::LastWeek => 3,
            HistoryDateGroup::LastMonth => 4,
            HistoryDateGroup::ALongTimeAgo => 5,
        }
    }
}

pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn classify_date_group(updated_ms: u64, now_ms: u64) -> HistoryDateGroup {
    const MS_PER_DAY: u64 = 86_400_000;
    let today_start = (now_ms / MS_PER_DAY) * MS_PER_DAY;
    let yesterday_start = today_start.saturating_sub(MS_PER_DAY);
    let earlier_this_week_start = today_start.saturating_sub(6 * MS_PER_DAY);
    let last_week_start = today_start.saturating_sub(13 * MS_PER_DAY);
    let last_month_start = today_start.saturating_sub(30 * MS_PER_DAY);

    if updated_ms == 0 {
        HistoryDateGroup::ALongTimeAgo
    } else if updated_ms >= today_start {
        HistoryDateGroup::Today
    } else if updated_ms >= yesterday_start {
        HistoryDateGroup::Yesterday
    } else if updated_ms >= earlier_this_week_start {
        HistoryDateGroup::EarlierThisWeek
    } else if updated_ms >= last_week_start {
        HistoryDateGroup::LastWeek
    } else if updated_ms >= last_month_start {
        HistoryDateGroup::LastMonth
    } else {
        HistoryDateGroup::ALongTimeAgo
    }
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
    filter_and_group_sessions_at(sessions, query, tab, now_unix_ms(), collapsed)
}

pub fn filter_and_group_sessions_at(
    sessions: &[HistorySessionItem],
    query: &str,
    tab: HistoryFilterTab,
    now_ms: u64,
    collapsed: &HashSet<String>,
) -> Vec<HistoryFlatRow> {
    let q = query.trim().to_lowercase();
    let mut filtered: Vec<&HistorySessionItem> = sessions
        .iter()
        .filter(|s| {
            let tab_ok = match tab {
                HistoryFilterTab::All => true,
                HistoryFilterTab::Active => s.message_count > 0,
                HistoryFilterTab::Empty => s.message_count == 0,
            };
            if !tab_ok {
                return false;
            }
            if !q.is_empty()
                && !s.title.to_lowercase().contains(&q)
                && !s.directory.to_lowercase().contains(&q)
                && !s.id.to_lowercase().contains(&q)
            {
                return false;
            }
            true
        })
        .collect();
    filtered.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));

    let mut buckets: [Vec<HistorySessionItem>; 6] = Default::default();
    for s in filtered {
        let group = classify_date_group(s.updated_ms, now_ms);
        buckets[group.index()].push(s.clone());
    }

    let mut rows = Vec::new();
    for group in HistoryDateGroup::ORDER {
        let list = &buckets[group.index()];
        if list.is_empty() {
            continue;
        }
        let label = group.label();
        let is_collapsed = collapsed.contains(&label);
        rows.push(HistoryFlatRow::GroupHeader {
            label,
            count: list.len(),
            collapsed: is_collapsed,
        });
        if !is_collapsed {
            for item in list {
                rows.push(HistoryFlatRow::Session(item.clone()));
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
    fn history_date_groups_match_aetheria_thresholds() {
        const MS_PER_DAY: u64 = 86_400_000;
        let now_ms = 20_810 * MS_PER_DAY + 3_600_000;
        let today_start = 20_810 * MS_PER_DAY;
        assert_eq!(classify_date_group(now_ms, now_ms), HistoryDateGroup::Today);
        assert_eq!(
            classify_date_group(today_start, now_ms),
            HistoryDateGroup::Today
        );
        assert_eq!(
            classify_date_group(today_start - MS_PER_DAY, now_ms),
            HistoryDateGroup::Yesterday
        );
        assert_eq!(
            classify_date_group(today_start - 6 * MS_PER_DAY, now_ms),
            HistoryDateGroup::EarlierThisWeek
        );
        assert_eq!(
            classify_date_group(today_start - 13 * MS_PER_DAY, now_ms),
            HistoryDateGroup::LastWeek
        );
        assert_eq!(
            classify_date_group(today_start - 30 * MS_PER_DAY, now_ms),
            HistoryDateGroup::LastMonth
        );
        assert_eq!(
            classify_date_group(today_start - 31 * MS_PER_DAY, now_ms),
            HistoryDateGroup::ALongTimeAgo
        );
        assert_eq!(
            classify_date_group(0, now_ms),
            HistoryDateGroup::ALongTimeAgo
        );
    }
}
