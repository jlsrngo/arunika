use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use arunika_contracts::ToolHost;

pub fn skill_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "skill",
            "description": include_str!("prompt/skill.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "The name of the skill from available_skills"
                    }
                },
                "required": ["name"]
            }
        }
    })
}

fn candidate_skill_dirs(workspace_dir: &str) -> Vec<PathBuf> {
    let ws = Path::new(workspace_dir);
    let mut dirs = vec![
        ws.join(".arunika").join("skills"),
        ws.join(".opencode").join("skills"),
        ws.join(".claude").join("skills"),
    ];
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let h = PathBuf::from(home);
        dirs.push(h.join(".arunika").join("skills"));
        dirs.push(h.join(".config").join("opencode").join("skills"));
        dirs.push(h.join(".claude").join("skills"));
    }
    dirs
}

fn parse_skill_frontmatter(raw: &str) -> (Option<String>, Option<String>, String) {
    let normalized = raw.replace("\r\n", "\n");
    if let Some(rest) = normalized.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---\n") {
            let fm = &rest[..end];
            let body = &rest[end + 5..];
            let mut name = None;
            let mut description = None;
            for line in fm.lines() {
                if let Some(val) = line.trim().strip_prefix("name:") {
                    name = Some(val.trim().trim_matches('"').trim_matches('\'').to_string());
                } else if let Some(val) = line.trim().strip_prefix("description:") {
                    description = Some(val.trim().trim_matches('"').trim_matches('\'').to_string());
                }
            }
            return (name, description, body.trim().to_string());
        }
    }
    (None, None, normalized.trim().to_string())
}

pub fn list_available_skills(workspace_dir: &str) -> Vec<(String, String)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for root in candidate_skill_dirs(workspace_dir) {
        if !root.is_dir() {
            continue;
        }
        if let Ok(rd) = std::fs::read_dir(&root) {
            for entry in rd.flatten() {
                let candidate = entry.path().join("SKILL.md");
                if candidate.is_file() {
                    if let Ok(raw) = std::fs::read_to_string(&candidate) {
                        let (fm_name, fm_desc, _) = parse_skill_frontmatter(&raw);
                        let fallback_name = entry.file_name().to_string_lossy().to_string();
                        let name = fm_name.unwrap_or(fallback_name);
                        if seen.insert(name.clone()) {
                            out.push((name, fm_desc.unwrap_or_default()));
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub fn format_available_skills_block(workspace_dir: &str) -> Option<String> {
    let skills = list_available_skills(workspace_dir);
    if skills.is_empty() {
        return None;
    }
    let mut lines = vec!["<available_skills>".to_string()];
    for (name, desc) in skills {
        lines.push(format!(
            "  <skill><name>{}</name><description>{}</description></skill>",
            name, desc
        ));
    }
    lines.push("</available_skills>".to_string());
    Some(lines.join("\n"))
}

fn find_skill(workspace_dir: &str, name: &str) -> Option<(String, PathBuf, String)> {
    let target = name.trim();
    if target.is_empty() {
        return None;
    }
    for root in candidate_skill_dirs(workspace_dir) {
        if !root.is_dir() {
            continue;
        }
        let direct = root.join(target).join("SKILL.md");
        if direct.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&direct) {
                let (fm_name, _, body) = parse_skill_frontmatter(&raw);
                return Some((fm_name.unwrap_or_else(|| target.to_string()), direct, body));
            }
        }
        if let Ok(rd) = std::fs::read_dir(&root) {
            for entry in rd.flatten() {
                let candidate = entry.path().join("SKILL.md");
                if candidate.is_file() {
                    if let Ok(raw) = std::fs::read_to_string(&candidate) {
                        let (fm_name, _, body) = parse_skill_frontmatter(&raw);
                        if fm_name.as_deref() == Some(target) {
                            return Some((target.to_string(), candidate, body));
                        }
                    }
                }
            }
        }
    }
    None
}

pub async fn execute_skill(
    host: &dyn ToolHost,
    session_id: &str,
    workspace_dir: &str,
    arguments: &Value,
) -> Value {
    let name = arguments
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        return json!({ "error": "Skill name is required" });
    }

    let Some((skill_name, skill_file, content)) = find_skill(workspace_dir, name) else {
        return json!({ "error": format!("Skill '{}' not found", name) });
    };

    if let Err(e) = host
        .ask_permission(
            session_id,
            "skill",
            vec![skill_name.clone()],
            json!({ "name": skill_name }),
            workspace_dir,
        )
        .await
    {
        return json!({ "error": format!("Permission denied: {}", e) });
    }

    let skill_dir = skill_file.parent().unwrap_or_else(|| Path::new(workspace_dir));
    let mut files = Vec::new();
    for p in host.collect_files_recursive(skill_dir, skill_dir, 20) {
        if p.file_name().and_then(|s| s.to_str()) != Some("SKILL.md") {
            files.push(format!("<file>{}</file>", p.to_string_lossy()));
            if files.len() >= 10 {
                break;
            }
        }
    }

    let output = [
        format!("<skill_content name=\"{}\">", skill_name),
        format!("# Skill: {}", skill_name),
        String::new(),
        content,
        String::new(),
        format!("Base directory for this skill: {}", skill_dir.to_string_lossy()),
        "Relative paths in this skill (e.g., scripts/, reference/) are relative to this base directory.".to_string(),
        "Note: file list is sampled.".to_string(),
        String::new(),
        "<skill_files>".to_string(),
        files.join("\n"),
        "</skill_files>".to_string(),
        "</skill_content>".to_string(),
    ]
    .join("\n");

    json!({
        "title": format!("Loaded skill: {}", skill_name),
        "name": skill_name,
        "dir": skill_dir.to_string_lossy().to_string(),
        "output": output
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_skill_frontmatter() {
        let raw = "---\nname: demo-skill\ndescription: test\n---\n# Instructions\nDo work.";
        let (name, desc, body) = parse_skill_frontmatter(raw);
        assert_eq!(name.as_deref(), Some("demo-skill"));
        assert_eq!(desc.as_deref(), Some("test"));
        assert_eq!(body, "# Instructions\nDo work.");
    }
}
