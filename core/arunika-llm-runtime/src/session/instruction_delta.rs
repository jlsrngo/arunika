use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub fn hash_instruction(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub struct InstructionDelta {
    pub hashes: BTreeMap<String, String>,
    pub updates: Vec<(String, String)>,
    pub removed: Vec<String>,
}

pub fn compute_instruction_delta(
    current: &BTreeMap<String, String>,
    previous: &BTreeMap<String, String>,
) -> InstructionDelta {
    let mut hashes = BTreeMap::new();
    let mut updates = Vec::new();
    let mut removed = Vec::new();

    for (key, value) in current {
        let h = hash_instruction(value);
        if previous.get(key).map(|s| s.as_str()) != Some(h.as_str()) {
            updates.push((key.clone(), value.clone()));
        }
        hashes.insert(key.clone(), h);
    }

    for key in previous.keys() {
        if !current.contains_key(key) {
            removed.push(key.clone());
        }
    }

    InstructionDelta {
        hashes,
        updates,
        removed,
    }
}

pub fn format_instruction_delta(delta: &InstructionDelta) -> Option<String> {
    if delta.updates.is_empty() && delta.removed.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for (key, value) in &delta.updates {
        parts.push(format!("<instruction-update key=\"{}\">\n{}\n</instruction-update>", key, value));
    }
    for key in &delta.removed {
        parts.push(format!(
            "<instruction-removed key=\"{}\">Previously loaded {} instructions no longer apply.</instruction-removed>",
            key, key
        ));
    }
    Some(parts.join("\n\n"))
}

pub fn agent_transition_text(current_agent: &str, prev_agent: Option<&str>) -> Option<String> {
    let cur = current_agent.trim().to_ascii_lowercase();
    let prev = prev_agent.map(|s| s.trim().to_ascii_lowercase());
    match (prev.as_deref(), cur.as_str()) {
        (Some("plan"), "plan") => None,
        (_, "plan") => Some(format!(
            "You are now the {} agent. Follow plan-mode instructions while you are the {} agent: stay strictly read-only until the user switches back to build mode.",
            cur, cur
        )),
        (Some("plan"), next) => Some(format!(
            "You are no longer the plan agent. Stop following the plan-mode read-only constraints. Keep following anything the user asked for as the {} agent.",
            next
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_instruction_delta_detects_changes_and_removals() {
        let mut prev_vals = BTreeMap::new();
        prev_vals.insert("core/date".to_string(), "2026-12-20".to_string());
        prev_vals.insert("core/memory".to_string(), "old note".to_string());
        let first = compute_instruction_delta(&prev_vals, &BTreeMap::new());
        assert_eq!(first.updates.len(), 2);
        assert!(first.removed.is_empty());

        let mut next_vals = BTreeMap::new();
        next_vals.insert("core/date".to_string(), "2026-12-20".to_string());
        let second = compute_instruction_delta(&next_vals, &first.hashes);
        assert!(second.updates.is_empty());
        assert_eq!(second.removed, vec!["core/memory".to_string()]);
        let rendered = format_instruction_delta(&second).unwrap();
        assert!(rendered.contains("instruction-removed"));
    }

    #[test]
    fn test_agent_transition_text_emits_enter_and_leave() {
        assert!(agent_transition_text("plan", None).unwrap().contains("now the plan agent"));
        assert!(agent_transition_text("plan", Some("plan")).is_none());
        assert!(agent_transition_text("build", Some("plan")).unwrap().contains("no longer the plan agent"));
        assert!(agent_transition_text("build", Some("build")).is_none());
    }
}
