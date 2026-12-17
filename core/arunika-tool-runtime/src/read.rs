use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;

use super::resolve_isolated_path;

const DEFAULT_READ_LIMIT: usize = 2000;
const MAX_LINE_LENGTH: usize = 2000;
const MAX_BYTES: usize = 50 * 1024;
const SAMPLE_BYTES: usize = 4096;

pub fn read_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "read",
            "description": include_str!("prompt/read.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "filePath": { "type": "string", "description": "Path to the file or directory inside the workspace." },
                    "offset": { "type": "number", "description": "Optional line offset to begin reading from (1-indexed)." },
                    "limit": { "type": "number", "description": "Optional maximum number of lines to read." }
                },
                "required": ["filePath"]
            }
        }
    })
}

fn is_binary_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if matches!(
        ext.as_str(),
        "zip" | "tar" | "gz" | "exe" | "dll" | "so" | "class" | "jar" | "war" | "7z"
            | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "bin" | "dat" | "obj" | "o" | "a" | "lib" | "wasm" | "pyc" | "pyo"
            | "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "bmp"
    ) {
        return true;
    }

    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; SAMPLE_BYTES];
    let Ok(n) = f.read(&mut buf) else {
        return false;
    };
    if n == 0 {
        return false;
    }
    let sample = &buf[..n];
    let mut non_printable = 0usize;
    for &b in sample {
        if b == 0 {
            return true;
        }
        if b < 9 || (b > 13 && b < 32) {
            non_printable += 1;
        }
    }
    (non_printable as f64 / n as f64) > 0.3
}

fn missing_file_suggestion(path: &Path) -> String {
    let full = path.to_string_lossy();
    let Some(parent) = path.parent() else {
        return format!("File not found: {}", full);
    };
    let base = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let Ok(rd) = std::fs::read_dir(parent) else {
        return format!("File not found: {}", full);
    };
    let mut suggestions: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if !base.is_empty() && (lower.contains(&base) || base.contains(&lower)) {
                Some(parent.join(name).to_string_lossy().to_string())
            } else {
                None
            }
        })
        .take(3)
        .collect();
    suggestions.sort();
    if suggestions.is_empty() {
        format!("File not found: {}", full)
    } else {
        format!(
            "File not found: {}\n\nDid you mean one of these?\n{}",
            full,
            suggestions.join("\n")
        )
    }
}

fn truncate_line_chars(line: &str) -> String {
    if line.chars().count() <= MAX_LINE_LENGTH {
        return line.to_string();
    }
    let cut_idx = line
        .char_indices()
        .nth(MAX_LINE_LENGTH)
        .map(|(idx, _)| idx)
        .unwrap_or(line.len());
    format!("{}... (line truncated to {} chars)", &line[..cut_idx], MAX_LINE_LENGTH)
}

pub fn execute_read(workspace_dir: &str, arguments: &Value) -> Value {
    let fp = arguments
        .get("filePath")
        .or_else(|| arguments.get("path"))
        .or_else(|| arguments.get("file"))
        .or_else(|| arguments.get("target"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let p = match resolve_isolated_path(workspace_dir, fp) {
        Ok(p) => p,
        Err(e) => return json!({ "error": e }),
    };

    if !p.exists() {
        return json!({ "error": missing_file_suggestion(&p) });
    }

    let offset = arguments
        .get("offset")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1) as usize;
    let limit = arguments
        .get("limit")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .unwrap_or(DEFAULT_READ_LIMIT);

    if p.is_dir() {
        match std::fs::read_dir(&p) {
            Ok(rd) => {
                let mut entries = Vec::new();
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("~$") || name == "node_modules" {
                        continue;
                    }
                    let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    if is_dir {
                        entries.push(format!("{}/", name));
                    } else {
                        entries.push(name);
                    }
                }
                entries.sort_by_key(|a| a.to_lowercase());
                let total = entries.len();
                let start = (offset - 1).min(total);
                let end = (start + limit).min(total);
                let sliced = &entries[start..end];
                let truncated = end < total;
                let footer = if truncated {
                    format!(
                        "\n(Showing {} of {} entries. Use 'offset' parameter to read beyond entry {})",
                        sliced.len(),
                        total,
                        offset + sliced.len()
                    )
                } else {
                    format!("\n({} entries)", total)
                };
                let output = format!(
                    "<path>{}</path>\n<type>directory</type>\n<entries>\n{}\n{}\n</entries>",
                    p.to_string_lossy(),
                    sliced.join("\n"),
                    footer
                );
                json!({
                    "content": output,
                    "isDirectory": true,
                    "entries": sliced,
                    "totalEntries": total,
                    "truncated": truncated
                })
            }
            Err(e) => json!({ "error": format!("Directory read error: {}", e) }),
        }
    } else {
        if is_binary_file(&p) {
            return json!({
                "error": format!("Cannot read binary file: {}", p.to_string_lossy())
            });
        }
        match std::fs::read_to_string(&p) {
            Ok(content) => {
                let lines: Vec<&str> = content.lines().collect();
                let total_lines = lines.len();

                if total_lines < offset && !(total_lines == 0 && offset == 1) {
                    return json!({
                        "error": format!(
                            "Offset {} is out of range for this file ({} lines)",
                            offset, total_lines
                        )
                    });
                }

                let start = (offset - 1).min(total_lines);
                let mut raw = Vec::new();
                let mut bytes_used = 0usize;
                let mut cut = false;
                let mut more = false;

                for line in lines.iter().skip(start) {
                    if raw.len() >= limit {
                        more = true;
                        break;
                    }
                    let truncated_line = truncate_line_chars(line);
                    let line_bytes = truncated_line.len() + if raw.is_empty() { 0 } else { 1 };
                    if bytes_used + line_bytes > MAX_BYTES {
                        cut = true;
                        more = true;
                        break;
                    }
                    bytes_used += line_bytes;
                    raw.push(truncated_line);
                }

                let numbered: Vec<String> = raw
                    .iter()
                    .enumerate()
                    .map(|(i, l)| format!("{}: {}", offset + i, l))
                    .collect();
                let last = if raw.is_empty() {
                    offset.saturating_sub(1)
                } else {
                    offset + raw.len() - 1
                };
                let next = last + 1;

                let footer = if cut {
                    format!(
                        "\n\n(Output capped at 50 KB. Showing lines {}-{}. Use offset={} to continue.)",
                        offset, last, next
                    )
                } else if more {
                    format!(
                        "\n\n(Showing lines {}-{} of {}. Use offset={} to continue.)",
                        offset, last, total_lines, next
                    )
                } else {
                    format!("\n\n(End of file - total {} lines)", total_lines)
                };

                let output = format!(
                    "<path>{}</path>\n<type>file</type>\n<content>\n{}{}\n</content>",
                    p.to_string_lossy(),
                    numbered.join("\n"),
                    footer
                );

                json!({
                    "content": output,
                    "linesTotal": total_lines,
                    "offset": offset,
                    "linesReturned": raw.len(),
                    "truncated": more || cut
                })
            }
            Err(e) => json!({ "error": format!("Read error: {}", e) }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_is_one_indexed_and_truncates_long_lines() {
        let dir = std::env::temp_dir().join(format!("arunika_read_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("sample.txt");
        let long_line = "a".repeat(2050);
        std::fs::write(&file, format!("first\nsecond\n{}\nfourth\n", long_line)).unwrap();

        let res = execute_read(
            dir.to_str().unwrap(),
            &json!({ "filePath": "sample.txt", "offset": 2, "limit": 2 }),
        );
        let content = res["content"].as_str().unwrap();
        assert!(content.contains("2: second"));
        assert!(content.contains("3: "));
        assert!(content.contains("... (line truncated to 2000 chars)"));
        assert!(content.contains("Use offset=4 to continue."));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
