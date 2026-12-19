use gpui_kit::SharedString;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub ext: String,
    pub children: Vec<ExplorerNode>,
}

#[derive(Debug, Clone)]
pub struct FlatTreeRow {
    pub path: String,
    pub name: SharedString,
    pub ext: SharedString,
    pub is_dir: bool,
    pub is_expanded: bool,
    pub depth: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentCanvasItem {
    pub id: String,
    pub title: String,
    pub content: String,
    pub time_str: String,
}

pub fn parse_tree_nodes(raw_nodes: &[Value]) -> Vec<ExplorerNode> {
    raw_nodes
        .iter()
        .filter_map(|v| {
            let name = v.get("name")?.as_str()?.to_string();
            let path = v.get("path")?.as_str()?.to_string();
            let is_dir = v.get("type").and_then(|t| t.as_str()) == Some("directory");
            let ext = v
                .get("ext")
                .and_then(|e| e.as_str())
                .unwrap_or("")
                .to_string();
            let children = v
                .get("children")
                .and_then(|c| c.as_array())
                .map(|arr| parse_tree_nodes(arr))
                .unwrap_or_default();
            Some(ExplorerNode {
                name,
                path,
                is_dir,
                ext,
                children,
            })
        })
        .collect()
}

pub fn flatten_visible_rows(
    nodes: &[ExplorerNode],
    expanded_dirs: &HashSet<String>,
) -> Vec<FlatTreeRow> {
    fn walk(
        list: &[ExplorerNode],
        depth: usize,
        expanded_dirs: &HashSet<String>,
        out: &mut Vec<FlatTreeRow>,
    ) {
        for node in list {
            let is_expanded = node.is_dir && expanded_dirs.contains(&node.path);
            out.push(FlatTreeRow {
                path: node.path.clone(),
                name: node.name.clone().into(),
                ext: node.ext.clone().into(),
                is_dir: node.is_dir,
                is_expanded,
                depth,
            });
            if is_expanded && !node.children.is_empty() {
                walk(&node.children, depth + 1, expanded_dirs, out);
            }
        }
    }

    let mut out = Vec::with_capacity(nodes.len());
    walk(nodes, 0, expanded_dirs, &mut out);
    out
}

pub fn parse_recent_canvases(raw: &[Value]) -> Vec<RecentCanvasItem> {
    raw.iter()
        .take(5)
        .filter_map(|v| {
            let id = v.get("id")?.as_str()?.to_string();
            let title = v
                .get("title")
                .and_then(|t| t.as_str())
                .unwrap_or("Canvas")
                .to_string();
            let content = v
                .get("content")
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .to_string();
            let time_str = v
                .get("timeStr")
                .and_then(|t| t.as_str())
                .unwrap_or("open")
                .to_string();
            Some(RecentCanvasItem {
                id,
                title,
                content,
                time_str,
            })
        })
        .collect()
}

pub fn format_canvas_title(title: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return "Document Canvas".to_string();
    }
    let without_headings = trimmed.trim_start_matches('#').trim_start();
    let cleaned: String = without_headings
        .chars()
        .filter(|c| !matches!(c, '`' | '*' | '|' | '_') && !is_emoji(*c))
        .collect();
    let clean = cleaned.trim();
    if clean.is_empty() {
        return "Document Canvas".to_string();
    }
    if clean == clean.to_uppercase() && clean.len() > 2 {
        return clean
            .to_lowercase()
            .split_whitespace()
            .map(|w| {
                let mut chars = w.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    clean.to_string()
}

fn is_emoji(ch: char) -> bool {
    let cp = ch as u32;
    (0x1F300..=0x1FAD6).contains(&cp)
        || (0x1F900..=0x1F9FF).contains(&cp)
        || (0x2600..=0x26FF).contains(&cp)
        || (0x2700..=0x27BF).contains(&cp)
}
