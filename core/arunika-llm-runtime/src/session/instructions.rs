use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::provider::config::read_project_config;

fn home_dir() -> PathBuf {
    if let Ok(p) = std::env::var("USERPROFILE") {
        return PathBuf::from(p);
    }
    if let Ok(p) = std::env::var("HOME") {
        return PathBuf::from(p);
    }
    PathBuf::from(".")
}

fn find_git_root(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

fn try_push_file(
    path: &Path,
    seen: &mut HashSet<String>,
    out: &mut Vec<(String, String)>,
) -> bool {
    if !path.is_file() {
        return false;
    }
    let key = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase();
    if !seen.insert(key) {
        return true;
    }
    if let Ok(raw) = std::fs::read_to_string(path) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            out.push((
                path.to_string_lossy().replace('\\', "/"),
                trimmed.to_string(),
            ));
            return true;
        }
    }
    false
}

pub fn discover_instruction_files(workspace_dir: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if !workspace_dir.trim().is_empty() {
        let start = PathBuf::from(workspace_dir);
        let stop_at = find_git_root(&start).unwrap_or_else(|| start.clone());
        let mut cur = Some(start.as_path());
        while let Some(dir) = cur {
            let agents = dir.join("AGENTS.md");
            if !try_push_file(&agents, &mut seen, &mut out) {
                let claude = dir.join("CLAUDE.md");
                let _ = try_push_file(&claude, &mut seen, &mut out);
            }
            if dir == stop_at.as_path() {
                break;
            }
            cur = dir.parent();
        }
    }

    let home = home_dir();
    let global_candidates = [
        home.join(".config").join("arunika").join("AGENTS.md"),
        home.join(".arunika").join("AGENTS.md"),
        home.join(".config").join("opencode").join("AGENTS.md"),
    ];
    let mut found_global = false;
    for p in global_candidates {
        if try_push_file(&p, &mut seen, &mut out) {
            found_global = true;
        }
    }
    if !found_global {
        let claude_global = home.join(".claude").join("CLAUDE.md");
        let _ = try_push_file(&claude_global, &mut seen, &mut out);
    }

    let cfg = read_project_config(workspace_dir);
    if let Some(arr) = cfg.get("instructions").and_then(|v| v.as_array()) {
        for item in arr {
            let Some(raw_p) = item.as_str() else {
                continue;
            };
            let trimmed = raw_p.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("http://")
                || trimmed.starts_with("https://")
            {
                continue;
            }
            let p = Path::new(trimmed);
            let resolved = if p.is_absolute() || workspace_dir.trim().is_empty() {
                p.to_path_buf()
            } else {
                Path::new(workspace_dir).join(p)
            };
            let _ = try_push_file(&resolved, &mut seen, &mut out);
        }
    }

    out
}

pub fn render_instructions_block(workspace_dir: &str) -> Option<String> {
    let files = discover_instruction_files(workspace_dir);
    if files.is_empty() {
        return None;
    }
    let mut parts = Vec::with_capacity(files.len());
    for (path, content) in files {
        parts.push(format!("Instructions from: {}\n{}", path, content));
    }
    Some(parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discover_instruction_files_walks_up_to_git_root_and_prefers_agents_md() {
        let root = std::env::temp_dir().join(format!("arunika_instr_test_{}", std::process::id()));
        let sub = root.join("packages").join("app");
        let _ = std::fs::create_dir_all(root.join(".git"));
        let _ = std::fs::create_dir_all(&sub);
        std::fs::write(root.join("AGENTS.md"), "root agents rule").unwrap();
        std::fs::write(root.join("CLAUDE.md"), "root claude fallback").unwrap();
        std::fs::write(sub.join("CLAUDE.md"), "sub claude rule").unwrap();

        let sub_str = sub.to_string_lossy().to_string();
        let files = discover_instruction_files(&sub_str);
        let contents: Vec<&str> = files.iter().map(|(_, c)| c.as_str()).collect();
        assert!(contents.contains(&"sub claude rule"));
        assert!(contents.contains(&"root agents rule"));
        assert!(!contents.contains(&"root claude fallback"));

        let rendered = render_instructions_block(&sub_str).unwrap();
        assert!(rendered.contains("Instructions from:"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
