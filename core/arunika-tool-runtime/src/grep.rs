use serde_json::{json, Value};
use std::path::Path;

use super::resolve_isolated_path;
use arunika_contracts::ToolHost;

pub fn grep_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "grep",
            "description": include_str!("prompt/grep.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "The regex or literal pattern to search for in file contents." },
                    "path": { "type": "string", "description": "Optional subdirectory or file to search in. Defaults to workspace root." },
                    "include": { "type": "string", "description": "Optional file pattern to include (e.g. '*.txt', '*.{ts,tsx}')." }
                },
                "required": ["pattern"]
            }
        }
    })
}

fn expand_include_patterns(include: &str) -> Vec<String> {
    let trimmed = include.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.find('}')) {
        if start < end {
            let prefix = &trimmed[..start];
            let suffix = &trimmed[end + 1..];
            return trimmed[start + 1..end]
                .split(',')
                .map(|part| format!("{}{}{}", prefix, part.trim(), suffix))
                .collect();
        }
    }
    vec![trimmed.to_string()]
}

pub fn execute_grep(host: &dyn ToolHost, workspace_dir: &str, arguments: &Value) -> Value {
    let pattern_str = arguments
        .get("pattern")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if pattern_str.is_empty() {
        return json!({ "error": "Pattern is required for grep." });
    }

    let re = regex::Regex::new(pattern_str).unwrap_or_else(|_| {
        regex::Regex::new(&regex::escape(pattern_str)).expect("escaped regex always valid")
    });

    let sub_path = arguments
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or(".");
    let include_patterns = arguments
        .get("include")
        .and_then(|v| v.as_str())
        .map(expand_include_patterns)
        .unwrap_or_default();

    let target_dir = match resolve_isolated_path(workspace_dir, sub_path) {
        Ok(p) => p,
        Err(e) => return json!({ "error": e }),
    };

    let base = Path::new(workspace_dir);
    let all_files = if target_dir.is_file() {
        vec![target_dir.clone()]
    } else {
        host.collect_files_recursive(base, &target_dir, 500)
    };

    let limit = 100usize;
    let mut matches = Vec::new();
    let mut truncated = false;

    for fpath in all_files {
        let rel_name = match fpath.strip_prefix(base) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => fpath.to_string_lossy().replace('\\', "/"),
        };
        if !include_patterns.is_empty()
            && !include_patterns
                .iter()
                .any(|pat| super::glob::matches_glob_pattern(pat, &rel_name))
        {
            continue;
        }

        if let Ok(content) = std::fs::read_to_string(&fpath) {
            for (line_idx, line) in content.lines().enumerate() {
                if re.is_match(line) {
                    if matches.len() >= limit {
                        truncated = true;
                        break;
                    }
                    matches.push(json!({
                        "file": fpath.to_string_lossy().to_string(),
                        "line": line_idx + 1,
                        "text": line.trim()
                    }));
                }
            }
        }
        if truncated {
            break;
        }
    }

    if matches.is_empty() {
        return json!({
            "title": pattern_str,
            "matches": 0,
            "truncated": false,
            "output": "No files found"
        });
    }

    let total = matches.len();
    let mut output_lines = vec![format!(
        "Found {} matches{}",
        total,
        if truncated { " (more matches available)" } else { "" }
    )];
    let mut current_file = String::new();

    for m in &matches {
        let f = m["file"].as_str().unwrap_or("");
        let line_num = m["line"].as_u64().unwrap_or(0);
        let text = m["text"].as_str().unwrap_or("");
        if f != current_file {
            if !current_file.is_empty() {
                output_lines.push(String::new());
            }
            current_file = f.to_string();
            output_lines.push(format!("{}:", f));
        }
        output_lines.push(format!("  Line {}: {}", line_num, text));
    }

    if truncated {
        output_lines.push(String::new());
        output_lines.push("(Results truncated. Consider using a more specific path or pattern.)".to_string());
    }

    json!({
        "title": pattern_str,
        "matches": total,
        "truncated": truncated,
        "output": output_lines.join("\n"),
        "results": matches
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use arunika_contracts::{BoxFuture, EventSink};
    use std::path::PathBuf;

    struct DummySink;
    impl EventSink for DummySink {
        fn emit(&self, _directory: &str, _event_type: &str, _properties: Value) {}
    }

    struct DummyHost;
    impl ToolHost for DummyHost {
        fn event_sink(&self) -> &dyn EventSink {
            static SINK: DummySink = DummySink;
            &SINK
        }
        fn capture_baseline_before_write(&self, _workspace_dir: &str, _file: &str) {}
        fn record_document_change(&self, _workspace_dir: &str, _file: &str, _before: &str, _after: &str) {}
        fn validate_cell_updates(&self, _cells: &[(String, String)]) -> Result<(), Vec<String>> {
            Ok(())
        }
        fn collect_files_recursive(&self, _base: &Path, dir: &Path, _max: usize) -> Vec<PathBuf> {
            let mut out = Vec::new();
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    if e.path().is_file() {
                        out.push(e.path());
                    }
                }
            }
            out
        }
        fn ask_question<'a>(
            &'a self,
            _session_id: &'a str,
            _assistant_msg_id: &'a str,
            _call_id: &'a str,
            _questions: Vec<Value>,
            _workspace_dir: &'a str,
        ) -> BoxFuture<'a, Value> {
            Box::pin(async { json!({}) })
        }
        fn read_messaging_config(&self) -> Value {
            json!({})
        }
        fn write_messaging_config(&self, _cfg: &Value) {}
        fn ask_permission<'a>(
            &'a self,
            _session_id: &'a str,
            _permission: &'a str,
            _patterns: Vec<String>,
            _metadata: Value,
            _workspace_dir: &'a str,
        ) -> BoxFuture<'a, Result<(), String>> {
            Box::pin(async { Ok(()) })
        }
    }

    #[test]
    fn test_grep_supports_regex_and_brace_include() {
        let dir = std::env::temp_dir().join(format!("arunika_grep_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("a.ts"), "function fooBar() {}\n").unwrap();
        std::fs::write(dir.join("b.txt"), "function ignoreMe() {}\n").unwrap();

        let res = execute_grep(
            &DummyHost,
            dir.to_str().unwrap(),
            &json!({ "pattern": "function\\s+foo\\w+", "include": "*.{ts,tsx}" }),
        );
        assert_eq!(res["matches"], 1);
        assert!(res["output"].as_str().unwrap().contains("fooBar"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
