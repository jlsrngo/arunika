use arunika_contracts::ToolExecutor;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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

pub fn parse_slash_invocation(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    let mut parts = rest.splitn(2, char::is_whitespace);
    let cmd_name = parts.next()?.trim().to_lowercase();
    if cmd_name.is_empty() {
        return None;
    }
    let args = parts.next().unwrap_or("").trim().to_string();
    Some((cmd_name, args))
}

fn run_shell_substitution(command: &str) -> String {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd.exe");
        c.arg("/C").arg(trimmed);
        c
    } else {
        let mut c = std::process::Command::new("/bin/sh");
        c.args(["-c", trimmed]);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if stdout.is_empty() {
                stderr
            } else if stderr.is_empty() {
                stdout
            } else {
                format!("{}\n{}", stdout, stderr)
            }
        }
        Err(e) => format!("Shell command failed: {}", e),
    }
}

pub fn expand_shell_substitutions(template: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(pos) = rest.find("!`") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        if let Some(end) = after.find('`') {
            let cmd = &after[..end];
            out.push_str(&run_shell_substitution(cmd));
            rest = &after[end + 1..];
        } else {
            out.push_str("!`");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn mcp_prompt_argument_names(prompt: &Value) -> Vec<String> {
    prompt
        .get("arguments")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    a.get("name")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                })
                .collect()
        })
        .unwrap_or_default()
}

fn mcp_prompt_arguments_map(prompt: &Value) -> Value {
    let map: serde_json::Map<String, Value> = mcp_prompt_argument_names(prompt)
        .into_iter()
        .enumerate()
        .map(|(i, n)| (n, Value::String(format!("${}", i + 1))))
        .collect();
    Value::Object(map)
}

fn mcp_prompt_hints(prompt: &Value) -> Vec<String> {
    (1..=mcp_prompt_argument_names(prompt).len())
        .map(|i| format!("${}", i))
        .collect()
}

fn mcp_command_info(prompt: &Value, template: String, hints: Vec<String>) -> Option<CommandInfo> {
    let name = prompt
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?
        .to_string();
    Some(CommandInfo {
        name,
        description: prompt
            .get("description")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        agent: None,
        model: None,
        source: "mcp".to_string(),
        template,
        subtask: false,
        hints,
    })
}

pub async fn list_commands_with_mcp(
    executor: &dyn ToolExecutor,
    workspace_dir: &str,
) -> Vec<CommandInfo> {
    let mut map: HashMap<String, CommandInfo> = list_commands_for_workspace(workspace_dir)
        .into_iter()
        .map(|c| (c.name.to_lowercase(), c))
        .collect();
    for prompt in executor.list_mcp_prompts(workspace_dir).await {
        let Some(server) = prompt.get("server").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(name) = prompt.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let template = executor
            .get_mcp_prompt(
                workspace_dir,
                server.to_string(),
                name.to_string(),
                mcp_prompt_arguments_map(&prompt),
            )
            .await
            .unwrap_or_default();
        let hints = mcp_prompt_hints(&prompt);
        if let Some(info) = mcp_command_info(&prompt, template, hints) {
            map.insert(info.name.to_lowercase(), info);
        }
    }
    let mut list: Vec<CommandInfo> = map.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

pub async fn resolve_slash_command_async(
    executor: &dyn ToolExecutor,
    workspace_dir: &str,
    input: &str,
) -> Option<(CommandInfo, String)> {
    let (cmd_name, args) = parse_slash_invocation(input)?;
    if let Some(found) = list_commands_for_workspace(workspace_dir)
        .into_iter()
        .find(|c| c.name.to_lowercase() == cmd_name)
    {
        let expanded = expand_command_template(&found.template, &args);
        return Some((found, expand_shell_substitutions(&expanded)));
    }
    let prompts = executor.list_mcp_prompts(workspace_dir).await;
    let prompt = prompts.iter().find(|p| {
        p.get("name")
            .and_then(|v| v.as_str())
            .map(|n| n.to_lowercase() == cmd_name)
            .unwrap_or(false)
    })?;
    let server = prompt.get("server").and_then(|v| v.as_str())?;
    let prompt_name = prompt.get("name").and_then(|v| v.as_str())?;
    let template = executor
        .get_mcp_prompt(
            workspace_dir,
            server.to_string(),
            prompt_name.to_string(),
            mcp_prompt_arguments_map(prompt),
        )
        .await
        .ok()?;
    let expanded = expand_command_template(&template, &args);
    let hints = mcp_prompt_hints(prompt);
    let info = mcp_command_info(prompt, template, hints)?;
    Some((info, expand_shell_substitutions(&expanded)))
}

pub fn resolve_slash_command(workspace_dir: &str, input: &str) -> Option<(CommandInfo, String)> {
    let (cmd_name, args) = parse_slash_invocation(input)?;
    let commands = list_commands_for_workspace(workspace_dir);
    let cmd = commands
        .into_iter()
        .find(|c| c.name.to_lowercase() == cmd_name)?;
    let expanded = expand_command_template(&cmd.template, &args);
    Some((cmd, expand_shell_substitutions(&expanded)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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

    #[test]
    fn test_shell_substitution_in_command_templates() {
        let expanded = expand_shell_substitutions("Before !`echo hello` after");
        assert_eq!(expanded, "Before hello after");
        assert_eq!(expand_shell_substitutions("no shell here"), "no shell here");
        assert_eq!(expand_shell_substitutions("broken !`marker"), "broken !`marker");

        let dir = std::env::temp_dir().join(format!("arunika_cmd_shell_{}", std::process::id()));
        let cmd_dir = dir.join(".opencode").join("command");
        let _ = std::fs::create_dir_all(&cmd_dir);
        std::fs::write(
            cmd_dir.join("shelltest.md"),
            "---\ndescription: Shell test\n---\nOutput !`echo generated` for $ARGUMENTS",
        )
        .unwrap();
        let ws = dir.to_string_lossy().to_string();
        let (cmd, text) = resolve_slash_command(&ws, "/shelltest target").unwrap();
        assert_eq!(cmd.name, "shelltest");
        assert_eq!(text, "Output generated for target");
        let _ = std::fs::remove_dir_all(dir);
    }

    struct TestMcpExecutor;

    impl ToolExecutor for TestMcpExecutor {
        fn tool_definitions(&self) -> Vec<Value> {
            Vec::new()
        }
        fn repair_tool_args(&self, raw: &str) -> Result<Value, String> {
            serde_json::from_str(raw).map_err(|e| e.to_string())
        }
        fn bound_output(&self, _tool_name: &str, output: &str) -> (String, bool) {
            (output.to_string(), false)
        }
        fn list_mcp_prompts<'a>(
            &'a self,
            _workspace_dir: &'a str,
        ) -> arunika_contracts::BoxFuture<'a, Vec<Value>> {
            Box::pin(async {
                vec![json!({
                    "server": "docs",
                    "name": "explain",
                    "description": "Explain a file",
                    "arguments": [{ "name": "file", "required": true }, { "name": "style" }]
                })]
            })
        }
        fn get_mcp_prompt<'a>(
            &'a self,
            _workspace_dir: &'a str,
            server: String,
            prompt: String,
            arguments: Value,
        ) -> arunika_contracts::BoxFuture<'a, Result<String, String>> {
            Box::pin(async move {
                let file = arguments.get("file").and_then(|v| v.as_str()).unwrap_or("");
                let style = arguments.get("style").and_then(|v| v.as_str()).unwrap_or("");
                Ok(format!("{}: Explain {} in {} for {}", server, file, style, prompt))
            })
        }
        fn execute<'a>(
            &'a self,
            _ctx: arunika_contracts::ToolExecutionContext,
            _name: &'a str,
            _args: &'a Value,
        ) -> arunika_contracts::BoxFuture<'a, Value> {
            Box::pin(async { Value::Null })
        }
    }

    #[tokio::test]
    async fn test_mcp_prompt_commands_list_and_resolve() {
        let exec = TestMcpExecutor;
        let list = list_commands_with_mcp(&exec, "").await;
        let explain = list
            .iter()
            .find(|c| c.name == "explain")
            .expect("mcp command listed");
        assert_eq!(explain.source, "mcp");
        assert_eq!(explain.description.as_deref(), Some("Explain a file"));
        assert_eq!(explain.hints, vec!["$1", "$2"]);
        assert!(explain.template.contains("$1"));
        assert!(list.iter().any(|c| c.name == "init"));

        let (cmd, text) = resolve_slash_command_async(&exec, "", "/explain main.rs brief")
            .await
            .expect("mcp command resolved");
        assert_eq!(cmd.source, "mcp");
        assert_eq!(cmd.name, "explain");
        assert_eq!(text, "docs: Explain main.rs in brief for explain");
        assert!(resolve_slash_command_async(&exec, "", "/unknown").await.is_none());
        assert!(resolve_slash_command_async(&exec, "", "plain text").await.is_none());
    }
}
