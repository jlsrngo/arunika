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
}
