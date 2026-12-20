#![allow(dead_code, unused_imports)]

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use arunika_contracts::memory::{
    extract_learned_section_lines, replace_learned_section,
};
pub use arunika_contracts::memory::{
    clip_with_budget, global_memories_dir, read_bounded_memory_file, KNOWLEDGE_INDEX_CHAR_BUDGET,
    LEGACY_ARUNIKA_MD_NAME, MEMORY_MD_NAME, SOUL_CHAR_BUDGET, SOUL_MD_NAME,
    USER_MEMORY_CHAR_BUDGET, USER_MD_NAME, WORKSPACE_MEMORY_CHAR_BUDGET,
};
use arunika_contracts::WorkspaceContextAccess;
use serde_json::Value;

pub const CORRECTIONS_FILE_NAME: &str = "user-corrections.jsonl";

pub fn get_soul_prompt_from(memories_dir: &Path) -> Option<String> {
    read_bounded_memory_file(&memories_dir.join(SOUL_MD_NAME), SOUL_CHAR_BUDGET)
}

pub fn get_soul_prompt() -> Option<String> {
    get_soul_prompt_from(&global_memories_dir())
}

pub fn get_user_memory_from(memories_dir: &Path) -> Option<String> {
    read_bounded_memory_file(&memories_dir.join(USER_MD_NAME), USER_MEMORY_CHAR_BUDGET)
}

pub fn get_user_memory() -> Option<String> {
    get_user_memory_from(&global_memories_dir())
}

pub fn format_knowledge_index(active_kn: &[Value], max_chars: usize) -> Option<String> {
    if active_kn.is_empty() || max_chars == 0 {
        return None;
    }
    let mut lines = Vec::new();
    let mut used = 0usize;
    let total = active_kn.len();
    for (idx, n) in active_kn.iter().take(24).enumerate() {
        let title = n
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Note");
        let line = format!("- {}", title);
        let cost = line.chars().count() + 1;
        if used + cost > max_chars {
            let remaining = total.saturating_sub(idx);
            if remaining > 0 {
                lines.push(format!("- (+{} more notes)", remaining));
            }
            break;
        }
        used += cost;
        lines.push(line);
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

pub fn infer_domain(extensions: &[&str]) -> String {
    let mut types = Vec::new();
    let has_sheet = extensions.iter().any(|&e| e == ".xlsx" || e == ".xls" || e == ".csv");
    let has_doc = extensions.iter().any(|&e| e == ".docx" || e == ".doc" || e == ".pdf");
    let has_note = extensions.iter().any(|&e| e == ".txt" || e == ".md");

    if has_sheet {
        types.push("Spreadsheets & Tabular Data");
    }
    if has_doc {
        types.push("Documents & Reports");
    }
    if has_note && !has_sheet && !has_doc {
        types.push("Text Notes & Markdown");
    }

    if types.is_empty() {
        "General Document Workspace".to_string()
    } else {
        types.join(" | ")
    }
}

pub fn derive_syntax_invariants(extensions: &[&str]) -> Vec<String> {
    let mut inv = Vec::new();
    let has_sheet = extensions.iter().any(|&e| e == ".xlsx" || e == ".xls" || e == ".csv");
    let has_doc = extensions.iter().any(|&e| e == ".docx" || e == ".doc" || e == ".pdf" || e == ".txt");

    if has_sheet {
        inv.push("- Preserve existing sheet structures, headers, and formulas when editing spreadsheets.".to_string());
    }
    if has_doc {
        inv.push("- Preserve heading hierarchy and tone of existing documents.".to_string());
    }
    if has_sheet && has_doc {
        inv.push("- Keep metrics and dates consistent across spreadsheets and reports.".to_string());
    }
    inv.push("- Stay strictly inside the active project folder.".to_string());

    inv
}

pub fn get_living_memory_for_workspace_with<W: WorkspaceContextAccess + ?Sized>(
    host: &W,
    workspace_dir: &str,
) -> String {
    if workspace_dir.trim().is_empty() {
        return String::new();
    }
    let ws_path = Path::new(workspace_dir);
    let arunika_dir = ws_path.join(".arunika");
    let memory_md = arunika_dir.join(MEMORY_MD_NAME);
    let legacy_arunika_md = arunika_dir.join(LEGACY_ARUNIKA_MD_NAME);
    let living_txt = ws_path.join("LIVING-MEMORY.txt");

    if let Some(existing) = read_bounded_memory_file(&memory_md, WORKSPACE_MEMORY_CHAR_BUDGET) {
        return existing;
    }

    if let Ok(legacy_raw) = std::fs::read_to_string(&legacy_arunika_md) {
        let learned = extract_learned_section_lines(&legacy_raw);
        let migrated = if !learned.is_empty() {
            let mut doc = synthesize_living_memory_with(host, workspace_dir);
            let mut merged = extract_learned_section_lines(&doc);
            for line in learned {
                if !merged.iter().any(|m| m.eq_ignore_ascii_case(&line)) {
                    merged.push(line);
                }
            }
            if !merged.is_empty() {
                doc = replace_learned_section(&doc, &merged);
                let _ = std::fs::create_dir_all(&arunika_dir);
                let _ = std::fs::write(&memory_md, &doc);
            }
            doc
        } else if !legacy_raw.trim().is_empty() {
            let compact = clip_with_budget(&legacy_raw, WORKSPACE_MEMORY_CHAR_BUDGET);
            let _ = std::fs::create_dir_all(&arunika_dir);
            let _ = std::fs::write(&memory_md, &compact);
            compact
        } else {
            String::new()
        };
        if !migrated.trim().is_empty() {
            return clip_with_budget(&migrated, WORKSPACE_MEMORY_CHAR_BUDGET);
        }
    }

    if let Ok(txt) = std::fs::read_to_string(&living_txt) {
        if !txt.trim().is_empty() {
            let compact = clip_with_budget(&txt, WORKSPACE_MEMORY_CHAR_BUDGET);
            let _ = std::fs::create_dir_all(&arunika_dir);
            let _ = std::fs::write(&memory_md, &compact);
            return compact;
        }
    }

    clip_with_budget(
        &synthesize_living_memory_with(host, workspace_dir),
        WORKSPACE_MEMORY_CHAR_BUDGET,
    )
}

pub fn synthesize_living_memory_with<W: WorkspaceContextAccess + ?Sized>(
    host: &W,
    workspace_dir: &str,
) -> String {
    if workspace_dir.trim().is_empty() {
        return String::new();
    }
    let ws_path = Path::new(workspace_dir);
    let folder_name = ws_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Active Folder".to_string());

    let all_files = host.collect_files_recursive(ws_path, ws_path, 200);

    let mut ext_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut top_dirs: HashSet<String> = HashSet::new();
    let mut file_total = 0usize;

    for f in &all_files {
        let p_str = f.to_string_lossy().replace('\\', "/");
        if p_str.starts_with(".arunika")
            || p_str.starts_with(".git")
            || p_str.starts_with("node_modules")
            || p_str.starts_with("target")
        {
            continue;
        }
        file_total += 1;
        if let Some((dir, _)) = p_str.split_once('/') {
            if !dir.is_empty() {
                top_dirs.insert(dir.to_string());
            }
        }
        if let Some(ext) = f.extension().and_then(|s| s.to_str()) {
            *ext_counts
                .entry(format!(".{}", ext.to_lowercase()))
                .or_insert(0) += 1;
        }
    }

    let ext_slices: Vec<&str> = ext_counts.keys().map(|s| s.as_str()).collect();
    let domain = infer_domain(&ext_slices);
    let invariants = derive_syntax_invariants(&ext_slices);

    let mut dir_list: Vec<String> = top_dirs.into_iter().collect();
    dir_list.sort();
    let summary_line = if file_total == 0 {
        "No workspace files indexed yet.".to_string()
    } else {
        let mut ext_summary: Vec<(&String, &usize)> = ext_counts.iter().collect();
        ext_summary.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let ext_str = ext_summary
            .into_iter()
            .take(6)
            .map(|(k, v)| format!("{} ({})", k, v))
            .collect::<Vec<_>>()
            .join(", ");
        let dirs_str = if dir_list.is_empty() {
            "root".to_string()
        } else {
            dir_list.into_iter().take(6).collect::<Vec<_>>().join(", ")
        };
        if ext_str.is_empty() {
            format!("Files: {} | Areas: {}", file_total, dirs_str)
        } else {
            format!("Files: {} | Types: {} | Areas: {}", file_total, ext_str, dirs_str)
        }
    };

    let arunika_dir = ws_path.join(".arunika");
    let _ = std::fs::create_dir_all(&arunika_dir);
    let memory_md = arunika_dir.join(MEMORY_MD_NAME);

    let existing_doc = std::fs::read_to_string(&memory_md).unwrap_or_default();
    let existing_corrections = extract_learned_section_lines(&existing_doc);
    let learned_section = if existing_corrections.is_empty() {
        "- No learned workspace notes yet.".to_string()
    } else {
        existing_corrections.join("\n")
    };

    let raw_doc = format!(
        "# Workspace Memory ({})\n\n\
        ## Overview\n{}\n{}\n\n\
        ## Invariants\n{}\n\n\
        ## Learned Notes\n{}\n",
        folder_name,
        domain,
        summary_line,
        invariants.join("\n"),
        learned_section
    );
    let doc = clip_with_budget(&raw_doc, WORKSPACE_MEMORY_CHAR_BUDGET);

    let _ = std::fs::write(&memory_md, &doc);
    doc
}

pub fn flush_summary_to_daily_log(workspace_dir: &str, session_id: &str, summary: &str) -> usize {
    if workspace_dir.trim().is_empty() {
        return 0;
    }
    let trimmed = summary.trim();
    if trimmed.is_empty() || trimmed == "Session history compacted." {
        return 0;
    }
    let mut flushed = 0usize;
    for line in trimmed.lines() {
        let candidate = arunika_contracts::memory::normalize_entry_text(line);
        if candidate.chars().count() < 12 || candidate.starts_with('#') {
            continue;
        }
        let entry = format!("[compacted:{}] {}", session_id, candidate);
        if arunika_contracts::memory::append_daily_log(workspace_dir, &entry).is_ok() {
            flushed += 1;
        }
        if flushed >= 6 {
            break;
        }
    }
    flushed
}

pub fn maybe_auto_compact_workspace_memory(workspace_dir: &str) -> Option<(usize, usize)> {
    if workspace_dir.trim().is_empty() {
        return None;
    }
    let path = arunika_contracts::memory::memory_file_path(
        workspace_dir,
        arunika_contracts::memory::MemoryTarget::Workspace,
    )
    .ok()?;
    let raw = std::fs::read_to_string(&path).ok()?;
    let used = raw.trim().chars().count();
    let max = WORKSPACE_MEMORY_CHAR_BUDGET;
    let threshold = (max * arunika_contracts::memory::MEMORY_COMPACT_THRESHOLD_PCT) / 100;
    if used < threshold {
        return None;
    }
    let (before, after, _) = arunika_contracts::memory::compact_memory_file(&path, max).ok()?;
    Some((before, after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct DummyHost(Vec<PathBuf>);

    impl WorkspaceContextAccess for DummyHost {
        fn active_workspace_root(&self) -> Option<String> {
            None
        }

        fn collect_files_recursive(
            &self,
            _base: &Path,
            _dir: &Path,
            _max_files: usize,
        ) -> Vec<PathBuf> {
            self.0.clone()
        }

        fn workspace_documents_block(&self, _workspace_dir: &str) -> Option<String> {
            None
        }

        fn active_knowledge(&self, _workspace_dir: &str) -> Vec<Value> {
            Vec::new()
        }

        fn open_loopback_ports<'a>(
            &'a self,
            _ports: &'a [u16],
            _timeout: std::time::Duration,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<u16>> + Send + 'a>> {
            Box::pin(async { Vec::new() })
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "arunika-mem-test-{}-{}",
            tag,
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn soul_and_user_memory_respect_budgets_and_missing_files() {
        let dir = temp_dir("global");
        assert!(get_soul_prompt_from(&dir).is_none());
        assert!(get_user_memory_from(&dir).is_none());

        let long_soul = "a".repeat(SOUL_CHAR_BUDGET + 200);
        std::fs::write(dir.join(SOUL_MD_NAME), &long_soul).unwrap();
        let soul = get_soul_prompt_from(&dir).expect("soul loaded");
        assert!(soul.chars().count() <= SOUL_CHAR_BUDGET + 45);
        assert!(soul.contains("truncated to fit context budget"));

        std::fs::write(dir.join(USER_MD_NAME), "- Answer concisely in Indonesian.\n").unwrap();
        assert_eq!(
            get_user_memory_from(&dir).as_deref(),
            Some("- Answer concisely in Indonesian.")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_legacy_arunika_md_learned_notes_into_compact_memory_md() {
        let ws = temp_dir("migrate");
        let arunika_dir = ws.join(".arunika");
        std::fs::create_dir_all(&arunika_dir).unwrap();
        std::fs::write(
            arunika_dir.join(LEGACY_ARUNIKA_MD_NAME),
            "# Old Rules\n\n## User Preferences & Learned Corrections\n### Learned by the Sentinel\n- Use Rupiah formatting.\n",
        )
        .unwrap();

        let files: Vec<PathBuf> = (0..50)
            .map(|i| PathBuf::from(format!("reports/file_{}.xlsx", i)))
            .collect();
        let host = DummyHost(files);
        let mem = get_living_memory_for_workspace_with(&host, &ws.to_string_lossy());
        assert!(mem.contains("- Use Rupiah formatting."));
        assert!(mem.contains(".xlsx (50)"));
        assert!(!mem.contains("file_49.xlsx"));
        assert!(arunika_dir.join(MEMORY_MD_NAME).is_file());
        assert!(mem.chars().count() <= WORKSPACE_MEMORY_CHAR_BUDGET + 45);

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn format_knowledge_index_lists_titles_compactly() {
        let notes = vec![
            json!({ "title": "SOP Keuangan", "content": "x".repeat(5000) }),
            json!({ "title": "Tarif PPN 2026", "content": "y".repeat(5000) }),
        ];
        let idx = format_knowledge_index(&notes, KNOWLEDGE_INDEX_CHAR_BUDGET).expect("index");
        assert!(idx.contains("- SOP Keuangan"));
        assert!(idx.contains("- Tarif PPN 2026"));
        assert!(!idx.contains("xxxxx"));
        assert!(idx.chars().count() <= KNOWLEDGE_INDEX_CHAR_BUDGET);
    }

    #[test]
    fn flush_summary_to_daily_log_and_auto_compact_threshold() {
        let ws = temp_dir("flush");
        let ws_str = ws.to_string_lossy().to_string();
        let summary = "- Decided to use IDR formatting.\n- Deadline shifted to Jan 30, 2027.\n";
        let flushed = flush_summary_to_daily_log(&ws_str, "ses_1", summary);
        assert_eq!(flushed, 2);
        let logs = arunika_contracts::memory::list_daily_logs(&ws_str);
        assert_eq!(logs.len(), 1);
        let log_txt = std::fs::read_to_string(&logs[0].1).unwrap();
        assert!(log_txt.contains("IDR formatting"));
        assert!(log_txt.contains("ses_1"));

        let mem_path = ws.join(".arunika").join(MEMORY_MD_NAME);
        std::fs::create_dir_all(mem_path.parent().unwrap()).unwrap();
        let mut big = Vec::new();
        for _ in 0..4 {
            big.push("- Duplicate note keeping things tight.".to_string());
        }
        for i in 0..18 {
            big.push(format!("- Workspace memory line {} {}", i, "m".repeat(95)));
        }
        std::fs::write(&mem_path, big.join("\n")).unwrap();
        let compacted = maybe_auto_compact_workspace_memory(&ws_str);
        assert!(compacted.is_some());
        let (before, after) = compacted.unwrap();
        assert!(after < before && after <= WORKSPACE_MEMORY_CHAR_BUDGET);
        let _ = std::fs::remove_dir_all(&ws);
    }
}
