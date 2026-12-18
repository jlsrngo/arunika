#![allow(dead_code)]

use axum::{
    extract::Path as AxumPath,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use arunika_contracts::EventSink;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::oneshot;

use crate::host::EngineEventSink;
use crate::paths::gen_id;
use crate::session::session::EngineSessionState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionRule {
    pub permission: String,
    pub pattern: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionRequest {
    pub id: String,
    pub session_id: String,
    pub permission: String,
    pub patterns: Vec<String>,
    pub metadata: Value,
    pub always: Vec<String>,
    pub tool: Option<Value>,
}

pub struct PendingPermission {
    pub request: PermissionRequest,
    pub directory: String,
    pub reply_tx: Option<oneshot::Sender<PermissionReply>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionReply {
    pub reply: String,
    pub message: Option<String>,
}

pub struct EnginePermissionState {
    pending: Mutex<HashMap<String, PendingPermission>>,
    approved_rules: Mutex<HashMap<String, Vec<PermissionRule>>>,
}

impl Default for EnginePermissionState {
    fn default() -> Self {
        Self::new()
    }
}

impl EnginePermissionState {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            approved_rules: Mutex::new(HashMap::new()),
        }
    }

    pub fn shared() -> &'static Arc<Self> {
        static SHARED: OnceLock<Arc<EnginePermissionState>> = OnceLock::new();
        SHARED.get_or_init(|| Arc::new(Self::new()))
    }

    pub fn evaluate_for_session_with_config(
        &self,
        session_state: &EngineSessionState,
        session_id: &str,
        config_rules: &[PermissionRule],
        agent_rules: &[PermissionRule],
        permission: &str,
        pattern: &str,
    ) -> String {
        let defaults = default_ruleset();
        let ancestors = session_state.session_ancestor_ids(session_id);

        let (inherited_deny, approved) = if let Ok(g) = self.approved_rules.lock() {
            let mut inh = Vec::new();
            for anc in ancestors.iter().rev() {
                if let Some(rules) = g.get(anc) {
                    for r in rules {
                        if r.action == "deny" {
                            inh.push(r.clone());
                        }
                    }
                }
            }
            let app = g.get(session_id).cloned().unwrap_or_default();
            (inh, app)
        } else {
            (Vec::new(), Vec::new())
        };

        evaluate_rulesets(
            &[&defaults, config_rules, agent_rules, &inherited_deny, &approved],
            permission,
            pattern,
        )
    }

    pub fn grant_session_rules(&self, session_id: &str, rules: Vec<PermissionRule>) {
        if rules.is_empty() {
            return;
        }
        if let Ok(mut g) = self.approved_rules.lock() {
            g.entry(session_id.to_string()).or_default().extend(rules);
        }
    }

    pub fn clear_session_rules(&self, session_id: &str) {
        if let Ok(mut g) = self.approved_rules.lock() {
            g.remove(session_id);
        }
    }

    pub fn list_pending(&self) -> Vec<PermissionRequest> {
        self.pending
            .lock()
            .map(|g| g.values().map(|p| p.request.clone()).collect())
            .unwrap_or_default()
    }

    pub fn resolve_reply(
        &self,
        events: &dyn EventSink,
        req_id: &str,
        reply_str: &str,
        message: Option<String>,
    ) -> bool {
        let removed = self.pending.lock().ok().and_then(|mut g| g.remove(req_id));
        if let Some(mut pend) = removed {
            events.emit(
                &pend.directory,
                "permission.replied",
                json!({
                    "sessionID": pend.request.session_id,
                    "requestID": pend.request.id,
                    "reply": reply_str
                }),
            );
            if let Some(tx) = pend.reply_tx.take() {
                let _ = tx.send(PermissionReply {
                    reply: reply_str.to_string(),
                    message,
                });
            }
            true
        } else {
            false
        }
    }

    pub async fn ask_permission(
        &self,
        events: &dyn EventSink,
        session_state: &EngineSessionState,
        session_id: &str,
        permission: &str,
        patterns: Vec<String>,
        metadata: Value,
        workspace_dir: &str,
    ) -> Result<(), String> {
        self.ask_permission_with_rules_and_timeout(
            events,
            session_state,
            session_id,
            &[],
            permission,
            patterns,
            metadata,
            workspace_dir,
            std::time::Duration::from_secs(300),
        )
        .await
    }

    pub async fn ask_permission_with_rules(
        &self,
        events: &dyn EventSink,
        session_state: &EngineSessionState,
        session_id: &str,
        agent_rules: &[PermissionRule],
        permission: &str,
        patterns: Vec<String>,
        metadata: Value,
        workspace_dir: &str,
    ) -> Result<(), String> {
        self.ask_permission_with_rules_and_timeout(
            events,
            session_state,
            session_id,
            agent_rules,
            permission,
            patterns,
            metadata,
            workspace_dir,
            std::time::Duration::from_secs(300),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn ask_permission_with_rules_and_timeout(
        &self,
        events: &dyn EventSink,
        session_state: &EngineSessionState,
        session_id: &str,
        agent_rules: &[PermissionRule],
        permission: &str,
        patterns: Vec<String>,
        metadata: Value,
        workspace_dir: &str,
        timeout: std::time::Duration,
    ) -> Result<(), String> {
        let config_rules = config_rules_for_workspace(workspace_dir);
        let mut needs_ask = false;
        for pat in &patterns {
            let action = self.evaluate_for_session_with_config(
                session_state,
                session_id,
                &config_rules,
                agent_rules,
                permission,
                pat,
            );
            if action == "deny" {
                return Err(format!("Permission denied by rule for pattern '{}'", pat));
            }
            if action == "ask" {
                needs_ask = true;
            }
        }

        if !needs_ask {
            return Ok(());
        }

        let req_id = gen_id("perm");
        let req = PermissionRequest {
            id: req_id.clone(),
            session_id: session_id.to_string(),
            permission: permission.to_string(),
            patterns: patterns.clone(),
            metadata,
            always: patterns.clone(),
            tool: None,
        };

        let (tx, rx) = oneshot::channel();
        if let Ok(mut g) = self.pending.lock() {
            g.insert(
                req_id.clone(),
                PendingPermission {
                    request: req.clone(),
                    directory: workspace_dir.to_string(),
                    reply_tx: Some(tx),
                },
            );
        }

        events.emit(
            workspace_dir,
            "permission.asked",
            serde_json::to_value(&req).unwrap_or_default(),
        );

        let reply = tokio::time::timeout(timeout, rx).await;
        if let Ok(mut g) = self.pending.lock() {
            g.remove(&req_id);
        }

        match reply {
            Ok(Ok(rep)) => {
                if rep.reply == "reject" {
                    Err(rep
                        .message
                        .unwrap_or_else(|| "Permission rejected by user".to_string()))
                } else {
                    if rep.reply == "always" {
                        let rules = patterns
                            .into_iter()
                            .map(|pat| PermissionRule {
                                permission: permission.to_string(),
                                pattern: pat,
                                action: "allow".to_string(),
                            })
                            .collect();
                        self.grant_session_rules(session_id, rules);
                    }
                    Ok(())
                }
            }
            _ => Err("Permission request timed out".to_string()),
        }
    }
}

pub fn default_ruleset() -> Vec<PermissionRule> {
    vec![
        PermissionRule {
            permission: "*".to_string(),
            pattern: "*".to_string(),
            action: "allow".to_string(),
        },
        PermissionRule {
            permission: "doom_loop".to_string(),
            pattern: "*".to_string(),
            action: "ask".to_string(),
        },
        PermissionRule {
            permission: "external_directory".to_string(),
            pattern: "*".to_string(),
            action: "ask".to_string(),
        },
        PermissionRule {
            permission: "read".to_string(),
            pattern: "*.env".to_string(),
            action: "ask".to_string(),
        },
        PermissionRule {
            permission: "read".to_string(),
            pattern: "*.env.*".to_string(),
            action: "ask".to_string(),
        },
        PermissionRule {
            permission: "read".to_string(),
            pattern: "*.env.example".to_string(),
            action: "allow".to_string(),
        },
        PermissionRule {
            permission: "bash".to_string(),
            pattern: "*".to_string(),
            action: "ask".to_string(),
        },
    ]
}

pub fn router() -> Router {
    Router::new()
        .route("/api/permission", get(handle_permission_list))
        .route("/permission", get(handle_permission_list))
        .route(
            "/api/permission/:reqId/reply",
            post(handle_permission_reply_global),
        )
        .route(
            "/permission/:reqId/reply",
            post(handle_permission_reply_global),
        )
        .route(
            "/api/session/:id/permission",
            post(handle_session_permission_respond),
        )
        .route(
            "/session/:id/permission",
            post(handle_session_permission_respond),
        )
        .route(
            "/api/session/:id/permissions/:permissionID",
            post(handle_session_permission_respond),
        )
        .route(
            "/session/:id/permissions/:permissionID",
            post(handle_session_permission_respond),
        )
}

pub fn wildcard_match(pattern: &str, target: &str) -> bool {
    if pattern == "*" || pattern.is_empty() {
        return true;
    }

    let norm_pattern = pattern.replace('\\', "/");
    let norm_target = target.replace('\\', "/");

    let mut regex_body = String::with_capacity(norm_pattern.len() * 2);
    for ch in norm_pattern.chars() {
        match ch {
            '*' => regex_body.push_str(".*"),
            '?' => regex_body.push('.'),
            '.' | '+' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\' => {
                regex_body.push('\\');
                regex_body.push(ch);
            }
            _ => regex_body.push(ch),
        }
    }

    let full_regex = if let Some(prefix) = regex_body.strip_suffix(" .*") {
        format!("^{}(?: .*)?$", prefix)
    } else {
        format!("^{}$", regex_body)
    };

    regex::RegexBuilder::new(&full_regex)
        .case_insensitive(cfg!(windows))
        .dot_matches_new_line(true)
        .build()
        .map(|re| re.is_match(&norm_target))
        .unwrap_or(false)
}

pub fn evaluate_rulesets(
    rulesets: &[&[PermissionRule]],
    permission: &str,
    pattern: &str,
) -> String {
    for rules in rulesets.iter().rev() {
        for rule in rules.iter().rev() {
            if wildcard_match(&rule.permission, permission)
                && wildcard_match(&rule.pattern, pattern)
            {
                return rule.action.clone();
            }
        }
    }
    "allow".to_string()
}

pub fn evaluate_for_session(
    session_id: &str,
    agent_rules: &[PermissionRule],
    permission: &str,
    pattern: &str,
) -> String {
    evaluate_for_session_with_config(session_id, &[], agent_rules, permission, pattern)
}

pub fn evaluate_for_session_with_config(
    session_id: &str,
    config_rules: &[PermissionRule],
    agent_rules: &[PermissionRule],
    permission: &str,
    pattern: &str,
) -> String {
    EnginePermissionState::shared().evaluate_for_session_with_config(
        EngineSessionState::shared(),
        session_id,
        config_rules,
        agent_rules,
        permission,
        pattern,
    )
}

fn expand_permission_pattern(pattern: &str) -> String {
    let home = crate::paths::home_dir().to_string_lossy().replace('\\', "/");
    if pattern == "~" {
        return home;
    }
    if let Some(rest) = pattern.strip_prefix("~/") {
        return format!("{}/{}", home, rest);
    }
    if pattern == "$HOME" {
        return home;
    }
    if let Some(rest) = pattern.strip_prefix("$HOME") {
        return format!("{}{}", home, rest);
    }
    pattern.to_string()
}

pub fn rules_from_config(permission_val: &Value) -> Vec<PermissionRule> {
    let mut rules = Vec::new();
    if let Some(action) = permission_val.as_str() {
        rules.push(PermissionRule {
            permission: "*".to_string(),
            pattern: "*".to_string(),
            action: action.to_string(),
        });
        return rules;
    }
    if let Some(map) = permission_val.as_object() {
        for (perm, val) in map {
            if let Some(action) = val.as_str() {
                rules.push(PermissionRule {
                    permission: perm.clone(),
                    pattern: "*".to_string(),
                    action: action.to_string(),
                });
            } else if let Some(pat_map) = val.as_object() {
                for (pat, act_val) in pat_map {
                    if let Some(action) = act_val.as_str() {
                        rules.push(PermissionRule {
                            permission: perm.clone(),
                            pattern: expand_permission_pattern(pat),
                            action: action.to_string(),
                        });
                    }
                }
            }
        }
    }
    rules
}

fn merge_permission_json(base: &mut Value, overlay: &Value) {
    match (base, overlay) {
        (Value::Object(base_map), Value::Object(overlay_map)) => {
            for (k, v) in overlay_map {
                match base_map.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        merge_permission_json(existing, v);
                    }
                    _ => {
                        base_map.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

pub fn config_rules_for_workspace(workspace_dir: &str) -> Vec<PermissionRule> {
    let mut cfg = serde_json::json!({});
    let base_candidates = [
        crate::paths::arunika_config_dir().join("arunika.json"),
        crate::paths::home_dir().join(".arunika").join("arunika.json"),
    ];
    for p in base_candidates {
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Some(parsed) = crate::provider::config::parse_config_text(&raw, p.parent()) {
                if parsed.is_object() {
                    merge_permission_json(&mut cfg, &parsed);
                    break;
                }
            }
        }
    }
    if !workspace_dir.trim().is_empty() {
        let root = std::path::Path::new(workspace_dir);
        let overlays = [
            root.join("opencode.json"),
            root.join(".opencode").join("opencode.json"),
            root.join("arunika.json"),
            root.join(".arunika").join("arunika.json"),
        ];
        for p in overlays {
            if let Ok(raw) = std::fs::read_to_string(&p) {
                if let Some(parsed) = crate::provider::config::parse_config_text(&raw, p.parent()) {
                    if parsed.is_object() {
                        merge_permission_json(&mut cfg, &parsed);
                    }
                }
            }
        }
    }
    cfg.get("permission")
        .map(rules_from_config)
        .unwrap_or_default()
}

pub fn evaluate(permission: &str, pattern: &str) -> String {
    let defaults = default_ruleset();
    evaluate_rulesets(&[&defaults], permission, pattern)
}

pub fn clear_session_rules(session_id: &str) {
    EnginePermissionState::shared().clear_session_rules(session_id);
}

pub async fn ask_permission(
    session_id: &str,
    permission: &str,
    patterns: Vec<String>,
    metadata: Value,
    workspace_dir: &str,
) -> Result<(), String> {
    EnginePermissionState::shared()
        .ask_permission(
            &EngineEventSink::default(),
            EngineSessionState::shared(),
            session_id,
            permission,
            patterns,
            metadata,
            workspace_dir,
        )
        .await
}

pub async fn ask_permission_with_rules(
    session_id: &str,
    agent_rules: &[PermissionRule],
    permission: &str,
    patterns: Vec<String>,
    metadata: Value,
    workspace_dir: &str,
) -> Result<(), String> {
    EnginePermissionState::shared()
        .ask_permission_with_rules(
            &EngineEventSink::default(),
            EngineSessionState::shared(),
            session_id,
            agent_rules,
            permission,
            patterns,
            metadata,
            workspace_dir,
        )
        .await
}

async fn handle_permission_list(rt: Option<Extension<Arc<crate::EngineRuntime>>>) -> Response {
    let list = match rt {
        Some(Extension(r)) => r.permissions.list_pending(),
        None => EnginePermissionState::shared().list_pending(),
    };
    Json(json!({ "data": list })).into_response()
}

async fn handle_permission_reply_global(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(req_id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let reply_str = body
        .get("reply")
        .and_then(|v| v.as_str())
        .unwrap_or("once");
    let message = body
        .get("message")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    match rt {
        Some(Extension(r)) => {
            r.permissions
                .resolve_reply(r.events.as_ref(), &req_id, reply_str, message);
        }
        None => {
            EnginePermissionState::shared().resolve_reply(
                &EngineEventSink::default(),
                &req_id,
                reply_str,
                message,
            );
        }
    }
    Json(json!(true)).into_response()
}

pub async fn handle_session_permission_respond(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(_sid): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let req_id = body
        .get("requestID")
        .or_else(|| body.get("id"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    handle_permission_reply_global(rt, AxumPath(req_id.to_string()), Json(body)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rules_from_config_overrides_defaults() {
        let cfg_rules = rules_from_config(&json!({
            "bash": "allow",
            "edit": {
                "*.lock": "deny"
            }
        }));
        let defaults = default_ruleset();
        assert_eq!(
            evaluate_rulesets(&[&defaults, &cfg_rules], "bash", "npm test"),
            "allow"
        );
        assert_eq!(
            evaluate_rulesets(&[&defaults, &cfg_rules], "edit", "Cargo.lock"),
            "deny"
        );
        assert_eq!(
            evaluate_rulesets(&[&defaults, &cfg_rules], "edit", "src/main.rs"),
            "allow"
        );
    }

    #[test]
    fn test_permission_pattern_expands_home_tilde() {
        let expanded = expand_permission_pattern("~/secrets/*");
        let home = crate::paths::home_dir().to_string_lossy().replace('\\', "/");
        assert_eq!(expanded, format!("{}/secrets/*", home));
        assert_eq!(expand_permission_pattern("~"), home);
        assert_eq!(
            expand_permission_pattern("$HOME/keys/**"),
            format!("{}/keys/**", home)
        );
        assert_eq!(expand_permission_pattern("src/**"), "src/**");

        let rules = rules_from_config(&json!({
            "read": {
                "~/private/*": "deny",
                "$HOME/.ssh/*": "ask"
            }
        }));
        assert_eq!(
            evaluate_rulesets(&[&rules], "read", &format!("{}/private/a.txt", home)),
            "deny"
        );
        assert_eq!(
            evaluate_rulesets(&[&rules], "read", &format!("{}/.ssh/id_rsa", home)),
            "ask"
        );
    }

    #[tokio::test]
    async fn test_permission_state_isolates_rules_and_cleans_up_timeouts() {
        let state_a = EnginePermissionState::new();
        let state_b = EnginePermissionState::new();
        let sess_a = EngineSessionState::in_memory();
        let sess_b = EngineSessionState::in_memory();
        let sink = EngineEventSink::default();

        state_a.grant_session_rules(
            "ses_1",
            vec![PermissionRule {
                permission: "bash".to_string(),
                pattern: "*".to_string(),
                action: "allow".to_string(),
            }],
        );
        assert_eq!(
            state_a.evaluate_for_session_with_config(&sess_a, "ses_1", &[], &[], "bash", "dir"),
            "allow"
        );
        assert_eq!(
            state_b.evaluate_for_session_with_config(&sess_b, "ses_1", &[], &[], "bash", "dir"),
            "ask"
        );

        let timed_out = state_b
            .ask_permission_with_rules_and_timeout(
                &sink,
                &sess_b,
                "ses_1",
                &[],
                "bash",
                vec!["dir".to_string()],
                json!({}),
                "",
                std::time::Duration::from_millis(15),
            )
            .await;
        assert!(timed_out.is_err());
        assert!(state_b.list_pending().is_empty());
    }
}
