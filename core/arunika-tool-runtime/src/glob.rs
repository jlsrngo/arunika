
use arunika_contracts::ToolHost;
use serde_json::{json, Value};
use std::path::Path;

pub fn glob_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "glob",
            "description": include_str!("prompt/glob.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "The glob pattern to match files against" },
                    "path": { "type": "string", "description": "The directory to search in. Omit to use the workspace root." }
                },
                "required": ["pattern"]
            }
        }
    })
}

pub fn matches_glob_pattern(pattern: &str, target: &str) -> bool {
    let p_clean = pattern.trim();
    if p_clean.is_empty() || p_clean == "*" || p_clean == "**" || p_clean == "**/*" {
        return true;
    }

    let p_lower = p_clean.to_lowercase().replace('\\', "/");
    let t_lower = target.to_lowercase().replace('\\', "/");
    let file_name = t_lower.rsplit('/').next().unwrap_or(&t_lower);

    if !p_lower.contains('*') && !p_lower.contains('?') {
        return t_lower.contains(&p_lower) || file_name == p_lower;
    }

    if wildcard_match_core(&p_lower, &t_lower) || wildcard_match_core(&p_lower, file_name) {
        return true;
    }

    if let Some(stripped) = p_lower.strip_prefix("**/") {
        if wildcard_match_core(stripped, &t_lower) || wildcard_match_core(stripped, file_name) {
            return true;
        }
    }

    false
}

fn wildcard_match_core(pattern: &str, target: &str) -> bool {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = target.chars().collect();

    let mut p_idx = 0;
    let mut t_idx = 0;
    let mut star_idx = None;
    let mut match_idx = 0;

    while t_idx < txt.len() {
        if p_idx < pat.len() && (pat[p_idx] == '?' || pat[p_idx] == txt[t_idx]) {
            p_idx += 1;
            t_idx += 1;
        } else if p_idx < pat.len() && pat[p_idx] == '*' {
            while p_idx < pat.len() && pat[p_idx] == '*' {
                p_idx += 1;
            }
            if p_idx == pat.len() {
                return true;
            }
            star_idx = Some(p_idx - 1);
            match_idx = t_idx;
        } else if let Some(s_idx) = star_idx {
            p_idx = s_idx + 1;
            match_idx += 1;
            t_idx = match_idx;
        } else {
            return false;
        }
    }

    while p_idx < pat.len() && pat[p_idx] == '*' {
        p_idx += 1;
    }

    p_idx == pat.len()
}

pub fn execute_glob(host: &dyn ToolHost, workspace_dir: &str, arguments: &Value) -> Value {
    let base_p = Path::new(workspace_dir);
    let search_dir = if let Some(sub) = arguments
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match super::resolve_isolated_path(workspace_dir, sub) {
            Ok(p) => {
                if p.is_file() {
                    return json!({
                        "error": format!("glob path must be a directory: {}", p.to_string_lossy())
                    });
                }
                p
            }
            Err(e) => return json!({ "error": e }),
        }
    } else {
        base_p.to_path_buf()
    };

    let out_paths = host.collect_files_recursive(&search_dir, &search_dir, 500);

    let pattern = arguments
        .get("pattern")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    let mut filtered = Vec::new();
    for p in out_paths {
        let rel_search = match p.strip_prefix(&search_dir) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => p.to_string_lossy().replace('\\', "/"),
        };
        if matches_glob_pattern(pattern, &rel_search) {
            let rel_ws = match p.strip_prefix(base_p) {
                Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
                Err(_) => p.to_string_lossy().replace('\\', "/"),
            };
            filtered.push(rel_ws);
        }
    }
    filtered.sort();
    let limit = 100usize;
    let truncated = filtered.len() > limit;
    if truncated {
        filtered.truncate(limit);
    }
    if filtered.is_empty() {
        return json!({
            "files": [],
            "count": 0,
            "truncated": false,
            "output": "No files found"
        });
    }
    let mut output = filtered.join("\n");
    if truncated {
        output.push_str(&format!(
            "\n\n(Results are truncated: showing first {} results. Consider using a more specific path or pattern.)",
            limit
        ));
    }
    json!({
        "files": filtered,
        "count": filtered.len(),
        "truncated": truncated,
        "output": output
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glob_wildcard_matching() {
        assert!(matches_glob_pattern("*", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("*.txt", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("*LAPORAN*.txt", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("*laporan*", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("LAPORAN*", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("laporan", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("**/*.txt", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("**/*.txt", "reports/november/LAPORAN-HARIAN.txt"));
        assert!(!matches_glob_pattern("*.xlsx", "LAPORAN-HARIAN.txt"));
        assert!(matches_glob_pattern("*.xlsx", "REKAP 10-2026.xlsx"));
        assert!(matches_glob_pattern("*order*", "ORDER.txt"));
    }
}
