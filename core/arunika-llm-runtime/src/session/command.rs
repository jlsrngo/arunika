use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    pub description: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub source: String,
    pub template: String,
    pub subtask: bool,
    pub hints: Vec<String>,
}

const INIT_TEMPLATE: &str = "Create or update `AGENTS.md` for this repository.\n\nUser-provided focus or constraints:\n$ARGUMENTS\n\nRead README, package/build manifests, test scripts, and existing docs/config first. Keep only high-signal, repo-specific commands, architecture boundaries, and conventions that an agent would miss without help.";

const REVIEW_TEMPLATE: &str = "You are a code reviewer. Review the requested changes and provide actionable, concrete feedback.\n\nInput: $ARGUMENTS\n\nIf no arguments are given, inspect uncommitted changes (`git diff`, `git diff --cached`, `git status --short`). Read full modified files for context, check for bugs, security issues, missing edge cases, and missing tests.";

pub fn extract_hints(template: &str) -> Vec<String> {
    let mut result = Vec::new();
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let token = template[start..i].to_string();
            if !result.contains(&token) {
                result.push(token);
            }
        } else {
            i += 1;
        }
    }
    result.sort();
    if template.contains("$ARGUMENTS") {
        result.push("$ARGUMENTS".to_string());
    }
    result
}

pub fn expand_command_template(template: &str, arguments: &str) -> String {
    let args: Vec<&str> = arguments.split_whitespace().collect();
    let mut out = String::with_capacity(template.len() + arguments.len());
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
            let start = i + 1;
            let mut end = start;
            while end < chars.len() && chars[end].is_ascii_digit() {
                end += 1;
            }
            let num_str: String = chars[start..end].iter().collect();
            if let Ok(idx) = num_str.parse::<usize>() {
                if idx > 0 {
                    if let Some(val) = args.get(idx - 1) {
                        out.push_str(val);
                    }
                }
            }
            i = end;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out.replace("$ARGUMENTS", arguments.trim())
}

fn parse_command_markdown(name: &str, raw: &str) -> CommandInfo {
    let normalized = raw.replace("\r\n", "\n");
    let mut description = None;
    let mut agent = None;
    let mut model = None;
    let mut subtask = false;
    let mut template = normalized.trim().to_string();

    if let Some(rest) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = rest.find("\n---\n").or_else(|| rest.find("\n---")) {
            let frontmatter = &rest[..end_idx];
            let after = &rest[end_idx + 4..];
            template = after.strip_prefix('\n').unwrap_or(after).trim().to_string();
            for line in frontmatter.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    let key = k.trim();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    match key {
                        "description" => description = Some(val.to_string()),
                        "agent" => agent = Some(val.to_string()),
                        "model" => model = Some(val.to_string()),
                        "subtask" => subtask = val.eq_ignore_ascii_case("true"),
                        _ => {}
                    }
                }
            }
        }
    }

    let hints = extract_hints(&template);
    CommandInfo {
        name: name.to_string(),
        description,
        agent,
        model,
        source: "command".to_string(),
        template,
        subtask,
        hints,
    }
}

pub fn list_commands_for_workspace(workspace_dir: &str) -> Vec<CommandInfo> {
    let mut map: HashMap<String, CommandInfo> = HashMap::new();

    map.insert(
        "init".to_string(),
        CommandInfo {
            name: "init".to_string(),
            description: Some("guided AGENTS.md setup".to_string()),
            agent: None,
            model: None,
            source: "command".to_string(),
            template: INIT_TEMPLATE.to_string(),
            subtask: false,
            hints: extract_hints(INIT_TEMPLATE),
        },
    );
    map.insert(
        "review".to_string(),
        CommandInfo {
            name: "review".to_string(),
            description: Some("review changes [commit|branch|pr], defaults to uncommitted".to_string()),
            agent: None,
            model: None,
            source: "command".to_string(),
            template: REVIEW_TEMPLATE.to_string(),
            subtask: true,
            hints: extract_hints(REVIEW_TEMPLATE),
        },
    );

    if !workspace_dir.trim().is_empty() {
        let root = Path::new(workspace_dir);
        let dirs = [
            root.join(".opencode").join("command"),
            root.join(".opencode").join("commands"),
            root.join(".arunika").join("command"),
            root.join(".arunika").join("commands"),
        ];
        for dir in dirs {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("md") {
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            if let Ok(raw) = std::fs::read_to_string(&path) {
                                map.insert(stem.to_lowercase(), parse_command_markdown(stem, &raw));
                            }
                        }
                    }
                }
            }
        }
    }

    let cfg = crate::provider::config::read_project_config(workspace_dir);
    if let Some(cmd_map) = cfg.get("command").and_then(|v| v.as_object()) {
        for (name, val) in cmd_map {
            let Some(tmpl) = val.get("template").and_then(|v| v.as_str()) else {
                continue;
            };
            let hints = extract_hints(tmpl);
            map.insert(
                name.to_lowercase(),
                CommandInfo {
                    name: name.clone(),
                    description: val
                        .get("description")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    agent: val
                        .get("agent")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    model: val
                        .get("model")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    source: "command".to_string(),
                    template: tmpl.to_string(),
                    subtask: val.get("subtask").and_then(|v| v.as_bool()).unwrap_or(false),
                    hints,
                },
            );
        }
    }

    let mut list: Vec<CommandInfo> = map.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

pub fn resolve_slash_command(workspace_dir: &str, input: &str) -> Option<(CommandInfo, String)> {
    let trimmed = input.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    let mut parts = rest.splitn(2, char::is_whitespace);
    let cmd_name = parts.next()?.trim().to_lowercase();
    if cmd_name.is_empty() {
        return None;
    }
    let args = parts.next().unwrap_or("").trim();
    let commands = list_commands_for_workspace(workspace_dir);
    let cmd = commands.into_iter().find(|c| c.name.to_lowercase() == cmd_name)?;
    let expanded = expand_command_template(&cmd.template, args);
    Some((cmd, expanded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_command_template_positional_and_arguments() {
        let out = expand_command_template("Fix $1 in $2: $ARGUMENTS", "auth login.rs extra details");
        assert_eq!(out, "Fix auth in login.rs: auth login.rs extra details");
        assert_eq!(extract_hints("Fix $2 then $1 with $ARGUMENTS"), vec!["$1", "$2", "$ARGUMENTS"]);
    }

    #[test]
    fn test_resolve_builtin_and_custom_commands() {
        let dir = std::env::temp_dir().join(format!("arunika_cmd_test_{}", std::process::id()));
        let cmd_dir = dir.join(".opencode").join("command");
        let _ = std::fs::create_dir_all(&cmd_dir);
        std::fs::write(
            cmd_dir.join("deploy.md"),
            "---\ndescription: Deploy app\nagent: build\n---\nDeploy target $1 with flags: $ARGUMENTS",
        )
        .unwrap();
        std::fs::write(
            dir.join("arunika.json"),
            r#"{"command":{"lint":{"description":"Run lint","template":"Check lint for $ARGUMENTS"}}}"#,
        )
        .unwrap();

        let ws = dir.to_string_lossy().to_string();
        let (init_cmd, init_text) = resolve_slash_command(&ws, "/init focus on rust").unwrap();
        assert_eq!(init_cmd.name, "init");
        assert!(init_text.contains("focus on rust"));

        let (dep_cmd, dep_text) = resolve_slash_command(&ws, "/deploy prod --dry-run").unwrap();
        assert_eq!(dep_cmd.agent.as_deref(), Some("build"));
        assert_eq!(dep_text, "Deploy target prod with flags: prod --dry-run");

        let (lint_cmd, lint_text) = resolve_slash_command(&ws, "/lint src/").unwrap();
        assert_eq!(lint_cmd.name, "lint");
        assert_eq!(lint_text, "Check lint for src/");

        assert!(resolve_slash_command(&ws, "normal prompt").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
