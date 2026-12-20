use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentMode {
    Primary,
    Subagent,
}

#[derive(Debug, Clone)]
pub struct AgentRule {
    pub permission: &'static str,
    pub pattern: &'static str,
    pub action: &'static str,
}

#[derive(Debug, Clone)]
pub struct AgentInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub mode: AgentMode,
    pub prompt: Option<&'static str>,
    pub permission_rules: &'static [AgentRule],
    pub steps: usize,
}

impl AgentInfo {
    pub fn permission_category_for_args<'a>(tool_name: &'a str, args: &Value) -> &'a str {
        match tool_name {
            "write" | "write_file" | "create_file" | "edit" | "edit_file" | "apply_patch" => "edit",
            "excel_com" | "word_com" | "ppt_com" => {
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("open");
                if matches!(action, "open" | "summary" | "read") {
                    "read"
                } else {
                    "edit"
                }
            }
            "arunikazen_create_sale_order"
            | "zen_create_order"
            | "pos_create_order"
            | "arunikazen_edit_sale_order"
            | "zen_edit_order"
            | "pos_edit_order"
            | "edit_sale_order"
            | "arunikazen_print_receipt"
            | "zen_print_receipt"
            | "pos_print_receipt"
            | "arunikazen_open_drawer"
            | "zen_open_drawer"
            | "pos_open_drawer"
            | "arunikazen_adjust_stock"
            | "zen_adjust_stock"
            | "pos_adjust_stock"
            | "arunikazen_void_sale_order"
            | "zen_void_order"
            | "pos_void_order"
            | "void_sale_order"
            | "arunikazen_cancel_sale_order"
            | "dispatch_telegram_report"
            | "send_telegram_report"
            | "send_telegram_alert"
            | "telegram_alert"
            | "execute_sop_playbook"
            | "run_sop"
            | "run_sop_playbook"
            | "manage_document_governance"
            | "document_governance"
            | "stamp_document"
            | "manage_operational_tasks"
            | "manage_tasks"
            | "update_task_status"
            | "complete_subtask"
            | "audit_reconciliation"
            | "three_way_match"
            | "reconcile_audit"
            | "generate_executive_summary"
            | "executive_summary"
            | "synthesize_executive" => "edit",
            "read"
            | "read_file"
            | "excel_read"
            | "word_read"
            | "ppt_read"
            | "pdf_read"
            | "image_ocr"
            | "ocr"
            | "ocr_image"
            | "arunikazen_search_product"
            | "zen_search_product"
            | "pos_search_product"
            | "arunikazen_get_shift_summary"
            | "zen_shift_summary"
            | "pos_shift_summary"
            | "list_sop_playbooks"
            | "get_sop_playbooks"
            | "sop_list" => "read",
            "glob" | "list_files" | "list_directory" => "glob",
            "grep" | "search" | "search_files" => "grep",
            "todowrite" | "todo" => "todowrite",
            "bash" | "shell" | "terminal" => "bash",
            other => other,
        }
    }

    pub fn permission_category(tool_name: &str) -> &str {
        Self::permission_category_for_args(tool_name, &Value::Null)
    }

    pub fn is_tool_allowed(&self, tool_name: &str) -> bool {
        if tool_name == "plan_enter" {
            return self.name == "build";
        }
        if tool_name == "plan_exit" {
            return self.name == "plan";
        }
        let cat = Self::permission_category(tool_name);
        if self.name == "plan" && cat == "edit" {
            return true;
        }
        let mut decision = "allow";
        for rule in self.permission_rules {
            if (rule.permission == "*" || rule.permission == cat) && rule.pattern == "*" {
                decision = rule.action;
            }
        }
        decision != "deny"
    }

    pub fn check_tool_permission(&self, tool_name: &str, args: &Value) -> Result<(), String> {
        self.check_tool_permission_in(None, tool_name, args)
    }

    pub fn check_tool_permission_in(
        &self,
        workspace_dir: Option<&str>,
        tool_name: &str,
        args: &Value,
    ) -> Result<(), String> {
        let cat = Self::permission_category_for_args(tool_name, args);
        let (pattern, norm_pat) = extract_permission_target(cat, args, workspace_dir);

        let mut decision = "allow";
        for rule in self.permission_rules {
            let perm_match = rule.permission == "*" || rule.permission == cat;
            let pat_match = arunika_contracts::paths::wildcard_match(rule.pattern, &norm_pat);
            if perm_match && pat_match {
                decision = rule.action;
            }
        }

        if decision == "deny" {
            Err(format!(
                "Agent '{}' is not permitted to run '{}' (pattern '{}')",
                self.name, tool_name, pattern
            ))
        } else {
            Ok(())
        }
    }
}

fn extract_permission_target(
    cat: &str,
    args: &Value,
    workspace_dir: Option<&str>,
) -> (String, String) {
    if cat == "task" {
        let p = args
            .get("subagent_type")
            .and_then(|v| v.as_str())
            .unwrap_or("*")
            .to_string();
        let norm = p.replace('\\', "/");
        return (p, norm);
    }
    if let Some(raw) = args
        .get("filePath")
        .or_else(|| args.get("file_path"))
        .or_else(|| args.get("path"))
        .or_else(|| args.get("file"))
        .and_then(|v| v.as_str())
    {
        let norm = arunika_contracts::paths::normalize_workspace_relative_path(workspace_dir, raw);
        return (raw.to_string(), norm);
    }
    ("*".to_string(), "*".to_string())
}

const BUILD_RULES: &[AgentRule] = &[];

const DENY_ALL_RULES: &[AgentRule] = &[AgentRule {
    permission: "*",
    pattern: "*",
    action: "deny",
}];

const PLAN_RULES: &[AgentRule] = &[
    AgentRule {
        permission: "edit",
        pattern: "*",
        action: "deny",
    },
    AgentRule {
        permission: "edit",
        pattern: ".arunika/plans/*",
        action: "allow",
    },
    AgentRule {
        permission: "task",
        pattern: "general",
        action: "deny",
    },
];

const GENERAL_RULES: &[AgentRule] = &[
    AgentRule {
        permission: "todowrite",
        pattern: "*",
        action: "deny",
    },
    AgentRule {
        permission: "task",
        pattern: "*",
        action: "deny",
    },
];

const EXPLORE_RULES: &[AgentRule] = &[
    AgentRule {
        permission: "*",
        pattern: "*",
        action: "deny",
    },
    AgentRule {
        permission: "read",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "glob",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "grep",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "excel_read",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "word_read",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "ppt_read",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "pdf_read",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "image_ocr",
        pattern: "*",
        action: "allow",
    },
    AgentRule {
        permission: "websearch",
        pattern: "*",
        action: "allow",
    },
];

pub fn get_agent(name: &str) -> AgentInfo {
    match name.trim().to_lowercase().as_str() {
        "plan" => AgentInfo {
            name: "plan",
            description: "Plan mode for analysis and planning without editing workspace files.",
            mode: AgentMode::Primary,
            prompt: None,
            permission_rules: PLAN_RULES,
            steps: 51,
        },
        "general" => AgentInfo {
            name: "general",
            description: "General-purpose agent for researching complex questions and executing multi-step tasks.",
            mode: AgentMode::Subagent,
            prompt: None,
            permission_rules: GENERAL_RULES,
            steps: 51,
        },
        "explore" => AgentInfo {
            name: "explore",
            description: "Fast agent specialized for exploring files and searching contents.",
            mode: AgentMode::Subagent,
            prompt: Some(include_str!("prompt/explore.txt")),
            permission_rules: EXPLORE_RULES,
            steps: 51,
        },
        "compaction" => AgentInfo {
            name: "compaction",
            description: "Internal context summarization agent.",
            mode: AgentMode::Primary,
            prompt: Some(include_str!("prompt/compaction.txt")),
            permission_rules: DENY_ALL_RULES,
            steps: 1,
        },
        "title" => AgentInfo {
            name: "title",
            description: "Internal conversation title generator agent.",
            mode: AgentMode::Primary,
            prompt: Some(include_str!("prompt/title.txt")),
            permission_rules: DENY_ALL_RULES,
            steps: 1,
        },
        "summary" => AgentInfo {
            name: "summary",
            description: "Internal conversation summary agent.",
            mode: AgentMode::Primary,
            prompt: Some(include_str!("prompt/summary.txt")),
            permission_rules: DENY_ALL_RULES,
            steps: 1,
        },
        _ => AgentInfo {
            name: "build",
            description: "Default primary agent with full tool access.",
            mode: AgentMode::Primary,
            prompt: None,
            permission_rules: BUILD_RULES,
            steps: 51,
        },
    }
}

#[derive(Debug, Clone)]
pub struct OwnedAgentRule {
    pub permission: String,
    pub pattern: String,
    pub action: String,
}

#[derive(Debug, Clone)]
pub struct ResolvedAgent {
    pub name: String,
    pub description: String,
    pub mode: AgentMode,
    pub model: Option<String>,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub prompt: Option<String>,
    pub permission_rules: Vec<OwnedAgentRule>,
    pub steps: usize,
}

impl ResolvedAgent {
    pub fn from_static(info: &AgentInfo) -> Self {
        Self {
            name: info.name.to_string(),
            description: info.description.to_string(),
            mode: info.mode,
            model: None,
            temperature: None,
            top_p: None,
            prompt: info.prompt.map(|s| s.to_string()),
            permission_rules: info
                .permission_rules
                .iter()
                .map(|r| OwnedAgentRule {
                    permission: r.permission.to_string(),
                    pattern: r.pattern.to_string(),
                    action: r.action.to_string(),
                })
                .collect(),
            steps: info.steps,
        }
    }

    pub fn is_tool_allowed(&self, tool_name: &str) -> bool {
        if tool_name == "plan_enter" {
            return self.name == "build";
        }
        if tool_name == "plan_exit" {
            return self.name == "plan";
        }
        let cat = AgentInfo::permission_category(tool_name);
        if self.name == "plan" && cat == "edit" {
            return true;
        }
        let mut decision = "allow";
        for rule in &self.permission_rules {
            if (rule.permission == "*" || rule.permission == cat) && rule.pattern == "*" {
                decision = rule.action.as_str();
            }
        }
        decision != "deny"
    }

    pub fn check_tool_permission(&self, tool_name: &str, args: &Value) -> Result<(), String> {
        self.check_tool_permission_in(None, tool_name, args)
    }

    pub fn check_tool_permission_in(
        &self,
        workspace_dir: Option<&str>,
        tool_name: &str,
        args: &Value,
    ) -> Result<(), String> {
        let cat = AgentInfo::permission_category_for_args(tool_name, args);
        let (pattern, norm_pat) = extract_permission_target(cat, args, workspace_dir);

        let mut decision = "allow";
        for rule in &self.permission_rules {
            let perm_match = rule.permission == "*" || rule.permission == cat;
            let pat_match = arunika_contracts::paths::wildcard_match(&rule.pattern, &norm_pat);
            if perm_match && pat_match {
                decision = rule.action.as_str();
            }
        }

        if decision == "deny" {
            Err(format!(
                "Agent '{}' is not permitted to run '{}' (pattern '{}')",
                self.name, tool_name, pattern
            ))
        } else {
            Ok(())
        }
    }
}

pub fn model_uses_patch(model_id: &str) -> bool {
    let id = model_id.to_lowercase();
    id.contains("gpt-") && !id.contains("oss") && !id.contains("gpt-4")
}

pub fn tool_definition_allowed_for_model(name: &str, model_id: &str) -> bool {
    let use_patch = model_uses_patch(model_id);
    match name {
        "apply_patch" => use_patch,
        "edit" | "edit_file" | "write" | "write_file" | "create_file" => !use_patch,
        _ => true,
    }
}

fn parse_permission_value(val: &Value) -> Vec<OwnedAgentRule> {
    let mut rules = Vec::new();
    if let Some(action) = val.as_str() {
        rules.push(OwnedAgentRule {
            permission: "*".to_string(),
            pattern: "*".to_string(),
            action: action.to_string(),
        });
        return rules;
    }
    if let Some(map) = val.as_object() {
        for (perm, v) in map {
            if let Some(action) = v.as_str() {
                rules.push(OwnedAgentRule {
                    permission: perm.clone(),
                    pattern: "*".to_string(),
                    action: action.to_string(),
                });
            } else if let Some(pat_map) = v.as_object() {
                for (pat, act_val) in pat_map {
                    if let Some(action) = act_val.as_str() {
                        rules.push(OwnedAgentRule {
                            permission: perm.clone(),
                            pattern: pat.clone(),
                            action: action.to_string(),
                        });
                    }
                }
            }
        }
    }
    rules
}

fn parse_agent_markdown(name: &str, raw: &str) -> Option<ResolvedAgent> {
    let normalized = raw.replace("\r\n", "\n");
    let rest = normalized.strip_prefix("---\n")?;
    let end_idx = rest.find("\n---\n").or_else(|| rest.find("\n---"))?;
    let frontmatter = &rest[..end_idx];
    let after = &rest[end_idx + 4..];
    let body = after.strip_prefix('\n').unwrap_or(after).trim().to_string();

    let mut agent = ResolvedAgent {
        name: name.to_string(),
        description: String::new(),
        mode: AgentMode::Primary,
        model: None,
        temperature: None,
        top_p: None,
        prompt: if body.is_empty() { None } else { Some(body) },
        permission_rules: Vec::new(),
        steps: 51,
    };

    let mut in_permission = false;
    let mut current_perm_key: Option<String> = None;

    for line in frontmatter.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            in_permission = false;
            current_perm_key = None;
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'');
                match key {
                    "description" => agent.description = val.to_string(),
                    "model" => {
                        if !val.is_empty() {
                            agent.model = Some(val.to_string());
                        }
                    }
                    "temperature" => {
                        if let Ok(n) = val.parse::<f64>() {
                            agent.temperature = Some(n);
                        }
                    }
                    "topP" | "top_p" | "top-p" => {
                        if let Ok(n) = val.parse::<f64>() {
                            agent.top_p = Some(n);
                        }
                    }
                    "mode" => {
                        agent.mode = if val.eq_ignore_ascii_case("subagent") {
                            AgentMode::Subagent
                        } else {
                            AgentMode::Primary
                        };
                    }
                    "steps" | "maxSteps" => {
                        if let Ok(n) = val.parse::<usize>() {
                            if n > 0 {
                                agent.steps = n;
                            }
                        }
                    }
                    "permission" => {
                        if val.is_empty() {
                            in_permission = true;
                        } else {
                            agent.permission_rules.push(OwnedAgentRule {
                                permission: "*".to_string(),
                                pattern: "*".to_string(),
                                action: val.to_string(),
                            });
                        }
                    }
                    _ => {}
                }
            }
        } else if in_permission {
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim().trim_matches('"').trim_matches('\'');
                let val = v.trim().trim_matches('"').trim_matches('\'');
                if indent <= 2 {
                    if val.is_empty() {
                        current_perm_key = Some(key.to_string());
                    } else {
                        current_perm_key = None;
                        agent.permission_rules.push(OwnedAgentRule {
                            permission: key.to_string(),
                            pattern: "*".to_string(),
                            action: val.to_string(),
                        });
                    }
                } else if let Some(ref perm_k) = current_perm_key {
                    agent.permission_rules.push(OwnedAgentRule {
                        permission: perm_k.clone(),
                        pattern: key.to_string(),
                        action: val.to_string(),
                    });
                }
            }
        }
    }

    Some(agent)
}

fn apply_agent_config_override(agent: &mut ResolvedAgent, cfg: &Value) {
    if let Some(desc) = cfg.get("description").and_then(|v| v.as_str()) {
        agent.description = desc.to_string();
    }
    if let Some(mode_str) = cfg.get("mode").and_then(|v| v.as_str()) {
        agent.mode = if mode_str.eq_ignore_ascii_case("subagent") {
            AgentMode::Subagent
        } else {
            AgentMode::Primary
        };
    }
    if let Some(prompt_str) = cfg.get("prompt").and_then(|v| v.as_str()) {
        agent.prompt = Some(prompt_str.to_string());
    }
    if let Some(model_str) = cfg.get("model").and_then(|v| v.as_str()) {
        let trimmed = model_str.trim();
        if !trimmed.is_empty() {
            agent.model = Some(trimmed.to_string());
        }
    }
    if let Some(steps) = cfg
        .get("steps")
        .or_else(|| cfg.get("maxSteps"))
        .and_then(|v| v.as_u64())
    {
        if steps > 0 {
            agent.steps = steps as usize;
        }
    }
    if let Some(temp) = cfg.get("temperature").and_then(|v| v.as_f64()) {
        agent.temperature = Some(temp);
    }
    if let Some(top_p) = cfg
        .get("topP")
        .or_else(|| cfg.get("top_p"))
        .and_then(|v| v.as_f64())
    {
        agent.top_p = Some(top_p);
    }
    if let Some(perm_val) = cfg.get("permission") {
        agent.permission_rules.extend(parse_permission_value(perm_val));
    }
}

pub fn list_agents_for_workspace(workspace_dir: &str) -> Vec<ResolvedAgent> {
    let mut map: std::collections::HashMap<String, ResolvedAgent> = std::collections::HashMap::new();
    for builtin in list_agents().into_iter().chain(list_internal_agents()) {
        map.insert(builtin.name.to_string(), ResolvedAgent::from_static(&builtin));
    }

    if !workspace_dir.trim().is_empty() {
        let root = std::path::Path::new(workspace_dir);
        let dirs = [
            root.join(".opencode").join("agent"),
            root.join(".opencode").join("agents"),
            root.join(".arunika").join("agent"),
            root.join(".arunika").join("agents"),
        ];
        for dir in dirs {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("md") {
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            if let Ok(raw) = std::fs::read_to_string(&path) {
                                if let Some(parsed) = parse_agent_markdown(stem, &raw) {
                                    map.insert(stem.to_lowercase(), parsed);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let cfg = crate::provider::config::read_project_config(workspace_dir);
    if let Some(agent_map) = cfg.get("agent").and_then(|v| v.as_object()) {
        for (name, val) in agent_map {
            let key = name.trim().to_lowercase();
            if val.get("disable").and_then(|v| v.as_bool()) == Some(true) {
                map.remove(&key);
                continue;
            }
            let entry = map.entry(key.clone()).or_insert_with(|| ResolvedAgent {
                name: name.clone(),
                description: String::new(),
                mode: AgentMode::Primary,
                model: None,
                temperature: None,
                top_p: None,
                prompt: None,
                permission_rules: Vec::new(),
                steps: 51,
            });
            apply_agent_config_override(entry, val);
        }
    }

    let mut list: Vec<ResolvedAgent> = map.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

pub fn resolve_agent(workspace_dir: &str, name: &str) -> ResolvedAgent {
    let key = name.trim().to_lowercase();
    let agents = list_agents_for_workspace(workspace_dir);
    if let Some(found) = agents.iter().find(|a| a.name.to_lowercase() == key) {
        return found.clone();
    }
    agents
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case("build"))
        .unwrap_or_else(|| ResolvedAgent::from_static(&get_agent("build")))
}

pub fn list_agents() -> Vec<AgentInfo> {
    vec![
        get_agent("build"),
        get_agent("plan"),
        get_agent("general"),
        get_agent("explore"),
    ]
}

pub fn list_internal_agents() -> Vec<AgentInfo> {
    vec![
        get_agent("compaction"),
        get_agent("title"),
        get_agent("summary"),
    ]
}

pub const BASE_PROMPT: &str = include_str!("prompt/base.txt");

fn is_openai_family(m: &str) -> bool {
    m.starts_with("gpt")
        || m.contains("/gpt")
        || m.contains("codex")
        || m.starts_with("o1")
        || m.starts_with("o3")
        || m.starts_with("o4")
}

pub fn model_prompt_overlay(provider_id: &str, model_id: &str) -> Option<&'static str> {
    let p = provider_id.to_lowercase();
    let m = model_id.to_lowercase();
    if m.contains("claude") || p == "anthropic" {
        Some(include_str!("prompt/overlay/anthropic.txt"))
    } else if is_openai_family(&m) {
        Some(include_str!("prompt/overlay/gpt.txt"))
    } else if m.contains("gemini") {
        Some(include_str!("prompt/overlay/gemini.txt"))
    } else if m.contains("kimi") || p.starts_with("moonshot") {
        Some(include_str!("prompt/overlay/kimi.txt"))
    } else {
        None
    }
}

pub fn render_tool_guidance(prompt: &str, tools: &[String]) -> String {
    let mut lines: Vec<&'static str> = Vec::new();
    let has = |name: &str| tools.iter().any(|t| t == name);
    if has("bash") || has("shell") {
        lines.push("- Prefer dedicated native tools over shell commands; fall back to bash/shell only when native tools cannot complete the task.");
        lines.push("- Do not chain shell commands with noisy separators like `echo \"====\";` or `printf '---'`.");
    }
    if has("write") {
        lines.push("- Use `write` to create new files or completely replace existing file content.");
    }
    if has("edit") {
        lines.push("- Use `edit` for targeted changes to existing text files instead of rewriting the whole file.");
    }
    if has("apply_patch") {
        lines.push("- Use `apply_patch` for targeted changes to text files when `edit`/`write` are unavailable.");
    }
    if lines.is_empty() {
        prompt.replace("\n${ARUNIKA_TOOL_GUIDANCE}", "").replace("${ARUNIKA_TOOL_GUIDANCE}", "")
    } else {
        prompt.replace("${ARUNIKA_TOOL_GUIDANCE}", &lines.join("\n"))
    }
}

pub fn select_model_prompt(provider_id: &str, model_id: &str) -> String {
    let base = match model_prompt_overlay(provider_id, model_id) {
        Some(overlay) => format!("{}\n\n{}", BASE_PROMPT.trim(), overlay.trim()),
        None => BASE_PROMPT.trim().to_string(),
    };
    render_tool_guidance(&base, &[])
}

pub fn plan_reminder_for_turn(
    agent_name: &str,
    prev_agent: Option<&str>,
    _provider_id: &str,
    _model_id: &str,
) -> Option<&'static str> {
    if agent_name == "plan" {
        Some(include_str!("prompt/plan.txt"))
    } else if prev_agent == Some("plan") && agent_name == "build" {
        Some(include_str!("prompt/build-switch.txt"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_agent_registry_and_prompts() {
        assert_eq!(get_agent("default").name, "build");
        assert_eq!(get_agent("build").mode, AgentMode::Primary);
        assert_eq!(get_agent("plan").mode, AgentMode::Primary);
        assert_eq!(get_agent("general").mode, AgentMode::Subagent);
        assert_eq!(get_agent("explore").mode, AgentMode::Subagent);
        for (p, m) in [
            ("anthropic", "claude-sonnet-4"),
            ("openai", "gpt-5"),
            ("openai", "gpt-4.1"),
            ("google", "gemini-2.5-pro"),
            ("moonshot", "kimi-k2"),
            ("unknown", "model-asing"),
            ("openrouter", "metadata-llm"),
        ] {
            let prompt = select_model_prompt(p, m);
            assert!(prompt.starts_with(&render_tool_guidance(BASE_PROMPT.trim(), &[])));
            assert!(prompt.contains("open_document_app"));
            assert!(!prompt.contains("{{"));
            assert!(!prompt.contains("${"));
        }
        let with_tools = render_tool_guidance(
            BASE_PROMPT.trim(),
            &["bash".to_string(), "edit".to_string()],
        );
        assert!(with_tools.contains("Prefer dedicated native tools over shell commands"));
        assert!(with_tools.contains("Use `edit` for targeted changes"));
        assert!(!with_tools.contains("${ARUNIKA_TOOL_GUIDANCE}"));
        assert!(model_prompt_overlay("openai", "gpt-5").is_some());
        assert!(model_prompt_overlay("moonshot", "k2").is_some());
        assert!(model_prompt_overlay("openrouter", "metadata-llm").is_none());
        assert!(get_agent("plan").prompt.is_none());
        assert!(plan_reminder_for_turn("plan", None, "google", "gemini-2.5-pro").is_some());
        assert!(plan_reminder_for_turn("build", Some("plan"), "google", "gemini-2.5-pro").is_some());
        assert!(plan_reminder_for_turn("build", Some("build"), "google", "gemini-2.5-pro").is_none());
    }

    #[test]
    fn test_resolve_agent_loads_markdown_and_config_overrides() {
        let dir = std::env::temp_dir().join(format!("arunika_agent_test_{}", std::process::id()));
        let agent_dir = dir.join(".opencode").join("agent");
        let _ = std::fs::create_dir_all(&agent_dir);
        std::fs::write(
            agent_dir.join("reviewer.md"),
            "---\ndescription: Code reviewer\nmode: subagent\nsteps: 12\ntemperature: 0.3\ntopP: 0.85\npermission:\n  edit: deny\n  bash: deny\n---\nReview code carefully.",
        )
        .unwrap();
        std::fs::write(
            dir.join("arunika.json"),
            r#"{"agent":{"build":{"steps":50},"reviewer":{"steps":15,"temperature":0.7}}}"#,
        )
        .unwrap();

        let ws = dir.to_string_lossy().to_string();
        let reviewer = resolve_agent(&ws, "reviewer");
        assert_eq!(reviewer.name, "reviewer");
        assert_eq!(reviewer.mode, AgentMode::Subagent);
        assert_eq!(reviewer.steps, 15);
        assert_eq!(reviewer.temperature, Some(0.7));
        assert_eq!(reviewer.top_p, Some(0.85));
        assert_eq!(reviewer.prompt.as_deref(), Some("Review code carefully."));
        assert!(!reviewer.is_tool_allowed("edit"));
        assert!(!reviewer.is_tool_allowed("bash"));
        assert!(reviewer.is_tool_allowed("read"));

        let build = resolve_agent(&ws, "build");
        assert_eq!(build.steps, 50);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_hidden_internal_agents_registered_with_deny_all() {
        assert_eq!(list_agents().len(), 4);
        let internals = list_internal_agents();
        assert_eq!(internals.len(), 3);
        let compaction = resolve_agent("", "compaction");
        assert_eq!(compaction.name, "compaction");
        assert!(compaction
            .prompt
            .as_deref()
            .unwrap_or("")
            .contains("context summarization agent"));
        assert!(!compaction.is_tool_allowed("read"));
        assert!(!compaction.is_tool_allowed("bash"));
        let title = resolve_agent("", "title");
        assert!(title
            .prompt
            .as_deref()
            .unwrap_or("")
            .contains("title generator"));
        assert!(!title.is_tool_allowed("edit"));
        let summary = resolve_agent("", "summary");
        assert!(summary
            .prompt
            .as_deref()
            .unwrap_or("")
            .contains("pull request description"));
        assert!(!summary.is_tool_allowed("read"));
    }

    #[test]
    fn test_model_tool_swap_apply_patch_vs_edit_write() {
        assert!(model_uses_patch("gpt-5.2-codex"));
        assert!(model_uses_patch("GPT-5"));
        assert!(!model_uses_patch("gpt-4o"));
        assert!(!model_uses_patch("gpt-oss-120b"));
        assert!(!model_uses_patch("claude-sonnet-4"));
        assert!(!tool_definition_allowed_for_model("apply_patch", "claude-sonnet-4"));
        assert!(tool_definition_allowed_for_model("edit", "claude-sonnet-4"));
        assert!(tool_definition_allowed_for_model("write", "claude-sonnet-4"));
        assert!(tool_definition_allowed_for_model("apply_patch", "gpt-5.2"));
        assert!(!tool_definition_allowed_for_model("edit", "gpt-5.2"));
        assert!(!tool_definition_allowed_for_model("write", "gpt-5.2"));
        assert!(tool_definition_allowed_for_model("read", "gpt-5.2"));
    }
}
