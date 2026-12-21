use crate::engine_api::diff::line_diff::{SideBySideDiffRow, compute_line_diff, compute_side_by_side_diff};
use gpui_kit::SharedString;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridDiffCell {
    pub cell_ref: String,
    pub col: usize,
    pub before: String,
    pub after: String,
    pub before_formula: String,
    pub after_formula: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridDiffRow {
    pub row: usize,
    pub cells: Vec<GridDiffCell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridDiffSheet {
    pub name: String,
    pub headers: Vec<String>,
    pub changed_count: usize,
    pub rows: Vec<GridDiffRow>,
}

pub fn parse_grid_diff_sheets(val: &Value) -> Vec<GridDiffSheet> {
    let Some(sheets) = val.get("sheets").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sh in sheets {
        let name = sh
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Sheet1")
            .to_string();
        let headers: Vec<String> = sh
            .get("headers")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let changed_count = sh
            .get("changed_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        let mut rows = Vec::new();
        if let Some(rarr) = sh.get("rows").and_then(|v| v.as_array()) {
            for r in rarr {
                let row_num = r.get("row").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let mut cells = Vec::new();
                if let Some(carr) = r.get("cells").and_then(|v| v.as_array()) {
                    for c in carr {
                        cells.push(GridDiffCell {
                            cell_ref: c.get("ref").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            col: c.get("col").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                            before: c.get("before").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            after: c.get("after").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            before_formula: c
                                .get("before_formula")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            after_formula: c
                                .get("after_formula")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            kind: c
                                .get("kind")
                                .and_then(|v| v.as_str())
                                .unwrap_or("unchanged")
                                .to_string(),
                        });
                    }
                }
                rows.push(GridDiffRow { row: row_num, cells });
            }
        }
        out.push(GridDiffSheet {
            name,
            headers,
            changed_count,
            rows,
        });
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    File,
    Canvas,
    Diff,
    Grid,
    Word,
    Deck,
    Pdf,
}

impl TabKind {
    pub fn app_badge(&self) -> Option<SharedString> {
        match self {
            Self::Grid => Some(rust_i18n::t!("workspace.center.badge_grid").to_string().into()),
            Self::Word => Some(rust_i18n::t!("workspace.center.badge_word").to_string().into()),
            Self::Deck => Some(rust_i18n::t!("workspace.center.badge_deck").to_string().into()),
            Self::Pdf => Some(rust_i18n::t!("workspace.center.badge_pdf").to_string().into()),
            Self::Diff => Some(rust_i18n::t!("workspace.center.badge_diff").to_string().into()),
            Self::Canvas => Some(rust_i18n::t!("workspace.center.badge_canvas").to_string().into()),
            Self::File => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CenterTabItem {
    pub id: String,
    pub kind: TabKind,
    pub title: SharedString,
    pub path: Option<String>,
    pub content: String,
    pub original_content: String,
    pub before_content: String,
    pub after_content: String,
    pub diff_rows: Vec<SideBySideDiffRow>,
    pub diff_added: usize,
    pub diff_deleted: usize,
    pub grid_diff: Option<Value>,
    pub dirty: bool,
    pub line_count: usize,
}

impl CenterTabItem {
    pub fn is_text_editor(&self) -> bool {
        matches!(self.kind, TabKind::File | TabKind::Canvas)
    }
}

pub fn classify_tab_kind(path_or_name: &str) -> TabKind {
    let ext = Path::new(path_or_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "xlsx" | "xls" | "xlsm" | "xlsb" | "csv" => TabKind::Grid,
        "docx" | "doc" => TabKind::Word,
        "pptx" | "ppt" => TabKind::Deck,
        "pdf" => TabKind::Pdf,
        _ => TabKind::File,
    }
}

pub fn build_split_diff_rows(before: &str, after: &str) -> (Vec<SideBySideDiffRow>, usize, usize) {
    let diff_lines = compute_line_diff(before, after);
    let rows = compute_side_by_side_diff(&diff_lines);
    let mut added = 0usize;
    let mut deleted = 0usize;
    for r in &rows {
        if r.left.kind == "deleted" {
            deleted += 1;
        }
        if r.right.kind == "added" {
            added += 1;
        }
    }
    (rows, added, deleted)
}

pub fn breadcrumb_segments(workspace_root: Option<&str>, path_or_title: &str) -> Vec<SharedString> {
    let norm_target = path_or_title.replace('\\', "/");
    let rel = if let Some(ws) = workspace_root {
        let norm_ws = ws.replace('\\', "/").trim_end_matches('/').to_string();
        let lower_ws = norm_ws.to_lowercase();
        let lower_t = norm_target.to_lowercase();
        if !norm_ws.is_empty() && lower_t.starts_with(&format!("{}/", lower_ws)) {
            norm_target[norm_ws.len() + 1..].to_string()
        } else {
            norm_target
        }
    } else {
        norm_target
    };
    rel.split('/')
        .filter(|s| !s.is_empty())
        .map(|s| SharedString::from(s.to_string()))
        .collect()
}
