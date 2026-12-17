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

const BUILD_RULES: &[AgentRule] = &[];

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
            prompt: Some(include_str!("prompt/plan.txt")),
            permission_rules: PLAN_RULES,
            steps: 25,
        },
        "general" => AgentInfo {
            name: "general",
            description: "General-purpose agent for researching complex questions and executing multi-step tasks.",
            mode: AgentMode::Subagent,
            prompt: None,
            permission_rules: GENERAL_RULES,
            steps: 25,
        },
        "explore" => AgentInfo {
            name: "explore",
            description: "Fast agent specialized for exploring files and searching contents.",
            mode: AgentMode::Subagent,
            prompt: Some(include_str!("prompt/explore.txt")),
            permission_rules: EXPLORE_RULES,
            steps: 25,
        },
        _ => AgentInfo {
            name: "build",
            description: "Default primary agent with full tool access.",
            mode: AgentMode::Primary,
            prompt: None,
            permission_rules: BUILD_RULES,
            steps: 25,
        },
    }
}

pub fn list_agents() -> Vec<AgentInfo> {
    vec![
        get_agent("build"),
        get_agent("plan"),
        get_agent("general"),
        get_agent("explore"),
    ]
}

pub fn select_model_prompt(provider_id: &str, model_id: &str) -> &'static str {
    let p = provider_id.to_lowercase();
    let m = model_id.to_lowercase();

    if m.contains("claude") || p.contains("anthropic") {
        include_str!("prompt/anthropic.txt")
    } else if m.contains("codex") {
        include_str!("prompt/codex.txt")
    } else if m.contains("gpt-5") || (p.contains("copilot") && m.contains("gpt")) {
        include_str!("prompt/copilot-gpt-5.txt")
    } else if m.contains("gpt-") || m.contains("o1") || m.contains("o3") || m.contains("o4") {
        include_str!("prompt/gpt.txt")
    } else if m.contains("gemini") {
        include_str!("prompt/gemini.txt")
    } else if m.contains("kimi") {
        include_str!("prompt/kimi.txt")
    } else if m.contains("trinity") {
        include_str!("prompt/trinity.txt")
    } else if m.contains("llama") || m.contains("meta") {
        include_str!("prompt/meta.txt")
    } else if m.contains("beast") {
        include_str!("prompt/beast.txt")
    } else {
        include_str!("prompt/default.txt")
    }
}

pub fn plan_reminder_for_turn(
    agent_name: &str,
    prev_agent: Option<&str>,
    provider_id: &str,
    model_id: &str,
) -> Option<&'static str> {
    if agent_name == "plan" {
        let p = provider_id.to_lowercase();
        let m = model_id.to_lowercase();
        if m.contains("claude") || p.contains("anthropic") {
            Some(include_str!("prompt/plan-reminder-anthropic.txt"))
        } else {
            Some(include_str!("prompt/plan-mode.txt"))
        }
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
        assert!(!select_model_prompt("anthropic", "claude-sonnet-4").is_empty());
        assert!(!select_model_prompt("google", "gemini-2.5-pro").is_empty());
        assert!(plan_reminder_for_turn("plan", None, "google", "gemini-2.5-pro").is_some());
        assert!(plan_reminder_for_turn("build", Some("plan"), "google", "gemini-2.5-pro").is_some());
        assert!(plan_reminder_for_turn("build", Some("build"), "google", "gemini-2.5-pro").is_none());
    }
}
