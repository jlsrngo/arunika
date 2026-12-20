use arunika_contracts::memory::{
    apply_memory_mutation, dedup_key, load_agents_md_corpus, memory_file_path,
    normalize_entry_text, workspace_arunika_dir, MemoryTarget, AGENTS_PROPOSALS_FILE_NAME,
    CANDIDATES_FILE_NAME, MEMORY_ENTRY_MAX_CHARS,
};
use arunika_contracts::paths::{gen_id, now_ms};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PROMOTION_SESSION_THRESHOLD: usize = 3;
pub const AGENTS_PROPOSAL_COUNT_THRESHOLD: usize = 5;
pub const CANDIDATE_DECAY_MS: u64 = 30 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateRecord {
    pub key: String,
    pub text: String,
    pub target: String,
    pub count: usize,
    pub sessions: Vec<String>,
    pub last_seen_ms: u64,
    pub promoted: bool,
    pub explicit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentsProposal {
    pub id: String,
    pub key: String,
    pub text: String,
    pub source_target: String,
    pub created_at_ms: u64,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateOutcome {
    Ignored,
    Recorded { count: usize, distinct_sessions: usize },
    Promoted { target: MemoryTarget, entry: String, proposed_agents: bool },
    SkippedDuplicate,
}

fn candidates_path(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(CANDIDATES_FILE_NAME)
}

fn proposals_path(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(AGENTS_PROPOSALS_FILE_NAME)
}

fn read_jsonl<T: for<'de> Deserialize<'de>>(path: &Path) -> Vec<T> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                None
            } else {
                serde_json::from_str::<T>(trimmed).ok()
            }
        })
        .collect()
}

fn write_jsonl<T: Serialize>(path: &Path, items: &[T]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut buf = String::new();
    for item in items {
        let line = serde_json::to_string(item).map_err(|e| e.to_string())?;
        buf.push_str(&line);
        buf.push('\n');
    }
    std::fs::write(path, buf).map_err(|e| e.to_string())
}

fn classify_target(text: &str) -> MemoryTarget {
    let lower = text.to_ascii_lowercase();
    let user_hints = [
        "bahasa",
        "indonesia",
        "english",
        "singkat",
        "concise",
        "tone",
        "gaya",
        "jangan panggil",
        "jawab",
        "reply",
        "format jawaban",
        "prefer",
    ];
    if user_hints.iter().any(|h| lower.contains(h)) {
        MemoryTarget::User
    } else {
        MemoryTarget::Workspace
    }
}

pub fn detect_explicit_correction(user_text: &str) -> Option<(MemoryTarget, String)> {
    let trimmed = user_text.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let prefixes = [
        "ingat:",
        "ingat ",
        "remember:",
        "remember that ",
        "mulai sekarang",
        "from now on",
        "selalu ",
        "always ",
        "jangan ",
        "never ",
        "tolong ingat",
        "catat:",
    ];
    let matched = prefixes.iter().any(|p| lower.starts_with(p));
    if !matched {
        return None;
    }
    let cleaned = normalize_entry_text(
        trimmed
            .trim_start_matches("ingat:")
            .trim_start_matches("Ingat:")
            .trim_start_matches("INGAT:")
            .trim_start_matches("remember:")
            .trim_start_matches("Remember:")
            .trim_start_matches("catat:")
            .trim_start_matches("Catat:"),
    );
    if cleaned.chars().count() < 10 || cleaned.chars().count() > MEMORY_ENTRY_MAX_CHARS {
        return None;
    }
    Some((classify_target(&cleaned), cleaned))
}

pub fn load_candidates(workspace_dir: &str) -> Vec<CandidateRecord> {
    if workspace_dir.trim().is_empty() {
        return Vec::new();
    }
    read_jsonl(&candidates_path(workspace_dir))
}

pub fn list_agents_proposals(workspace_dir: &str) -> Vec<AgentsProposal> {
    if workspace_dir.trim().is_empty() {
        return Vec::new();
    }
    read_jsonl(&proposals_path(workspace_dir))
}

fn queue_agents_proposal(workspace_dir: &str, key: &str, text: &str, source_target: &str) -> bool {
    let path = proposals_path(workspace_dir);
    let mut items: Vec<AgentsProposal> = read_jsonl(&path);
    if items.iter().any(|p| p.key == key) {
        return false;
    }
    items.push(AgentsProposal {
        id: gen_id("prop"),
        key: key.to_string(),
        text: text.to_string(),
        source_target: source_target.to_string(),
        created_at_ms: now_ms(),
        status: "pending".to_string(),
    });
    write_jsonl(&path, &items).is_ok()
}

pub fn record_candidate_signal(
    workspace_dir: &str,
    session_id: &str,
    target: MemoryTarget,
    raw_text: &str,
    explicit: bool,
    ts_ms: u64,
) -> CandidateOutcome {
    if workspace_dir.trim().is_empty() {
        return CandidateOutcome::Ignored;
    }
    let cleaned = normalize_entry_text(raw_text);
    if cleaned.chars().count() < 10 || cleaned.chars().count() > MEMORY_ENTRY_MAX_CHARS {
        return CandidateOutcome::Ignored;
    }
    let key = dedup_key(&cleaned);
    if key.len() < 8 {
        return CandidateOutcome::Ignored;
    }

    let c_path = candidates_path(workspace_dir);
    let mut records: Vec<CandidateRecord> = read_jsonl(&c_path);
    records.retain(|r| {
        r.promoted
            || r.count >= PROMOTION_SESSION_THRESHOLD
            || ts_ms.saturating_sub(r.last_seen_ms) <= CANDIDATE_DECAY_MS
    });

    let idx = if let Some(pos) = records.iter().position(|r| r.key == key) {
        let rec = &mut records[pos];
        rec.count = rec.count.saturating_add(1);
        rec.last_seen_ms = ts_ms;
        rec.explicit = rec.explicit || explicit;
        if !session_id.trim().is_empty() && !rec.sessions.iter().any(|s| s == session_id) {
            rec.sessions.push(session_id.to_string());
        }
        pos
    } else {
        let sessions = if session_id.trim().is_empty() {
            Vec::new()
        } else {
            vec![session_id.to_string()]
        };
        records.push(CandidateRecord {
            key: key.clone(),
            text: cleaned.clone(),
            target: target.as_str().to_string(),
            count: 1,
            sessions,
            last_seen_ms: ts_ms,
            promoted: false,
            explicit,
        });
        records.len() - 1
    };

    let should_promote = {
        let rec = &records[idx];
        !rec.promoted && (rec.explicit || rec.sessions.len() >= PROMOTION_SESSION_THRESHOLD)
    };
    let should_propose_agents = records[idx].count >= AGENTS_PROPOSAL_COUNT_THRESHOLD;
    let rec_text = records[idx].text.clone();
    let rec_target = MemoryTarget::parse(&records[idx].target).unwrap_or(target);
    let rec_count = records[idx].count;
    let rec_sessions = records[idx].sessions.len();

    let mut outcome = CandidateOutcome::Recorded {
        count: rec_count,
        distinct_sessions: rec_sessions,
    };

    if should_promote {
        if let Ok(mem_path) = memory_file_path(workspace_dir, rec_target) {
            let agents_text = load_agents_md_corpus(workspace_dir);
            match apply_memory_mutation(
                &mem_path,
                rec_target,
                &agents_text,
                "add",
                Some(&rec_text),
                None,
            ) {
                Ok(_) => {
                    records[idx].promoted = true;
                    let proposed_agents = if should_propose_agents {
                        queue_agents_proposal(workspace_dir, &key, &rec_text, rec_target.as_str())
                    } else {
                        false
                    };
                    outcome = CandidateOutcome::Promoted {
                        target: rec_target,
                        entry: rec_text.clone(),
                        proposed_agents,
                    };
                }
                Err(e) if e.contains("Duplicate skipped") => {
                    records[idx].promoted = true;
                    outcome = CandidateOutcome::SkippedDuplicate;
                }
                Err(_) => {}
            }
        }
    } else if records[idx].promoted && should_propose_agents {
        let _ = queue_agents_proposal(workspace_dir, &key, &rec_text, rec_target.as_str());
    }

    let _ = write_jsonl(&c_path, &records);
    outcome
}

pub fn observe_user_turn_for_memory(
    workspace_dir: &str,
    session_id: &str,
    user_prompt: &str,
) -> CandidateOutcome {
    let Some((target, cleaned)) = detect_explicit_correction(user_prompt) else {
        return CandidateOutcome::Ignored;
    };
    record_candidate_signal(workspace_dir, session_id, target, &cleaned, true, now_ms())
}

pub fn resolve_agents_proposal(
    workspace_dir: &str,
    proposal_id: &str,
    approve: bool,
) -> Result<String, String> {
    if workspace_dir.trim().is_empty() {
        return Err("workspace_not_set".to_string());
    }
    let path = proposals_path(workspace_dir);
    let mut items: Vec<AgentsProposal> = read_jsonl(&path);
    let Some(pos) = items.iter().position(|p| p.id == proposal_id) else {
        return Err(format!("Proposal not found: {}", proposal_id));
    };
    let text = items[pos].text.clone();
    if approve {
        let agents_path = Path::new(workspace_dir).join("AGENTS.md");
        let mut doc = std::fs::read_to_string(&agents_path).unwrap_or_default();
        let entry = format!("- {}", normalize_entry_text(&text));
        if !doc.to_lowercase().contains(&dedup_key(&text)) {
            if !doc.contains("## Learned Rules") {
                if !doc.trim().is_empty() {
                    if !doc.ends_with('\n') {
                        doc.push('\n');
                    }
                    doc.push('\n');
                }
                doc.push_str("## Learned Rules\n");
            } else if !doc.ends_with('\n') {
                doc.push('\n');
            }
            doc.push_str(&format!("{}\n", entry));
            std::fs::write(&agents_path, doc).map_err(|e| e.to_string())?;
        }
        items[pos].status = "approved".to_string();
        write_jsonl(&path, &items)?;
        Ok(format!("Approved and appended rule to AGENTS.md: {}", text))
    } else {
        items[pos].status = "dismissed".to_string();
        write_jsonl(&path, &items)?;
        Ok("Proposal dismissed.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ws(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("arunika-cand-{}-{}", tag, now_ms()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn promotes_after_three_distinct_sessions_not_same_session() {
        let ws = temp_ws("sessions");
        let ws_str = ws.to_string_lossy().to_string();
        let base_ts = 1_797_000_000_000u64;

        for _ in 0..4 {
            let o = record_candidate_signal(
                &ws_str,
                "ses_same",
                MemoryTarget::Workspace,
                "Include subtotal formula row on invoices.",
                false,
                base_ts,
            );
            assert!(matches!(o, CandidateOutcome::Recorded { .. }));
        }
        assert!(!ws.join(".arunika").join("MEMORY.md").exists());

        let _ = record_candidate_signal(
            &ws_str,
            "ses_2",
            MemoryTarget::Workspace,
            "Include subtotal formula row on invoices.",
            false,
            base_ts + 1000,
        );
        let promoted = record_candidate_signal(
            &ws_str,
            "ses_3",
            MemoryTarget::Workspace,
            "Include subtotal formula row on invoices.",
            false,
            base_ts + 2000,
        );
        assert!(matches!(promoted, CandidateOutcome::Promoted { .. }));
        let mem = std::fs::read_to_string(ws.join(".arunika").join("MEMORY.md")).unwrap();
        assert!(mem.contains("subtotal formula row"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn prunes_stale_unpromoted_candidates_after_thirty_days() {
        let ws = temp_ws("decay");
        let ws_str = ws.to_string_lossy().to_string();
        let old_ts = 1_700_000_000_000u64;

        let _ = record_candidate_signal(
            &ws_str,
            "ses_old",
            MemoryTarget::Workspace,
            "Temporary experiment note one.",
            false,
            old_ts,
        );
        let _ = record_candidate_signal(
            &ws_str,
            "ses_new",
            MemoryTarget::Workspace,
            "Active current note two.",
            false,
            old_ts + CANDIDATE_DECAY_MS + 10_000,
        );
        let cands = load_candidates(&ws_str);
        assert_eq!(cands.len(), 1);
        assert!(cands[0].text.contains("Active current note two"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn detects_explicit_correction_and_resolves_agents_proposal() {
        let detected = detect_explicit_correction("Ingat: selalu balas singkat dalam bahasa Indonesia.");
        assert_eq!(detected.as_ref().map(|(t, _)| *t), Some(MemoryTarget::User));

        let ws = temp_ws("prop");
        let ws_str = ws.to_string_lossy().to_string();
        let ts = now_ms();
        for i in 0..5 {
            let _ = record_candidate_signal(
                &ws_str,
                &format!("ses_{}", i),
                MemoryTarget::Workspace,
                "Verify workbook totals before saving reports.",
                false,
                ts + i,
            );
        }
        let props = list_agents_proposals(&ws_str);
        assert_eq!(props.len(), 1);
        assert_eq!(props[0].status, "pending");

        let msg = resolve_agents_proposal(&ws_str, &props[0].id, true).unwrap();
        assert!(msg.contains("AGENTS.md"));
        let agents_txt = std::fs::read_to_string(ws.join("AGENTS.md")).unwrap();
        assert!(agents_txt.contains("Verify workbook totals before saving reports."));
        let _ = std::fs::remove_dir_all(&ws);
    }
}
