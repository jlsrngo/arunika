
use crate::desktop::get_active_workspace_root;
use crate::paths::now_ms;
use crate::session::emit_event;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetectedDocument {
    pub filename: String,
    pub path: String,
    pub extension: String,
    pub category: String,
    pub size_bytes: u64,
    pub detected_at_ms: u64,
    pub recommended_action: String,
    pub suggested_playbook_id: String,
}

#[derive(Debug, Default, Clone)]
struct DirectoryWatchEntry {
    baseline_initialized: bool,
    known_files: HashSet<String>,
    file_fingerprints: HashMap<String, (u64, u64)>,
    pending_detected: Vec<DetectedDocument>,
}

static WATCHER_REGISTRY: OnceLock<Mutex<HashMap<String, DirectoryWatchEntry>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<String, DirectoryWatchEntry>> {
    WATCHER_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

const INTERNAL_DELIVERABLES: &[&str] = &[
    "daily_cash_recap.xlsx",
    "daily_cash_closing_memo.docx",
    "accounts_payable_ledger.xlsx",
    "payment_approval_voucher.docx",
    "document_archive_index.xlsx",
    "monthly_governance_report.docx",
    "reconciliation_audit_report.xlsx",
    "reconciliation_discrepancy_memo.docx",
    "executive_summary_memo.docx",
    "executive_presentation_deck.pptx",
];

fn is_supported_document_ext(ext: &str) -> bool {
    matches!(
        ext,
        "pdf" | "xlsx" | "xls" | "csv" | "docx" | "doc" | "pptx" | "txt" | "md" | "png" | "jpg" | "jpeg" | "webp"
    )
}

fn is_internal_deliverable(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    INTERNAL_DELIVERABLES.iter().any(|&d| d == lower)
}

pub fn classify_document(filename: &str, full_path: &str, size_bytes: u64) -> DetectedDocument {
    let lower = filename.to_ascii_lowercase();
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let (category, recommended_action, suggested_playbook_id) = if lower.contains("inv")
        || lower.contains("invoice")
        || lower.contains("bill")
        || lower.contains("vendor")
        || lower.contains("supplier")
        || lower.contains("po_")
        || lower.contains("po-")
    {
        (
            "INVOICE",
            "Extract line items, cross-check against Purchase Orders, and update Accounts Payable ledger",
            "supplier_invoice_verification",
        )
    } else if lower.contains("bank")
        || lower.contains("statement")
        || lower.contains("mutation")
        || lower.contains("settlement")
    {
        (
            "BANK_STATEMENT",
            "Run 3-Way Cash & Bank Reconciliation against store shift totals and Excel cashbook",
            "daily_cash_closing",
        )
    } else if lower.contains("receipt")
        || lower.contains("slip")
        || lower.contains("pos")
        || lower.contains("register")
        || lower.contains("voucher")
        || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp")
    {
        (
            "RECEIPT",
            "Verify payment proof and reconcile with daily cash register closing",
            "daily_cash_closing",
        )
    } else if lower.contains("contract")
        || lower.contains("agreement")
        || lower.contains("policy")
        || lower.contains("memo")
        || ext == "docx"
        || ext == "doc"
    {
        (
            "CONTRACT",
            "Catalog document metadata and index in Monthly Administrative Archive",
            "monthly_administrative_archive",
        )
    } else if matches!(ext.as_str(), "xlsx" | "xls" | "csv") {
        (
            "LEDGER_SPREADSHEET",
            "Audit spreadsheet formulas and cross-reconcile financial totals",
            "daily_cash_closing",
        )
    } else {
        (
            "GENERAL_DOCUMENT",
            "Inspect document contents and index into project governance archive",
            "monthly_administrative_archive",
        )
    };

    DetectedDocument {
        filename: filename.to_string(),
        path: full_path.replace('\\', "/"),
        extension: ext,
        category: category.to_string(),
        size_bytes,
        detected_at_ms: now_ms(),
        recommended_action: recommended_action.to_string(),
        suggested_playbook_id: suggested_playbook_id.to_string(),
    }
}

fn file_modified_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn list_candidate_files(workspace_dir: &str) -> Vec<(String, String, u64, u64)> {
    let root = Path::new(workspace_dir);
    let mut results = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return results;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name.starts_with("~$") || is_internal_deliverable(name) {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !is_supported_document_ext(&ext) {
            continue;
        }
        let meta = entry.metadata().ok();
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta.as_ref().map(file_modified_ms).unwrap_or(0);
        results.push((
            name.to_string(),
            path.to_string_lossy().to_string(),
            size,
            mtime,
        ));
    }
    results.sort_by(|a, b| a.0.cmp(&b.0));
    results
}

pub fn seed_baseline_snapshot(workspace_dir: &str) {
    let norm_dir = workspace_dir.replace('\\', "/");
    let files = list_candidate_files(workspace_dir);
    if let Ok(mut reg) = registry().lock() {
        let entry = reg.entry(norm_dir).or_default();
        for (name, _, size, mtime) in files {
            entry.known_files.insert(name.clone());
            entry.file_fingerprints.insert(name, (size, mtime));
        }
        entry.baseline_initialized = true;
    }
}

pub fn scan_workspace_directory(workspace_dir: &str, detect_all_on_first_scan: bool) -> Value {
    let norm_dir = workspace_dir.replace('\\', "/");
    let current_files = list_candidate_files(workspace_dir);

    let mut newly_detected: Vec<DetectedDocument> = Vec::new();
    let mut modified_paths: Vec<String> = Vec::new();
    let mut pending_list: Vec<DetectedDocument> = Vec::new();

    if let Ok(mut reg) = registry().lock() {
        let entry = reg.entry(norm_dir.clone()).or_default();

        let current_names: HashSet<String> = current_files.iter().map(|(n, _, _, _)| n.clone()).collect();
        entry
            .pending_detected
            .retain(|doc| current_names.contains(&doc.filename));

        if !entry.baseline_initialized && !detect_all_on_first_scan {
            for (name, _, size, mtime) in &current_files {
                entry.known_files.insert(name.clone());
                entry.file_fingerprints.insert(name.clone(), (*size, *mtime));
            }
            entry.baseline_initialized = true;
        } else {
            entry.baseline_initialized = true;
            for (name, full_path, size, mtime) in &current_files {
                let fp = (*size, *mtime);
                if !entry.known_files.contains(name) {
                    entry.known_files.insert(name.clone());
                    entry.file_fingerprints.insert(name.clone(), fp);
                    let doc = classify_document(name, full_path, *size);
                    entry.pending_detected.push(doc.clone());
                    newly_detected.push(doc);
                } else if entry.file_fingerprints.get(name).copied() != Some(fp) {
                    entry.file_fingerprints.insert(name.clone(), fp);
                    modified_paths.push(full_path.replace('\\', "/"));
                }
            }
        }

        pending_list = entry.pending_detected.clone();
    }

    if !newly_detected.is_empty() {
        emit_event(
            &norm_dir,
            "folder:documents-detected",
            json!({
                "directory": norm_dir,
                "newCount": newly_detected.len(),
                "totalPending": pending_list.len(),
                "newDocuments": newly_detected,
                "pendingDocuments": pending_list,
                "timestamp": now_ms(),
            }),
        );
        schedule_graph_refresh_debounced(&norm_dir);
    }
    if !modified_paths.is_empty() {
        emit_event(
            &norm_dir,
            "file.edited",
            json!({
                "directory": norm_dir,
                "files": modified_paths,
                "origin": "watcher",
                "timestamp": now_ms(),
            }),
        );
        schedule_graph_refresh_debounced(&norm_dir);
    }

    let mut category_counts: HashMap<String, usize> = HashMap::new();
    for doc in &pending_list {
        *category_counts.entry(doc.category.clone()).or_insert(0) += 1;
    }

    json!({
        "directory": norm_dir,
        "pendingCount": pending_list.len(),
        "newCount": newly_detected.len(),
        "categoryCounts": category_counts,
        "pendingDocuments": pending_list,
        "timestamp": now_ms(),
    })
}

pub fn acknowledge_detected_documents(
    workspace_dir: &str,
    filenames: Option<Vec<String>>,
) -> Value {
    let norm_dir = workspace_dir.replace('\\', "/");
    let mut remaining = 0usize;

    if let Ok(mut reg) = registry().lock() {
        if let Some(entry) = reg.get_mut(&norm_dir) {
            if let Some(target_names) = filenames {
                let target_set: HashSet<String> = target_names.into_iter().collect();
                entry
                    .pending_detected
                    .retain(|doc| !target_set.contains(&doc.filename));
            } else {
                entry.pending_detected.clear();
            }
            remaining = entry.pending_detected.len();
        }
    }

    json!({
        "directory": norm_dir,
        "acknowledged": true,
        "remainingPending": remaining,
        "timestamp": now_ms(),
    })
}

static GRAPH_REFRESH_STATE: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();

pub fn schedule_graph_refresh_debounced(workspace_dir: &str) {
    let norm = workspace_dir.replace('\\', "/");
    if norm.trim().is_empty() || !Path::new(&norm).is_dir() {
        return;
    }
    let now = now_ms();
    if let Ok(mut map) = GRAPH_REFRESH_STATE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        if let Some(&last_scheduled) = map.get(&norm) {
            if now.saturating_sub(last_scheduled) < 3_000 {
                return;
            }
        }
        map.insert(norm.clone(), now);
    }
    let _ = std::thread::Builder::new()
        .name("arunika-graph-refresh".to_string())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            let _ = arunika_tool_runtime::graph::build_or_update_graph(&norm, false);
        });
}

pub fn start_folder_watcher_daemon() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let in_flight = Arc::new(AtomicBool::new(false));
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        loop {
            interval.tick().await;
            if in_flight.swap(true, Ordering::SeqCst) {
                continue;
            }
            let Some(dir_str) = get_active_workspace_root() else {
                in_flight.store(false, Ordering::SeqCst);
                continue;
            };
            if dir_str.is_empty() || !Path::new(&dir_str).is_dir() {
                in_flight.store(false, Ordering::SeqCst);
                continue;
            }
            let flag = Arc::clone(&in_flight);
            let _ = tokio::task::spawn_blocking(move || {
                let _ = scan_workspace_directory(&dir_str, false);
                flag.store(false, Ordering::SeqCst);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_watcher_baseline_and_new_file_ingestion() {
        let temp_dir = std::env::temp_dir().join(format!("arunika_watcher_test_{}", now_ms()));
        let _ = std::fs::create_dir_all(&temp_dir);
        let dir_str = temp_dir.to_string_lossy().to_string();

        std::fs::write(temp_dir.join("existing_notes.txt"), "Existing file").unwrap();

        let initial_scan = scan_workspace_directory(&dir_str, false);
        assert_eq!(initial_scan["pendingCount"].as_u64().unwrap_or(99), 0);

        std::fs::write(temp_dir.join("INV-2026-881.pdf"), "Vendor Invoice PDF").unwrap();
        std::fs::write(temp_dir.join("bank_statement_october.pdf"), "Bank Statement").unwrap();
        std::fs::write(temp_dir.join("pos_receipt_shift1.jpg"), "Receipt Image").unwrap();
        std::fs::write(
            temp_dir.join("reconciliation_audit_report.xlsx"),
            "Internal generated deliverable",
        )
        .unwrap();

        let second_scan = scan_workspace_directory(&dir_str, false);
        assert_eq!(second_scan["newCount"].as_u64().unwrap_or(0), 3);
        assert_eq!(second_scan["pendingCount"].as_u64().unwrap_or(0), 3);

        let pending = second_scan["pendingDocuments"].as_array().unwrap();
        let categories: Vec<&str> = pending
            .iter()
            .filter_map(|d| d["category"].as_str())
            .collect();
        assert!(categories.contains(&"INVOICE"));
        assert!(categories.contains(&"BANK_STATEMENT"));
        assert!(categories.contains(&"RECEIPT"));

        let ack_one = acknowledge_detected_documents(
            &dir_str,
            Some(vec!["INV-2026-881.pdf".to_string()]),
        );
        assert_eq!(ack_one["remainingPending"].as_u64().unwrap_or(99), 2);

        let ack_all = acknowledge_detected_documents(&dir_str, None);
        assert_eq!(ack_all["remainingPending"].as_u64().unwrap_or(99), 0);

        std::fs::write(temp_dir.join("existing_notes.txt"), "Updated existing file content").unwrap();
        let third_scan = scan_workspace_directory(&dir_str, false);
        assert_eq!(third_scan["newCount"].as_u64().unwrap_or(99), 0);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
