use crate::engine_api::api::TextSearchMatch;
use gpui_kit::SharedString;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentMatchLine {
    pub line_number: usize,
    pub text: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentMatchGroup {
    pub file_path: String,
    pub file_name: SharedString,
    pub lines: Vec<ContentMatchLine>,
}

#[derive(Debug, Clone)]
pub enum SearchFlatRow {
    FileHeader {
        file_path: String,
        file_name: SharedString,
        count: usize,
        collapsed: bool,
    },
    MatchLine {
        file_path: String,
        file_name: SharedString,
        line_number: usize,
        text: SharedString,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickOpenEntry {
    pub name: SharedString,
    pub path: String,
    pub dir_path: SharedString,
    pub is_recent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionQuickEntry {
    pub id: String,
    pub title: SharedString,
    pub preview: SharedString,
    pub folder: SharedString,
    pub updated_ms: u64,
    pub message_count: usize,
}

pub fn group_text_matches(matches: &[TextSearchMatch]) -> Vec<ContentMatchGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut by_file: HashMap<String, ContentMatchGroup> = HashMap::new();

    for m in matches {
        let norm_path = m.path.replace('\\', "/");
        if norm_path.is_empty() {
            continue;
        }
        let file_name: SharedString = norm_path
            .rsplit('/')
            .next()
            .unwrap_or(&norm_path)
            .to_string()
            .into();
        let entry = by_file.entry(norm_path.clone()).or_insert_with(|| {
            order.push(norm_path.clone());
            ContentMatchGroup {
                file_path: norm_path,
                file_name,
                lines: Vec::new(),
            }
        });
        entry.lines.push(ContentMatchLine {
            line_number: m.line_number,
            text: m.line_text.trim().to_string().into(),
        });
    }

    order
        .into_iter()
        .filter_map(|p| by_file.remove(&p))
        .collect()
}

pub fn flatten_search_rows(
    groups: &[ContentMatchGroup],
    collapsed_files: &HashSet<String>,
) -> Vec<SearchFlatRow> {
    let mut rows = Vec::new();
    for g in groups {
        let collapsed = collapsed_files.contains(&g.file_path);
        rows.push(SearchFlatRow::FileHeader {
            file_path: g.file_path.clone(),
            file_name: g.file_name.clone(),
            count: g.lines.len(),
            collapsed,
        });
        if !collapsed {
            for line in &g.lines {
                rows.push(SearchFlatRow::MatchLine {
                    file_path: g.file_path.clone(),
                    file_name: g.file_name.clone(),
                    line_number: line.line_number,
                    text: line.text.clone(),
                });
            }
        }
    }
    rows
}

pub fn filter_quick_open_entries(
    query: &str,
    recent_paths: &[String],
    indexed_files: &[String],
    limit: usize,
) -> Vec<QuickOpenEntry> {
    let raw_search = query.trim().to_lowercase();
    let mut seen: HashSet<String> = HashSet::new();
    let mut entries: Vec<QuickOpenEntry> = Vec::new();

    for p in recent_paths {
        let norm = p.replace('\\', "/");
        if norm.is_empty() || !seen.insert(norm.to_lowercase()) {
            continue;
        }
        entries.push(build_quick_entry(norm, true));
    }

    for p in indexed_files {
        let norm = p.replace('\\', "/");
        if norm.is_empty() || !seen.insert(norm.to_lowercase()) {
            continue;
        }
        entries.push(build_quick_entry(norm, false));
    }

    if !raw_search.is_empty() {
        entries.retain(|e| {
            e.name.to_lowercase().contains(&raw_search)
                || e.dir_path.to_lowercase().contains(&raw_search)
                || e.path.to_lowercase().contains(&raw_search)
        });
        entries.sort_by(|a, b| {
            let a_starts = if a.name.to_lowercase().starts_with(&raw_search) {
                0
            } else {
                1
            };
            let b_starts = if b.name.to_lowercase().starts_with(&raw_search) {
                0
            } else {
                1
            };
            a_starts
                .cmp(&b_starts)
                .then_with(|| b.is_recent.cmp(&a.is_recent))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    entries.truncate(limit);
    entries
}

fn build_quick_entry(norm_path: String, is_recent: bool) -> QuickOpenEntry {
    let (dir, name) = match norm_path.rsplit_once('/') {
        Some((d, n)) => (d.to_string(), n.to_string()),
        None => (String::new(), norm_path.clone()),
    };
    QuickOpenEntry {
        name: name.into(),
        path: norm_path,
        dir_path: dir.into(),
        is_recent,
    }
}

pub fn filter_session_entries(query: &str, sessions: &[Value]) -> Vec<SessionQuickEntry> {
    let q = query.trim().to_lowercase();
    let mut entries: Vec<SessionQuickEntry> = sessions
        .iter()
        .filter_map(|s| {
            let id = s.get("id")?.as_str()?.to_string();
            let title = s
                .get("title")
                .and_then(|v| v.as_str())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or("New Conversation")
                .to_string();
            let preview = s
                .get("lastMessagePreview")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let directory = s
                .pointer("/location/directory")
                .or_else(|| s.get("directory"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let folder = std::path::Path::new(directory)
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|f| !f.is_empty())
                .unwrap_or("")
                .to_string();
            let updated_ms = s
                .pointer("/time/updated")
                .or_else(|| s.pointer("/time/created"))
                .and_then(|n| n.as_u64())
                .unwrap_or(0);
            let message_count = s
                .get("messageCount")
                .or_else(|| s.get("messagesCount"))
                .and_then(|n| n.as_u64())
                .map(|n| n as usize)
                .unwrap_or(0);
            if !q.is_empty()
                && !title.to_lowercase().contains(&q)
                && !preview.to_lowercase().contains(&q)
                && !folder.to_lowercase().contains(&q)
                && !directory.to_lowercase().contains(&q)
            {
                return None;
            }
            Some(SessionQuickEntry {
                id,
                title: title.into(),
                preview: preview.into(),
                folder: folder.into(),
                updated_ms,
                message_count,
            })
        })
        .collect();
    entries.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
    entries
}
