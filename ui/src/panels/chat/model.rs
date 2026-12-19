use crate::engine_api::permission::PermissionRequest;
use gpui_kit::SharedString;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionStep {
    pub label: SharedString,
    pub status: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessageView {
    pub id: String,
    pub role: ChatRole,
    pub content: SharedString,
    pub reasoning: Option<SharedString>,
    pub steps: Vec<ExecutionStep>,
    pub files: Vec<SharedString>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOptionView {
    pub label: SharedString,
    pub description: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingQuestionItem {
    pub id: String,
    pub header: SharedString,
    pub question: SharedString,
    pub options: Vec<QuestionOptionView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPermissionItem {
    pub id: String,
    pub permission: SharedString,
    pub patterns: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    pub provider_id: String,
    pub id: String,
    pub label: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashSuggestion {
    pub name: String,
    pub description: SharedString,
}

pub fn parse_ui_messages(raw: &[Value]) -> Vec<ChatMessageView> {
    raw.iter()
        .enumerate()
        .map(|(ix, m)| {
            let id = m
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("msg-{}", ix));
            let role = if m.get("role").and_then(|v| v.as_str()) == Some("user") {
                ChatRole::User
            } else {
                ChatRole::Assistant
            };
            let content = m
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    m.get("text")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| {
                    m.pointer("/error/message")
                        .or_else(|| m.get("error").and_then(|e| e.as_str().map(|_| e)))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .map(|s| {
                            if s.starts_with("Error from AI provider:") {
                                s.to_string()
                            } else {
                                format!("Error from AI provider: {}", s)
                            }
                        })
                })
                .unwrap_or_default();
            let reasoning = m
                .get("reasoning")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(SharedString::from);
            let steps = m
                .get("executionSteps")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| {
                            let label = s
                                .get("label")
                                .or_else(|| s.get("title"))
                                .or_else(|| s.get("name"))
                                .and_then(|v| v.as_str())?
                                .to_string();
                            let status = s
                                .get("status")
                                .and_then(|v| v.as_str())
                                .unwrap_or("done")
                                .to_string();
                            Some(ExecutionStep {
                                label: label.into(),
                                status: status.into(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let files = m
                .get("files")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| {
                            f.get("name")
                                .or_else(|| f.get("uri"))
                                .and_then(|v| v.as_str())
                                .map(|s| SharedString::from(s.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            ChatMessageView {
                id,
                role,
                content: content.into(),
                reasoning,
                steps,
                files,
            }
        })
        .collect()
}

pub fn parse_pending_questions(raw: &[Value]) -> Vec<PendingQuestionItem> {
    raw.iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            let first = item.get("questions")?.as_array()?.first()?;
            let header = first
                .get("header")
                .and_then(|v| v.as_str())
                .unwrap_or("Clarification Needed")
                .to_string();
            let question = first
                .get("question")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let options = first
                .get("options")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|opt| {
                            let label = opt.get("label")?.as_str()?.to_string();
                            let description = opt
                                .get("description")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            Some(QuestionOptionView {
                                label: label.into(),
                                description: description.into(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(PendingQuestionItem {
                id,
                header: header.into(),
                question: question.into(),
                options,
            })
        })
        .collect()
}

pub fn parse_pending_permissions(reqs: &[PermissionRequest]) -> Vec<PendingPermissionItem> {
    reqs.iter()
        .map(|r| PendingPermissionItem {
            id: r.id.clone(),
            permission: r.permission.clone().into(),
            patterns: r.patterns.join(", ").into(),
        })
        .collect()
}

pub fn detect_at_mention_query(text: &str) -> Option<String> {
    let token = text.split_whitespace().last()?;
    let query = token.strip_prefix('@')?;
    if query.contains('/') || query.contains('\\') {
        return None;
    }
    Some(query.to_lowercase())
}

pub fn detect_slash_query(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    if rest.contains(char::is_whitespace) {
        return None;
    }
    Some(rest.to_lowercase())
}

pub fn load_model_choices_from_settings(cfg: &Value, default_ref: &Value) -> Vec<ModelChoice> {
    let mut choices = Vec::new();
    if let Some(providers) = cfg.get("provider").and_then(|v| v.as_object()) {
        for (pid, entry) in providers {
            if let Some(models) = entry.get("models").and_then(|v| v.as_object()) {
                for (mid, mval) in models {
                    let name = mval
                        .get("name")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(mid);
                    choices.push(ModelChoice {
                        provider_id: pid.clone(),
                        id: mid.clone(),
                        label: format!("{}/{}", pid, name).into(),
                    });
                }
            }
        }
    }
    if choices.is_empty() {
        let pid = default_ref
            .get("providerID")
            .and_then(|v| v.as_str())
            .unwrap_or("antigravity")
            .to_string();
        let mid = default_ref
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("gemini-3.8-flash-low")
            .to_string();
        choices.push(ModelChoice {
            label: format!("{}/{}", pid, mid).into(),
            provider_id: pid,
            id: mid,
        });
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_ui_messages_extracts_error_fallback_when_content_missing() {
        let raw = vec![json!({
            "id": "m1",
            "role": "assistant",
            "content": "",
            "error": { "message": "{\"error\":{\"message\":\"Codex CLI credentials not found.\"}}" }
        })];
        let parsed = parse_ui_messages(&raw);
        assert_eq!(parsed.len(), 1);
        assert!(parsed[0].content.starts_with("Error from AI provider:"));
        assert!(parsed[0].content.contains("Codex CLI credentials not found."));
    }
}
