use serde_json::{json, Value};
use std::path::PathBuf;

use super::resolve_isolated_path;
use arunika_contracts::ToolHost;

#[derive(Debug, Clone)]
enum PatchHunk {
    Add {
        path: String,
        contents: String,
    },
    Delete {
        path: String,
    },
    Update {
        path: String,
        move_path: Option<String>,
        chunks: Vec<UpdateChunk>,
    },
}

#[derive(Debug, Clone)]
struct UpdateChunk {
    context: Option<String>,
    old_lines: Vec<String>,
    new_lines: Vec<String>,
    is_end_of_file: bool,
}

pub fn apply_patch_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "apply_patch",
            "description": include_str!("prompt/apply_patch.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "patchText": {
                        "type": "string",
                        "description": "The full patch text that describes all changes to be made"
                    }
                },
                "required": ["patchText"]
            }
        }
    })
}

fn parse_patch(patch_text: &str) -> Result<Vec<PatchHunk>, String> {
    let normalized = patch_text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();

    let begin_idx = lines
        .iter()
        .position(|l| l.trim() == "*** Begin Patch")
        .ok_or_else(|| "Missing '*** Begin Patch' header".to_string())?;
    let end_idx = lines
        .iter()
        .rposition(|l| l.trim() == "*** End Patch")
        .ok_or_else(|| "Missing '*** End Patch' footer".to_string())?;
    if end_idx <= begin_idx {
        return Err("Invalid patch envelope".to_string());
    }

    let body = &lines[begin_idx + 1..end_idx];
    let mut hunks = Vec::new();
    let mut i = 0usize;

    while i < body.len() {
        let line = body[i].trim_end();
        if line.is_empty() {
            i += 1;
            continue;
        }

        if let Some(path) = line.strip_prefix("*** Add File:") {
            let path = path.trim().to_string();
            i += 1;
            let mut contents = Vec::new();
            while i < body.len() && !body[i].starts_with("*** ") {
                let l = body[i];
                if let Some(rest) = l.strip_prefix('+') {
                    contents.push(rest.to_string());
                } else {
                    return Err(format!("Add File '{}' line must start with '+': {}", path, l));
                }
                i += 1;
            }
            let mut joined = contents.join("\n");
            if !joined.is_empty() {
                joined.push('\n');
            }
            hunks.push(PatchHunk::Add {
                path,
                contents: joined,
            });
        } else if let Some(path) = line.strip_prefix("*** Delete File:") {
            hunks.push(PatchHunk::Delete {
                path: path.trim().to_string(),
            });
            i += 1;
        } else if let Some(path) = line.strip_prefix("*** Update File:") {
            let path = path.trim().to_string();
            i += 1;
            let mut move_path = None;
            if i < body.len() {
                if let Some(mp) = body[i].trim_end().strip_prefix("*** Move to:") {
                    move_path = Some(mp.trim().to_string());
                    i += 1;
                }
            }
            let mut chunks = Vec::new();
            while i < body.len() && !body[i].starts_with("*** ") {
                if body[i].starts_with("@@") {
                    let ctx = body[i].trim_start_matches("@@").trim();
                    let context = if ctx.is_empty() {
                        None
                    } else {
                        Some(ctx.to_string())
                    };
                    i += 1;
                    let mut old_lines = Vec::new();
                    let mut new_lines = Vec::new();
                    let mut is_eof = false;
                    while i < body.len()
                        && !body[i].starts_with("@@")
                        && !body[i].starts_with("*** ")
                    {
                        let l = body[i];
                        if l.trim() == "*** End of File" {
                            is_eof = true;
                            i += 1;
                            break;
                        } else if let Some(rest) = l.strip_prefix(' ') {
                            old_lines.push(rest.to_string());
                            new_lines.push(rest.to_string());
                        } else if let Some(rest) = l.strip_prefix('-') {
                            old_lines.push(rest.to_string());
                        } else if let Some(rest) = l.strip_prefix('+') {
                            new_lines.push(rest.to_string());
                        } else if l.is_empty() {
                            old_lines.push(String::new());
                            new_lines.push(String::new());
                        } else {
                            return Err(format!("Invalid update line in '{}': {}", path, l));
                        }
                        i += 1;
                    }
                    chunks.push(UpdateChunk {
                        context,
                        old_lines,
                        new_lines,
                        is_end_of_file: is_eof,
                    });
                } else if body[i].trim().is_empty() {
                    i += 1;
                } else {
                    return Err(format!("Expected '@@' chunk header in '{}', got: {}", path, body[i]));
                }
            }
            hunks.push(PatchHunk::Update {
                path,
                move_path,
                chunks,
            });
        } else {
            return Err(format!("Unexpected patch header: {}", line));
        }
    }

    Ok(hunks)
}

fn find_subslice(haystack: &[&str], needle: &[String], start: usize, eof: bool) -> Option<usize> {
    if needle.is_empty() {
        return Some(if eof { haystack.len() } else { start.min(haystack.len()) });
    }
    if needle.len() > haystack.len() {
        return None;
    }
    if eof {
        let idx = haystack.len() - needle.len();
        if haystack[idx..]
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| *a == b.as_str())
        {
            return Some(idx);
        }
    }
    for pos in start..=haystack.len() - needle.len() {
        if haystack[pos..pos + needle.len()]
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| *a == b.as_str())
        {
            return Some(pos);
        }
    }
    for pos in start..=haystack.len() - needle.len() {
        if haystack[pos..pos + needle.len()]
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| a.trim() == b.trim())
        {
            return Some(pos);
        }
    }
    None
}

fn apply_update_chunks(old_content: &str, chunks: &[UpdateChunk]) -> Result<String, String> {
    let uses_crlf = old_content.contains("\r\n");
    let normalized = old_content.replace("\r\n", "\n");
    let had_trailing_nl = normalized.ends_with('\n');
    let mut lines: Vec<String> = normalized.lines().map(|s| s.to_string()).collect();
    let mut cursor = 0usize;

    for chunk in chunks {
        let mut search_from = cursor;
        if let Some(ref ctx) = chunk.context {
            if let Some(ctx_pos) = lines[cursor..]
                .iter()
                .position(|l| l.trim() == ctx.trim() || l.contains(ctx.as_str()))
            {
                search_from = cursor + ctx_pos;
            }
        }
        let line_refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        let match_pos = find_subslice(&line_refs, &chunk.old_lines, search_from, chunk.is_end_of_file)
            .or_else(|| find_subslice(&line_refs, &chunk.old_lines, 0, chunk.is_end_of_file))
            .ok_or_else(|| {
                format!(
                    "Failed to locate patch context: {}",
                    chunk.old_lines.first().map(|s| s.as_str()).unwrap_or("")
                )
            })?;

        let end_pos = match_pos + chunk.old_lines.len();
        lines.splice(match_pos..end_pos, chunk.new_lines.iter().cloned());
        cursor = match_pos + chunk.new_lines.len();
    }

    let mut out = lines.join("\n");
    if had_trailing_nl && !out.ends_with('\n') {
        out.push('\n');
    }
    if uses_crlf {
        out = out.replace('\n', "\r\n");
    }
    Ok(out)
}

enum PreparedChange {
    Write {
        rel_path: String,
        abs_path: PathBuf,
        old_content: String,
        new_content: String,
        remove_old: Option<PathBuf>,
    },
    Delete {
        rel_path: String,
        abs_path: PathBuf,
        old_content: String,
    },
}

pub async fn execute_apply_patch(
    host: &dyn ToolHost,
    session_id: &str,
    workspace_dir: &str,
    arguments: &Value,
) -> Value {
    let patch_text = arguments
        .get("patchText")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if patch_text.trim().is_empty() {
        return json!({ "error": "patchText is required" });
    }

    let hunks = match parse_patch(patch_text) {
        Ok(h) => h,
        Err(e) => return json!({ "error": format!("apply_patch verification failed: {}", e) }),
    };
    if hunks.is_empty() {
        return json!({ "error": "patch rejected: empty patch" });
    }

    let mut prepared = Vec::new();
    let mut perm_patterns = Vec::new();

    for hunk in &hunks {
        match hunk {
            PatchHunk::Add { path, contents } => {
                if crate::governance::is_document_locked(workspace_dir, path) {
                    return json!({ "error": format!("Document Governance Lock: '{}' is FINAL_LOCKED", path) });
                }
                let abs = match resolve_isolated_path(workspace_dir, path) {
                    Ok(p) => p,
                    Err(e) => return json!({ "error": e }),
                };
                perm_patterns.push(path.clone());
                prepared.push(PreparedChange::Write {
                    rel_path: path.clone(),
                    abs_path: abs,
                    old_content: String::new(),
                    new_content: contents.clone(),
                    remove_old: None,
                });
            }
            PatchHunk::Delete { path } => {
                if crate::governance::is_document_locked(workspace_dir, path) {
                    return json!({ "error": format!("Document Governance Lock: '{}' is FINAL_LOCKED", path) });
                }
                let abs = match resolve_isolated_path(workspace_dir, path) {
                    Ok(p) => p,
                    Err(e) => return json!({ "error": e }),
                };
                let old_content = match std::fs::read_to_string(&abs) {
                    Ok(c) => c,
                    Err(e) => return json!({ "error": format!("apply_patch verification failed: Failed to read file to delete '{}': {}", path, e) }),
                };
                perm_patterns.push(path.clone());
                prepared.push(PreparedChange::Delete {
                    rel_path: path.clone(),
                    abs_path: abs,
                    old_content,
                });
            }
            PatchHunk::Update {
                path,
                move_path,
                chunks,
            } => {
                if crate::governance::is_document_locked(workspace_dir, path) {
                    return json!({ "error": format!("Document Governance Lock: '{}' is FINAL_LOCKED", path) });
                }
                let abs = match resolve_isolated_path(workspace_dir, path) {
                    Ok(p) => p,
                    Err(e) => return json!({ "error": e }),
                };
                let old_content = match std::fs::read_to_string(&abs) {
                    Ok(c) => c,
                    Err(e) => return json!({ "error": format!("apply_patch verification failed: Failed to read file to update '{}': {}", path, e) }),
                };
                let new_content = match apply_update_chunks(&old_content, chunks) {
                    Ok(c) => c,
                    Err(e) => return json!({ "error": format!("apply_patch verification failed in '{}': {}", path, e) }),
                };
                if let Some(mp) = move_path {
                    let target_abs = match resolve_isolated_path(workspace_dir, mp) {
                        Ok(p) => p,
                        Err(e) => return json!({ "error": e }),
                    };
                    perm_patterns.push(mp.clone());
                    prepared.push(PreparedChange::Write {
                        rel_path: mp.clone(),
                        abs_path: target_abs,
                        old_content,
                        new_content,
                        remove_old: Some(abs),
                    });
                } else {
                    perm_patterns.push(path.clone());
                    prepared.push(PreparedChange::Write {
                        rel_path: path.clone(),
                        abs_path: abs,
                        old_content,
                        new_content,
                        remove_old: None,
                    });
                }
            }
        }
    }

    if let Err(e) = host
        .ask_permission(
            session_id,
            "edit",
            perm_patterns.clone(),
            json!({ "files": perm_patterns }),
            workspace_dir,
        )
        .await
    {
        return json!({ "error": format!("Permission denied: {}", e) });
    }

    let mut summary = Vec::new();
    let mut touched_files: Vec<(String, PathBuf)> = Vec::new();
    for change in prepared {
        match change {
            PreparedChange::Write {
                rel_path,
                abs_path,
                old_content,
                new_content,
                remove_old,
            } => {
                if let Some(parent) = abs_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                host.capture_baseline_before_write(workspace_dir, &rel_path);
                host.record_document_change(workspace_dir, &rel_path, &old_content, &new_content);
                if let Err(e) = std::fs::write(&abs_path, &new_content) {
                    return json!({ "error": format!("Failed to write '{}': {}", rel_path, e) });
                }
                if let Some(old_p) = remove_old {
                    let _ = std::fs::remove_file(old_p);
                    summary.push(format!("M {}", rel_path));
                } else if old_content.is_empty() {
                    summary.push(format!("A {}", rel_path));
                } else {
                    summary.push(format!("M {}", rel_path));
                }
                touched_files.push((rel_path.clone(), abs_path));
                host.event_sink().emit(
                    workspace_dir,
                    "file.edited",
                    json!({
                        "file": rel_path,
                        "sessionID": session_id,
                        "before": old_content,
                        "after": new_content
                    }),
                );
            }
            PreparedChange::Delete {
                rel_path,
                abs_path,
                old_content,
            } => {
                host.capture_baseline_before_write(workspace_dir, &rel_path);
                host.record_document_change(workspace_dir, &rel_path, &old_content, "");
                if let Err(e) = std::fs::remove_file(&abs_path) {
                    return json!({ "error": format!("Failed to delete '{}': {}", rel_path, e) });
                }
                summary.push(format!("D {}", rel_path));
                host.event_sink().emit(
                    workspace_dir,
                    "file.edited",
                    json!({
                        "file": rel_path,
                        "sessionID": session_id,
                        "before": old_content,
                        "after": ""
                    }),
                );
            }
        }
    }

    let mut output = format!("Success. Updated the following files:\n{}", summary.join("\n"));
    let ws_owned = workspace_dir.to_string();
    let diag_blocks = tokio::task::spawn_blocking(move || {
        let mut blocks = Vec::new();
        for (rel_path, abs_path) in touched_files {
            let _ = crate::format::format_file(&ws_owned, &abs_path.to_string_lossy());
            let diags = crate::lsp::collect_file_diagnostics(&ws_owned, &abs_path);
            if let Some(block) = crate::lsp::format_diagnostics_report(&rel_path, &diags) {
                blocks.push(block);
            }
        }
        blocks
    })
    .await
    .unwrap_or_default();

    if !diag_blocks.is_empty() {
        output.push_str("\n\nLSP errors detected, please fix:\n");
        output.push_str(&diag_blocks.join("\n\n"));
    }

    json!({
        "title": summary.join(", "),
        "output": output
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_and_apply_patch_chunks() {
        let patch = "*** Begin Patch\n*** Add File: hello.txt\n+line1\n+line2\n*** Update File: app.rs\n@@ fn main\n fn main() {\n-    old();\n+    new();\n }\n*** Delete File: old.txt\n*** End Patch";
        let hunks = parse_patch(patch).unwrap();
        assert_eq!(hunks.len(), 3);
        if let PatchHunk::Update { chunks, .. } = &hunks[1] {
            let updated = apply_update_chunks("fn main() {\n    old();\n}\n", chunks).unwrap();
            assert_eq!(updated, "fn main() {\n    new();\n}\n");
        } else {
            panic!("expected update hunk");
        }
    }
}
