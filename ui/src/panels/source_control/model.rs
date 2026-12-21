use gpui_kit::SharedString;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeStatus {
    New,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiffTruncationMeta {
    pub truncated: bool,
    pub skipped_large: usize,
    pub skipped_over_cap: usize,
    pub scanned_files: usize,
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub reason: Option<String>,
}

pub fn format_truncation_banner(meta: &DiffTruncationMeta) -> Option<(String, String)> {
    if meta.reason.as_deref() == Some("git_timeout") {
        return Some((
            rust_i18n::t!("workspace.source_control.git_timeout_headline").to_string(),
            rust_i18n::t!("workspace.source_control.git_timeout_suggestion").to_string(),
        ));
    }
    if meta.truncated {
        let cap = if meta.max_files > 0 {
            meta.max_files
        } else {
            meta.scanned_files
        };
        let total_seen = meta.scanned_files.saturating_add(meta.skipped_over_cap);
        let limit_mb = (meta.max_file_bytes / (1024 * 1024)).max(1);
        let headline = if meta.skipped_over_cap > 0 && meta.skipped_large > 0 {
            rust_i18n::t!(
                "workspace.source_control.trunc_both",
                cap = cap,
                total = total_seen,
                large = meta.skipped_large,
                mb = limit_mb
            )
            .to_string()
        } else if meta.skipped_over_cap > 0 {
            rust_i18n::t!(
                "workspace.source_control.trunc_cap",
                cap = cap,
                total = total_seen,
                skipped = meta.skipped_over_cap
            )
            .to_string()
        } else {
            rust_i18n::t!(
                "workspace.source_control.trunc_large",
                large = meta.skipped_large,
                mb = limit_mb
            )
            .to_string()
        };
        let suggestion = rust_i18n::t!("workspace.source_control.trunc_suggestion").to_string();
        return Some((headline, suggestion));
    }
    if meta.reason.as_deref() == Some("baseline_initializing") {
        return Some((
            rust_i18n::t!("workspace.source_control.baseline_init_headline").to_string(),
            rust_i18n::t!("workspace.source_control.baseline_init_suggestion").to_string(),
        ));
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentChangeItem {
    pub file_path: String,
    pub file_name: SharedString,
    pub before_content: String,
    pub after_content: String,
    pub added_count: usize,
    pub deleted_count: usize,
    pub status: ChangeStatus,
    pub grid_diff: Option<Value>,
    pub is_unsaved: bool,
}

pub fn normalize_diff_path(path: &str) -> String {
    path.replace('\\', "/")
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_lowercase()
}

pub fn merge_disk_and_unsaved_changes(
    disk: &[DocumentChangeItem],
    unsaved: &[DocumentChangeItem],
) -> Vec<DocumentChangeItem> {
    let mut out = disk.to_vec();
    for draft in unsaved {
        let key = normalize_diff_path(&draft.file_path);
        if let Some(existing) = out
            .iter_mut()
            .find(|item| normalize_diff_path(&item.file_path) == key)
        {
            existing.after_content = draft.after_content.clone();
            let (added, deleted) = count_line_delta(&existing.before_content, &existing.after_content);
            existing.added_count = added;
            existing.deleted_count = deleted;
            existing.is_unsaved = true;
        } else {
            let mut item = draft.clone();
            item.is_unsaved = true;
            out.push(item);
        }
    }
    out
}

pub fn count_line_delta(before: &str, after: &str) -> (usize, usize) {
    let before_lines: Vec<&str> = if before.is_empty() {
        Vec::new()
    } else {
        before.lines().collect()
    };
    let after_lines: Vec<&str> = if after.is_empty() {
        Vec::new()
    } else {
        after.lines().collect()
    };

    if before_lines.is_empty() {
        return (after_lines.len(), 0);
    }
    if after_lines.is_empty() {
        return (0, before_lines.len());
    }

    let n = before_lines.len();
    let m = after_lines.len();
    if n.saturating_mul(m) > 250_000 {
        let added = after_lines.len().saturating_sub(before_lines.len());
        let deleted = before_lines.len().saturating_sub(after_lines.len());
        return (added.max(1), deleted);
    }

    let mut dp = vec![0usize; m + 1];
    for a in &before_lines {
        let mut prev = 0usize;
        for (j, b) in after_lines.iter().enumerate() {
            let cur = dp[j + 1];
            if a == b {
                dp[j + 1] = prev + 1;
            } else if dp[j] > dp[j + 1] {
                dp[j + 1] = dp[j];
            }
            prev = cur;
        }
    }
    let lcs = dp[m];
    (m - lcs, n - lcs)
}

pub fn parse_workspace_diffs(raw: &[Value]) -> Vec<DocumentChangeItem> {
    raw.iter()
        .filter_map(|v| {
            let file_path = v
                .get("path")
                .or_else(|| v.get("filePath"))
                .and_then(|x| x.as_str())?
                .to_string();
            let file_name = v
                .get("name")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    file_path
                        .replace('\\', "/")
                        .rsplit('/')
                        .next()
                        .unwrap_or(&file_path)
                        .to_string()
                });
            let before = v
                .get("before_content")
                .or_else(|| v.get("before"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let after = v
                .get("after_content")
                .or_else(|| v.get("after"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let status_str = v.get("status").and_then(|x| x.as_str()).unwrap_or("modified");
            let status = if status_str == "deleted" {
                ChangeStatus::Deleted
            } else if status_str == "new"
                || status_str == "added"
                || (before.trim().is_empty() && !after.trim().is_empty())
            {
                ChangeStatus::New
            } else {
                ChangeStatus::Modified
            };
            let (added_count, deleted_count) = count_line_delta(&before, &after);
            let grid_diff = v.get("grid_diff").cloned().filter(|g| g.is_object());
            Some(DocumentChangeItem {
                file_path,
                file_name: file_name.into(),
                before_content: before,
                after_content: after,
                added_count,
                deleted_count,
                status,
                grid_diff,
                is_unsaved: false,
            })
        })
        .collect()
}
