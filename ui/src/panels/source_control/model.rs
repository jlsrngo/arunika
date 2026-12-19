use gpui_kit::SharedString;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeStatus {
    New,
    Modified,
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
            let is_new = status_str == "new"
                || status_str == "added"
                || (before.trim().is_empty() && !after.trim().is_empty());
            let (added_count, deleted_count) = count_line_delta(&before, &after);
            Some(DocumentChangeItem {
                file_path,
                file_name: file_name.into(),
                before_content: before,
                after_content: after,
                added_count,
                deleted_count,
                status: if is_new {
                    ChangeStatus::New
                } else {
                    ChangeStatus::Modified
                },
            })
        })
        .collect()
}
