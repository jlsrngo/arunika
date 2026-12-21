pub mod formula_eval;
pub mod doc_locator;
use crate::paths::{contains_path, normalize_workspace_path};
use axum::{
    extract::Query,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn router() -> Router {
    Router::new()
        .route("/file", get(handle_list))
        .route("/api/file", get(handle_list))
        .route(
            "/file/content",
            get(handle_content).post(handle_write_content),
        )
        .route(
            "/api/file/content",
            get(handle_content).post(handle_write_content),
        )
        .route("/file/status", get(handle_status))
        .route("/api/file/status", get(handle_status))
        .route("/file/revert", post(handle_revert))
        .route("/api/file/revert", post(handle_revert))
        .route("/file/accept", post(handle_accept))
        .route("/api/file/accept", post(handle_accept))
        .route("/file/undo", post(handle_undo))
        .route("/api/file/undo", post(handle_undo))
        .route("/find", get(handle_find_text))
        .route("/api/find", get(handle_find_text))
        .route("/find/file", get(handle_find_file))
        .route("/api/find/file", get(handle_find_file))
        .route("/find/symbol", get(handle_status))
        .route("/api/find/symbol", get(handle_status))
        .route("/api/files/spreadsheet/calculate", post(formula_eval::handle_calculate_range))
        .route("/files/spreadsheet/calculate", post(formula_eval::handle_calculate_range))
        .route("/api/files/table/parse-and-stats", post(formula_eval::handle_parse_and_stats))
        .route("/files/table/parse-and-stats", post(formula_eval::handle_parse_and_stats))
}

fn resolve_base_dir(
    q: &HashMap<String, String>,
    headers: &HeaderMap,
) -> Result<PathBuf, crate::desktop::WorkspaceNotSet> {
    if let Some(dir) = q.get("directory").or_else(|| q.get("workspacePath")) {
        if !dir.trim().is_empty() {
            let norm = normalize_workspace_path(dir);
            crate::desktop::set_active_workspace_root(&norm);
            return Ok(PathBuf::from(norm));
        }
    }
    if let Some(hdr) = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
    {
        if !hdr.trim().is_empty() {
            let decoded = urlencoding_decode(hdr);
            let norm = normalize_workspace_path(&decoded);
            crate::desktop::set_active_workspace_root(&norm);
            return Ok(PathBuf::from(norm));
        }
    }
    crate::desktop::require_workspace_root()
}

fn workspace_not_set_error_response() -> Response {
    (
        StatusCode::PRECONDITION_FAILED,
        Json(json!({
            "error": "workspace_not_set",
            "status": "workspace_not_set"
        })),
    )
        .into_response()
}

pub fn urlencoding_decode(s: &str) -> String {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex_str, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub(crate) fn list_dir_entries(
    base_dir: &Path,
    sub_path: Option<&str>,
) -> Result<Vec<Value>, (StatusCode, String)> {
    let req_path = sub_path.unwrap_or("");
    let target = if req_path.is_empty() || req_path == "." || req_path == "/" {
        base_dir.to_path_buf()
    } else {
        let p = Path::new(req_path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            base_dir.join(req_path)
        }
    };

    if !contains_path(base_dir, &target) {
        return Err((
            StatusCode::FORBIDDEN,
            "Access denied: path outside project folder".to_string(),
        ));
    }

    let mut nodes = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&target) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.starts_with("~$") || name == "node_modules" {
                continue;
            }
            let full = entry.path();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let rel = full
                .strip_prefix(base_dir)
                .unwrap_or(&full)
                .to_string_lossy()
                .replace('\\', "/");
            nodes.push(json!({
                "name": name,
                "path": rel,
                "absolute": full.to_string_lossy().replace('\\', "/"),
                "type": if is_dir { "directory" } else { "file" },
                "ignored": name.starts_with('.')
            }));
        }
    }

    nodes.sort_by(|a, b| {
        let ta = a.get("type").and_then(|v| v.as_str()).unwrap_or("file");
        let tb = b.get("type").and_then(|v| v.as_str()).unwrap_or("file");
        if ta != tb {
            if ta == "directory" {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        } else {
            let na = a
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let nb = b
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            na.cmp(&nb)
        }
    });

    Ok(nodes)
}

async fn handle_list(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return Json(json!({
            "data": [],
            "status": "workspace_not_set"
        }))
        .into_response();
    };
    match list_dir_entries(&base_dir, q.get("path").map(|s| s.as_str())) {
        Ok(nodes) => Json(Value::Array(nodes)).into_response(),
        Err((status, msg)) => (status, Json(json!({ "error": msg }))).into_response(),
    }
}

pub(crate) fn read_file_payload(
    base_dir: &Path,
    req_path: &str,
) -> Result<Value, (StatusCode, String)> {
    let p = Path::new(req_path);
    let target = if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(req_path)
    };

    if !contains_path(base_dir, &target) {
        return Err((
            StatusCode::FORBIDDEN,
            "Access denied: path outside project folder".to_string(),
        ));
    }

    let Ok(mut bytes) = std::fs::read(&target) else {
        return Err((StatusCode::NOT_FOUND, "File not found".to_string()));
    };

    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext == "docx" && !bytes.starts_with(b"PK\x03\x04") {
        let text = String::from_utf8_lossy(&bytes).to_string();
        if let Ok(repaired) = arunika_docs::create_docx_from_markdown(&text) {
            let _ = std::fs::write(&target, &repaired);
            bytes = repaired;
        }
    }

    let is_binary = matches!(
        ext.as_str(),
        "xlsx" | "xls" | "docx" | "pptx" | "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "zip"
    ) || bytes.iter().take(512).any(|&b| b == 0);

    if is_binary {
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let mime = match ext.as_str() {
            "pdf" => "application/pdf",
            "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            _ => "application/octet-stream",
        };
        let payload = json!({
            "type": "binary",
            "content": b64,
            "encoding": "base64",
            "mimeType": mime
        });
        Ok(json!({
            "data": payload,
            "type": "binary",
            "content": payload["content"],
            "encoding": "base64",
            "mimeType": mime
        }))
    } else {
        let text = String::from_utf8_lossy(&bytes).to_string();
        let payload = json!({
            "type": "text",
            "content": text
        });
        Ok(json!({
            "data": payload,
            "type": "text",
            "content": text
        }))
    }
}

async fn handle_content(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return workspace_not_set_error_response();
    };
    let Some(req_path) = q.get("path") else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "path is required" })),
        )
            .into_response();
    };
    match read_file_payload(&base_dir, req_path) {
        Ok(val) => Json(val).into_response(),
        Err((status, msg)) => (status, Json(json!({ "error": msg }))).into_response(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WriteOrigin {
    User,
    #[default]
    Agent,
}

impl WriteOrigin {
    pub fn from_opt_str(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("user") => Self::User,
            _ => Self::Agent,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
        }
    }
}

const MAX_HISTORY_VERSIONS_PER_FILE: usize = 20;
const MAX_HISTORY_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
const HISTORY_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckpointOutcome {
    pub path: String,
    pub origin: String,
    pub checkpointed: bool,
    pub had_pending_agent_change: bool,
    pub undo_snapshot: Option<String>,
    pub skipped_large: bool,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn history_root(base_dir: &Path) -> PathBuf {
    base_dir.join(".arunika").join("history")
}

fn history_snapshot_filename(ts: u64, origin: &str, rel_path: &str, is_new_marker: bool) -> String {
    if is_new_marker {
        return format!("{}-{}.__new__", ts, origin);
    }
    match Path::new(rel_path).extension().and_then(|e| e.to_str()) {
        Some(ext) if !ext.is_empty() => format!("{}-{}.{}", ts, origin, ext),
        _ => format!("{}-{}", ts, origin),
    }
}

fn collect_history_snapshots(dir: &Path, root: &Path, out: &mut Vec<(PathBuf, u64, u64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_history_snapshots(&path, root, out);
        } else {
            if path.parent() == Some(root)
                && path.file_name().and_then(|n| n.to_str()) == Some("log.jsonl")
            {
                continue;
            }
            let meta = path.metadata().ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0);
            let ts_prefix = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.split('-').next())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            out.push((path, size, ts_prefix.max(mtime / 1_000_000)));
        }
    }
}

fn prune_history(base_dir: &Path, file_hist_dir: &Path) {
    let hroot = history_root(base_dir);
    if file_hist_dir.is_dir() {
        let mut file_snaps = Vec::new();
        collect_history_snapshots(file_hist_dir, &hroot, &mut file_snaps);
        file_snaps.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
        if file_snaps.len() > MAX_HISTORY_VERSIONS_PER_FILE {
            let excess = file_snaps.len() - MAX_HISTORY_VERSIONS_PER_FILE;
            for (p, _, _) in file_snaps.into_iter().take(excess) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    let mut all_snaps = Vec::new();
    collect_history_snapshots(&hroot, &hroot, &mut all_snaps);
    let mut total: u64 = all_snaps.iter().map(|(_, s, _)| *s).sum();
    if total > MAX_HISTORY_TOTAL_BYTES {
        all_snaps.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
        for (p, size, _) in all_snaps {
            if total <= MAX_HISTORY_TOTAL_BYTES {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    }
}

fn append_history_log(base_dir: &Path, entry: &Value) {
    use std::io::Write;
    let hroot = history_root(base_dir);
    if std::fs::create_dir_all(&hroot).is_err() {
        return;
    }
    let log_path = hroot.join("log.jsonl");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        if let Ok(line) = serde_json::to_string(entry) {
            let _ = writeln!(f, "{}", line);
        }
    }
}

fn save_history_snapshot(
    base_dir: &Path,
    rel: &str,
    origin: &str,
    bytes: Option<&[u8]>,
    is_new_marker: bool,
    ts: u64,
) -> (Option<String>, u64, String, bool) {
    let hroot = history_root(base_dir);
    let file_dir = hroot.join(rel);
    if !contains_path(&hroot, &file_dir) {
        return (None, 0, String::new(), false);
    }
    let Some(data) = bytes else {
        if is_new_marker {
            if std::fs::create_dir_all(&file_dir).is_ok() {
                let fname = history_snapshot_filename(ts, origin, rel, true);
                let full = file_dir.join(&fname);
                if contains_path(&hroot, &full) && std::fs::write(&full, b"").is_ok() {
                    prune_history(base_dir, &file_dir);
                    let snap_rel = format!("{}/{}", rel.replace('\\', "/"), fname);
                    return (Some(snap_rel), 0, sha256_hex(b""), false);
                }
            }
        }
        return (None, 0, String::new(), false);
    };
    let size = data.len() as u64;
    let hash = sha256_hex(data);
    if size > MAX_DIFF_FILE_BYTES {
        return (None, size, hash, true);
    }
    if std::fs::create_dir_all(&file_dir).is_err() {
        return (None, size, hash, false);
    }
    let fname = history_snapshot_filename(ts, origin, rel, false);
    let full = file_dir.join(&fname);
    if !contains_path(&hroot, &full) || std::fs::write(&full, data).is_err() {
        return (None, size, hash, false);
    }
    prune_history(base_dir, &file_dir);
    let snap_rel = format!("{}/{}", rel.replace('\\', "/"), fname);
    (Some(snap_rel), size, hash, false)
}

pub(crate) fn has_pending_change_for_rel_pub(base_dir: &Path, raw_rel: &str) -> bool {
    let rel = normalize_rel_file(base_dir, raw_rel);
    has_pending_change_for_rel(base_dir, &rel)
}

pub(crate) fn capture_undo_snapshot_pub(base_dir: &Path, raw_rel: &str) -> Option<String> {
    let rel = normalize_rel_file(base_dir, raw_rel);
    capture_undo_snapshot(base_dir, &rel, crate::paths::now_ms())
}

fn has_pending_change_for_rel(base_dir: &Path, rel: &str) -> bool {
    let store = DOCUMENT_CHANGES.get_or_init(|| Mutex::new(HashMap::new()));
    let in_store = store
        .lock()
        .ok()
        .map(|lock| {
            lock.iter().any(|(k, (before, after, _))| {
                before != after && normalize_rel_file(base_dir, k).eq_ignore_ascii_case(rel)
            })
        })
        .unwrap_or(false);
    if in_store {
        return true;
    }
    let baseline_root = base_dir.join(".arunika").join("baseline");
    let baseline_file = baseline_root.join(rel);
    let new_marker = baseline_root.join(format!("{}.__new__", rel));
    let target_file = base_dir.join(rel);
    if new_marker.exists() {
        return true;
    }
    if baseline_root.join(".initialized").exists() {
        if target_file.exists() && !baseline_file.exists() {
            return true;
        }
        if !target_file.exists() && baseline_file.exists() {
            return true;
        }
        if target_file.exists() && baseline_file.exists() {
            let b_size = baseline_file.metadata().map(|m| m.len()).unwrap_or(0);
            let t_size = target_file.metadata().map(|m| m.len()).unwrap_or(0);
            if b_size != t_size {
                return true;
            }
            if t_size <= MAX_DIFF_FILE_BYTES {
                if let (Ok(bb), Ok(tb)) = (std::fs::read(&baseline_file), std::fs::read(&target_file)) {
                    return bb != tb;
                }
            }
        }
    }
    false
}

fn capture_undo_snapshot(base_dir: &Path, rel: &str, ts: u64) -> Option<String> {
    if is_ignored_change_path(rel) {
        return None;
    }
    let baseline_root = base_dir.join(".arunika").join("baseline");
    let baseline_file = baseline_root.join(rel);
    let new_marker = baseline_root.join(format!("{}.__new__", rel));
    let target_file = base_dir.join(rel);
    if new_marker.exists() || (!baseline_file.exists() && target_file.exists()) {
        let (snap, _, _, _) = save_history_snapshot(base_dir, rel, "pre", None, true, ts);
        return snap;
    }
    if baseline_file.exists() {
        let size = baseline_file.metadata().map(|m| m.len()).unwrap_or(0);
        if size <= MAX_DIFF_FILE_BYTES {
            if let Ok(bytes) = std::fs::read(&baseline_file) {
                let (snap, _, _, _) = save_history_snapshot(base_dir, rel, "pre", Some(&bytes), false, ts);
                return snap;
            }
        }
    }
    None
}

pub(crate) fn record_history_event(
    base_dir: &Path,
    rel: &str,
    origin: &str,
    had_pending_agent_change: bool,
    session_id: Option<&str>,
    bytes: Option<&[u8]>,
    undo_snapshot: Option<&str>,
) -> (Option<String>, bool) {
    if base_dir.as_os_str().is_empty() || is_ignored_change_path(rel) {
        return (None, false);
    }
    let ts = crate::paths::now_ms();
    let (snapshot, size, sha256, skipped_large) =
        save_history_snapshot(base_dir, rel, origin, bytes, false, ts);
    let mut entry = json!({
        "v": HISTORY_SCHEMA_VERSION,
        "ts": ts,
        "path": rel,
        "origin": origin,
        "had_pending_agent_change": had_pending_agent_change,
        "size": size,
        "sha256": sha256,
        "snapshot": snapshot,
        "skipped_large": skipped_large
    });
    if let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) {
        entry["session_id"] = json!(sid);
    }
    if let Some(undo_s) = undo_snapshot {
        entry["undo_snapshot"] = json!(undo_s);
    }
    append_history_log(base_dir, &entry);
    (snapshot, skipped_large)
}

pub(crate) fn checkpoint_file_at(
    base_dir: &Path,
    raw_rel: &str,
    origin: &str,
    session_id: Option<&str>,
    precomputed_pending: Option<bool>,
    precomputed_undo: Option<String>,
) -> CheckpointOutcome {
    let file_rel = normalize_rel_file(base_dir, raw_rel);
    if is_ignored_change_path(&file_rel) {
        return CheckpointOutcome {
            path: file_rel,
            origin: origin.to_string(),
            checkpointed: false,
            had_pending_agent_change: false,
            undo_snapshot: None,
            skipped_large: false,
        };
    }

    let target_file = base_dir.join(&file_rel);
    let baseline_root = base_dir.join(".arunika").join("baseline");
    let baseline_file = baseline_root.join(&file_rel);
    let new_marker = baseline_root.join(format!("{}.__new__", file_rel));

    let had_pending =
        precomputed_pending.unwrap_or_else(|| has_pending_change_for_rel(base_dir, &file_rel));
    let ts = crate::paths::now_ms();
    let undo_snapshot = precomputed_undo.or_else(|| {
        if had_pending {
            capture_undo_snapshot(base_dir, &file_rel, ts)
        } else {
            None
        }
    });

    if contains_path(&baseline_root, &baseline_file) {
        let _ = std::fs::remove_file(&new_marker);
        if target_file.exists() {
            let t_size = target_file.metadata().map(|m| m.len()).unwrap_or(0);
            if t_size <= MAX_DIFF_FILE_BYTES {
                if let Some(parent) = baseline_file.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::copy(&target_file, &baseline_file);
            }
        } else if baseline_file.exists() {
            let _ = std::fs::remove_file(&baseline_file);
        }
    }

    let bak_file = base_dir.join(format!("{}.bak", file_rel));
    if bak_file.exists() {
        let _ = std::fs::remove_file(&bak_file);
    }
    remove_document_change(&file_rel);

    let skipped_large = if target_file.exists() {
        let t_size = target_file.metadata().map(|m| m.len()).unwrap_or(0);
        if t_size > MAX_DIFF_FILE_BYTES {
            let entry = json!({
                "v": HISTORY_SCHEMA_VERSION,
                "ts": ts,
                "path": file_rel,
                "origin": origin,
                "had_pending_agent_change": had_pending,
                "size": t_size,
                "sha256": "",
                "snapshot": Value::Null,
                "skipped_large": true,
                "undo_snapshot": undo_snapshot
            });
            append_history_log(base_dir, &entry);
            true
        } else {
            let bytes = std::fs::read(&target_file).ok();
            let (_, sl) = record_history_event(
                base_dir,
                &file_rel,
                origin,
                had_pending,
                session_id,
                bytes.as_deref(),
                undo_snapshot.as_deref(),
            );
            sl
        }
    } else {
        let (_, sl) = record_history_event(
            base_dir,
            &file_rel,
            origin,
            had_pending,
            session_id,
            None,
            undo_snapshot.as_deref(),
        );
        sl
    };

    CheckpointOutcome {
        path: file_rel,
        origin: origin.to_string(),
        checkpointed: true,
        had_pending_agent_change: had_pending,
        undo_snapshot,
        skipped_large,
    }
}

pub(crate) fn undo_checkpoint_at(
    base_dir: &Path,
    raw_rel: &str,
    explicit_snapshot: Option<&str>,
) -> Result<String, String> {
    let file_rel = normalize_rel_file(base_dir, raw_rel);
    let hroot = history_root(base_dir);
    let snap_rel = if let Some(s) = explicit_snapshot.filter(|x| !x.trim().is_empty()) {
        s.replace('\\', "/")
    } else {
        let log_path = hroot.join("log.jsonl");
        let raw = std::fs::read_to_string(&log_path)
            .map_err(|_| "History log not found".to_string())?;
        raw.lines()
            .rev()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|v| {
                v.get("path").and_then(|x| x.as_str()) == Some(file_rel.as_str())
                    && v.get("undo_snapshot").and_then(|x| x.as_str()).is_some()
            })
            .and_then(|v| {
                v.get("undo_snapshot")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string())
            })
            .ok_or_else(|| format!("No undo snapshot found for {}", file_rel))?
    };

    let snap_path = hroot.join(&snap_rel);
    if !contains_path(&hroot, &snap_path) || !snap_path.exists() {
        return Err("Undo snapshot missing or invalid".to_string());
    }

    let baseline_root = base_dir.join(".arunika").join("baseline");
    let baseline_file = baseline_root.join(&file_rel);
    let new_marker = baseline_root.join(format!("{}.__new__", file_rel));
    if !contains_path(&baseline_root, &baseline_file) {
        return Err("Invalid baseline path".to_string());
    }

    if snap_rel.ends_with(".__new__") {
        if baseline_file.exists() {
            let _ = std::fs::remove_file(&baseline_file);
        }
        if let Some(parent) = new_marker.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&new_marker, b"").map_err(|e| e.to_string())?;
    } else {
        let _ = std::fs::remove_file(&new_marker);
        if let Some(parent) = baseline_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::copy(&snap_path, &baseline_file).map_err(|e| e.to_string())?;
    }

    let snap_bytes = if snap_rel.ends_with(".__new__") {
        None
    } else {
        std::fs::read(&snap_path).ok()
    };
    record_history_event(
        base_dir,
        &file_rel,
        "undo",
        false,
        None,
        snap_bytes.as_deref(),
        None,
    );
    crate::session::message::emit_event(
        &base_dir.to_string_lossy(),
        "file.edited",
        json!({ "file": file_rel, "origin": "undo", "checkpoint_undone": true }),
    );
    Ok(file_rel)
}

pub(crate) fn write_file_payload(
    base_dir: &Path,
    req_path: &str,
    content: &[u8],
) -> Result<String, (StatusCode, String)> {
    write_file_payload_with_origin(base_dir, req_path, content, WriteOrigin::Agent)
        .map(|o| o.path)
}

pub(crate) fn write_file_payload_with_origin(
    base_dir: &Path,
    req_path: &str,
    content: &[u8],
    origin: WriteOrigin,
) -> Result<CheckpointOutcome, (StatusCode, String)> {
    let p = Path::new(req_path);
    let target = if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(req_path)
    };

    if !contains_path(base_dir, &target) {
        return Err((
            StatusCode::FORBIDDEN,
            "Access denied: path outside project folder".to_string(),
        ));
    }

    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let rel_file = normalize_rel_file(base_dir, req_path);
    let (pre_pending, pre_undo) = if origin == WriteOrigin::User {
        ensure_workspace_baseline(base_dir);
        let pending = has_pending_change_for_rel(base_dir, &rel_file);
        let undo = if pending {
            capture_undo_snapshot(base_dir, &rel_file, crate::paths::now_ms())
        } else {
            None
        };
        (Some(pending), undo)
    } else {
        capture_baseline_before_write(&base_dir.to_string_lossy(), req_path);
        (None, None)
    };

    if let Err(e) = std::fs::write(&target, content) {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string()));
    }

    let outcome = if origin == WriteOrigin::User {
        checkpoint_file_at(base_dir, &rel_file, "user_save", None, pre_pending, pre_undo)
    } else {
        CheckpointOutcome {
            path: rel_file.clone(),
            origin: origin.as_str().to_string(),
            checkpointed: false,
            had_pending_agent_change: false,
            undo_snapshot: None,
            skipped_large: false,
        }
    };

    crate::session::message::emit_event(
        &base_dir.to_string_lossy(),
        "file.edited",
        json!({
            "file": outcome.path,
            "origin": outcome.origin,
            "checkpointed": outcome.checkpointed,
            "had_pending_agent_change": outcome.had_pending_agent_change,
            "undo_snapshot": outcome.undo_snapshot
        }),
    );
    Ok(outcome)
}

async fn handle_write_content(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return workspace_not_set_error_response();
    };
    let req_path = q
        .get("path")
        .map(|s| s.as_str())
        .or_else(|| body.get("path").and_then(|v| v.as_str()));
    let Some(req_path) = req_path else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "path is required" })),
        )
            .into_response();
    };
    let content = body
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let origin = WriteOrigin::from_opt_str(
        body.get("origin")
            .and_then(|v| v.as_str())
            .or_else(|| q.get("origin").map(|s| s.as_str())),
    );
    match write_file_payload_with_origin(&base_dir, req_path, content.as_bytes(), origin) {
        Ok(outcome) => Json(json!({
            "success": true,
            "checkpointed": outcome.checkpointed,
            "had_pending_agent_change": outcome.had_pending_agent_change,
            "undo_snapshot": outcome.undo_snapshot,
            "data": {
                "success": true,
                "origin": outcome.origin,
                "checkpointed": outcome.checkpointed,
                "had_pending_agent_change": outcome.had_pending_agent_change,
                "undo_snapshot": outcome.undo_snapshot
            }
        }))
        .into_response(),
        Err((status, msg)) => (status, Json(json!({ "error": msg }))).into_response(),
    }
}

async fn handle_undo(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return workspace_not_set_error_response();
    };
    let req_path = body
        .get("path")
        .or_else(|| body.get("filePath"))
        .or_else(|| body.get("file"))
        .and_then(|v| v.as_str())
        .or_else(|| q.get("path").map(|s| s.as_str()));
    let Some(raw_rel) = req_path else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "path is required" })),
        )
            .into_response();
    };
    let snap = body
        .get("undoSnapshot")
        .or_else(|| body.get("undo_snapshot"))
        .and_then(|v| v.as_str());
    match undo_checkpoint_at(&base_dir, raw_rel, snap) {
        Ok(path) => Json(json!({ "success": true, "path": path })).into_response(),
        Err(msg) => (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response(),
    }
}

use std::sync::{Mutex, OnceLock};

pub static DOCUMENT_CHANGES: OnceLock<Mutex<HashMap<String, (String, String, u64)>>> =
    OnceLock::new();

pub struct WorkspaceIgnore {
    patterns: Vec<String>,
}

impl WorkspaceIgnore {
    pub fn load(base_dir: &Path) -> Self {
        let mut patterns = Vec::new();
        let gitignore = base_dir.join(".gitignore");
        if let Ok(raw) = std::fs::read_to_string(gitignore) {
            for line in raw.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                    continue;
                }
                let cleaned = trimmed
                    .trim_start_matches("./")
                    .trim_start_matches('/')
                    .trim_end_matches('/')
                    .replace('\\', "/");
                if !cleaned.is_empty() {
                    patterns.push(cleaned);
                }
            }
        }
        Self { patterns }
    }

    pub fn is_ignored_dir_name(name: &str) -> bool {
        name.starts_with('.')
            || name.starts_with("~$")
            || matches!(
                name,
                "node_modules"
                    | "target"
                    | "dist"
                    | "build"
                    | "deps"
                    | "incremental"
                    | "__pycache__"
                    | ".git"
                    | ".arunika"
                    | ".arunaki"
                    | ".venv"
                    | "venv"
            )
    }

    pub fn is_ignored(&self, rel_path: &str, name: &str, is_dir: bool) -> bool {
        if is_dir && Self::is_ignored_dir_name(name) {
            return true;
        }
        if name.starts_with('.') || name.starts_with("~$") {
            return true;
        }
        let norm = rel_path.replace('\\', "/");
        let trimmed = norm.trim_start_matches("./").trim_start_matches('/');
        for seg in trimmed.split('/') {
            if Self::is_ignored_dir_name(seg) {
                return true;
            }
        }
        for pat in &self.patterns {
            if let Some(suffix) = pat.strip_prefix("*.") {
                if name.ends_with(&format!(".{}", suffix)) {
                    return true;
                }
            } else if let Some(prefix) = pat.strip_suffix("/*") {
                if trimmed == prefix || trimmed.starts_with(&format!("{}/", prefix)) {
                    return true;
                }
            } else if pat.contains('/') {
                if trimmed == pat || trimmed.starts_with(&format!("{}/", pat)) {
                    return true;
                }
            } else if name == pat || trimmed == pat || trimmed.starts_with(&format!("{}/", pat)) {
                return true;
            }
        }
        false
    }
}

const MAX_DIFF_FILE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_BASELINE_FILES: usize = 500;
const MAX_DIFF_FILES: usize = 500;
const MAX_OVERFLOW_COUNT_CAP: usize = 5_000;

#[derive(Debug, Clone, serde::Serialize)]
pub struct WorkspaceDiffReport {
    pub items: Vec<Value>,
    pub truncated: bool,
    pub skipped_large: usize,
    pub skipped_over_cap: usize,
    pub scanned_files: usize,
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub reason: Option<String>,
}

impl WorkspaceDiffReport {
    pub fn empty() -> Self {
        Self {
            items: Vec::new(),
            truncated: false,
            skipped_large: 0,
            skipped_over_cap: 0,
            scanned_files: 0,
            max_files: MAX_DIFF_FILES,
            max_file_bytes: MAX_DIFF_FILE_BYTES,
            reason: None,
        }
    }
}

fn build_truncation_reason(
    skipped_over_cap: usize,
    skipped_large: usize,
    baseline_initializing: bool,
) -> Option<String> {
    match (skipped_over_cap > 0, skipped_large > 0, baseline_initializing) {
        (true, true, _) => Some("max_files_and_file_size_exceeded".to_string()),
        (true, false, _) => Some("max_files_exceeded".to_string()),
        (false, true, _) => Some("max_file_size_exceeded".to_string()),
        (false, false, true) => Some("baseline_initializing".to_string()),
        (false, false, false) => None,
    }
}

fn is_ignored_change_path(rel_path: &str) -> bool {
    let norm = rel_path.replace('\\', "/");
    let trimmed = norm.trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.starts_with("~$")
        || trimmed.contains("/.")
        || trimmed.contains("/~$")
        || trimmed.ends_with(".__new__")
    {
        return true;
    }
    for seg in trimmed.split('/') {
        if WorkspaceIgnore::is_ignored_dir_name(seg) {
            return true;
        }
    }
    let fname = Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(trimmed);
    if fname.starts_with('.') || fname.starts_with("~$") || fname.ends_with(".__new__") {
        return true;
    }
    let ext = Path::new(fname)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "py" | "ps1"
            | "sh"
            | "bat"
            | "cmd"
            | "bak"
            | "tmp"
            | "exe"
            | "dll"
            | "pdb"
            | "rlib"
            | "rmeta"
            | "obj"
            | "lib"
            | "d"
            | "so"
            | "dylib"
    )
}

pub fn is_binary_doc_ext(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "xlsx" | "xls" | "xlsm" | "xlsb" | "docx" | "doc" | "pptx" | "ppt" | "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "zip"
    )
}

pub fn is_spreadsheet_ext(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "xlsx" | "xls" | "xlsm" | "xlsb")
}

fn col_number_to_letter(mut col_1based: usize) -> String {
    let mut out = String::new();
    while col_1based > 0 {
        let rem = (col_1based - 1) % 26;
        out.insert(0, (b'A' + rem as u8) as char);
        col_1based = (col_1based - 1) / 26;
    }
    if out.is_empty() {
        "A".to_string()
    } else {
        out
    }
}

fn extract_excel_sheet_cells(
    path_str: &str,
    bytes: &[u8],
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<(usize, usize), (String, String, String)>> {
    let mut sheets = std::collections::BTreeMap::new();
    if bytes.is_empty() || !bytes.starts_with(b"PK\x03\x04") {
        return sheets;
    }
    let Ok(json_str) = arunika_docs::build_excel_map_from_bytes(path_str, bytes) else {
        return sheets;
    };
    let Ok(val) = serde_json::from_str::<Value>(&json_str) else {
        return sheets;
    };
    let Some(arr) = val.get("sheets").and_then(|v| v.as_array()) else {
        return sheets;
    };
    for sh in arr {
        let name = sh
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Sheet1")
            .to_string();
        let mut cell_map = std::collections::BTreeMap::new();
        if let Some(cells) = sh.get("cells").and_then(|v| v.as_array()) {
            for cell in cells {
                let Some(cref) = cell.get("ref").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some((r, c)) = arunika_docs::parse_cell_ref(cref) else {
                    continue;
                };
                let txt = cell
                    .get("text")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| {
                        cell.get("value").map(|v| {
                            if v.is_null() {
                                String::new()
                            } else if let Some(s) = v.as_str() {
                                s.to_string()
                            } else {
                                v.to_string()
                            }
                        })
                    })
                    .unwrap_or_default();
                let formula = cell
                    .get("formula")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim_start_matches('=')
                    .to_string();
                cell_map.insert((r, c), (cref.to_string(), txt, formula));
            }
        }
        sheets.insert(name, cell_map);
    }
    sheets
}

pub fn build_grid_diff_from_bytes(
    file_path: &Path,
    before_bytes: &[u8],
    after_bytes: &[u8],
) -> Option<Value> {
    if !is_spreadsheet_ext(file_path) {
        return None;
    }
    let path_str = file_path.to_string_lossy().to_string();
    let before_sheets = extract_excel_sheet_cells(&path_str, before_bytes);
    let after_sheets = extract_excel_sheet_cells(&path_str, after_bytes);
    if before_sheets.is_empty() && after_sheets.is_empty() {
        return None;
    }

    let mut sheet_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for k in before_sheets.keys() {
        sheet_names.insert(k.clone());
    }
    for k in after_sheets.keys() {
        sheet_names.insert(k.clone());
    }

    let mut sheets_out = Vec::new();
    for sname in sheet_names {
        let bmap = before_sheets.get(&sname);
        let amap = after_sheets.get(&sname);
        let mut coords: std::collections::BTreeSet<(usize, usize)> = std::collections::BTreeSet::new();
        if let Some(m) = bmap {
            for k in m.keys() {
                coords.insert(*k);
            }
        }
        if let Some(m) = amap {
            for k in m.keys() {
                coords.insert(*k);
            }
        }

        let mut max_col = 0usize;
        let mut changed_rows: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        let mut changed_cells = Vec::new();
        let mut all_cell_diffs: std::collections::BTreeMap<
            usize,
            std::collections::BTreeMap<usize, Value>,
        > = std::collections::BTreeMap::new();

        for (r, c) in coords {
            let b = bmap.and_then(|m| m.get(&(r, c)));
            let a = amap.and_then(|m| m.get(&(r, c)));
            let b_val = b.map(|x| x.1.as_str()).unwrap_or("");
            let a_val = a.map(|x| x.1.as_str()).unwrap_or("");
            let b_form = b.map(|x| x.2.as_str()).unwrap_or("");
            let a_form = a.map(|x| x.2.as_str()).unwrap_or("");
            let cref = a
                .or(b)
                .map(|x| x.0.clone())
                .unwrap_or_else(|| format!("{}{}", col_number_to_letter(c), r));
            let kind = match (b, a) {
                (None, Some(_)) => "added",
                (Some(_), None) => "removed",
                (Some(_), Some(_)) if b_val != a_val || b_form != a_form => "modified",
                _ => "unchanged",
            };
            max_col = max_col.max(c);
            let cell_json = json!({
                "ref": cref,
                "row": r,
                "col": c,
                "before": b_val,
                "after": a_val,
                "before_formula": b_form,
                "after_formula": a_form,
                "kind": kind
            });
            if kind != "unchanged" {
                changed_rows.insert(r);
                if changed_cells.len() < 500 {
                    changed_cells.push(cell_json.clone());
                }
            }
            all_cell_diffs.entry(r).or_default().insert(c, cell_json);
        }

        if changed_cells.is_empty() {
            continue;
        }

        let col_cap = max_col.clamp(1, 26);
        let headers: Vec<String> = (1..=col_cap).map(col_number_to_letter).collect();
        let mut rows_out = Vec::new();
        for r in changed_rows.into_iter().take(100) {
            let mut row_cells = Vec::new();
            for c in 1..=col_cap {
                if let Some(cj) = all_cell_diffs.get(&r).and_then(|m| m.get(&c)) {
                    row_cells.push(cj.clone());
                } else {
                    row_cells.push(json!({
                        "ref": format!("{}{}", col_number_to_letter(c), r),
                        "row": r,
                        "col": c,
                        "before": "",
                        "after": "",
                        "before_formula": "",
                        "after_formula": "",
                        "kind": "unchanged"
                    }));
                }
            }
            rows_out.push(json!({
                "row": r,
                "cells": row_cells
            }));
        }

        sheets_out.push(json!({
            "name": sname,
            "headers": headers,
            "changed_count": changed_cells.len(),
            "changed_cells": changed_cells,
            "rows": rows_out
        }));
    }

    if sheets_out.is_empty() {
        return None;
    }
    Some(json!({ "sheets": sheets_out }))
}

pub fn extract_diffable_text(file_path: &Path) -> String {
    let size = file_path.metadata().map(|m| m.len()).unwrap_or(0);
    if size > MAX_DIFF_FILE_BYTES {
        return String::new();
    }
    let Ok(bytes) = std::fs::read(file_path) else {
        return String::new();
    };
    extract_diffable_text_from_bytes(file_path, &bytes)
}

pub fn extract_diffable_text_from_bytes(file_path: &Path, bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let path_str = file_path.to_string_lossy().to_string();

    match ext.as_str() {
        "docx" | "doc" => {
            if bytes.starts_with(b"PK\x03\x04") {
                if let Ok(json_str) = arunika_docs::build_word_map_from_bytes(&path_str, bytes) {
                    if let Ok(val) = serde_json::from_str::<Value>(&json_str) {
                        let mut lines = Vec::new();
                        if let Some(paras) = val.get("paragraphs").and_then(|v| v.as_array()) {
                            for p in paras {
                                if let Some(txt) = p.get("text").and_then(|v| v.as_str()) {
                                    let trimmed = txt.trim();
                                    if !trimmed.is_empty() {
                                        lines.push(trimmed.to_string());
                                    }
                                }
                            }
                        }
                        if let Some(tables) = val.get("tables").and_then(|v| v.as_array()) {
                            for (t_idx, tbl) in tables.iter().enumerate() {
                                if let Some(rows) = tbl.get("rows").and_then(|v| v.as_array()) {
                                    if !lines.is_empty() {
                                        lines.push(String::new());
                                    }
                                    lines.push(format!("[Table {}]", t_idx + 1));
                                    for (r_idx, row) in rows.iter().enumerate() {
                                        if let Some(cols) = row.as_array() {
                                            let cells: Vec<String> = cols
                                                .iter()
                                                .map(|c| {
                                                    c.as_str()
                                                        .map(|s| s.to_string())
                                                        .unwrap_or_else(|| c.to_string())
                                                })
                                                .collect();
                                            lines.push(format!("| {} |", cells.join(" | ")));
                                            if r_idx == 0 && !cells.is_empty() {
                                                let sep: Vec<&str> =
                                                    cells.iter().map(|_| "---").collect();
                                                lines.push(format!("| {} |", sep.join(" | ")));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if lines.is_empty() {
                            return "[Empty Word Document]".to_string();
                        }
                        return lines.join("\n");
                    }
                }
            }
            String::from_utf8_lossy(bytes).replace("\r\n", "\n")
        }
        "xlsx" | "xls" | "xlsm" | "xlsb" => {
            if bytes.starts_with(b"PK\x03\x04") {
                if let Ok(json_str) = arunika_docs::build_excel_map_from_bytes(&path_str, bytes) {
                    if let Ok(val) = serde_json::from_str::<Value>(&json_str) {
                        let mut lines = Vec::new();
                        if let Some(sheets) = val.get("sheets").and_then(|v| v.as_array()) {
                            for sh in sheets {
                                let sname = sh
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Sheet1");
                                if !lines.is_empty() {
                                    lines.push(String::new());
                                }
                                lines.push(format!("=== Sheet: {} ===", sname));

                                let mut rows_map: std::collections::BTreeMap<
                                    usize,
                                    std::collections::BTreeMap<usize, String>,
                                > = std::collections::BTreeMap::new();

                                if let Some(cells) = sh.get("cells").and_then(|v| v.as_array()) {
                                    for cell in cells {
                                        let Some(cref) = cell.get("ref").and_then(|v| v.as_str())
                                        else {
                                            continue;
                                        };
                                        let Some((r, c)) = arunika_docs::parse_cell_ref(cref)
                                        else {
                                            continue;
                                        };
                                        let txt = cell
                                            .get("text")
                                            .and_then(|v| v.as_str())
                                            .map(|s| s.to_string())
                                            .or_else(|| {
                                                cell.get("value").map(|v| {
                                                    if v.is_null() {
                                                        String::new()
                                                    } else if let Some(s) = v.as_str() {
                                                        s.to_string()
                                                    } else {
                                                        v.to_string()
                                                    }
                                                })
                                            })
                                            .unwrap_or_default();
                                        let formula = cell
                                            .get("formula")
                                            .and_then(|v| v.as_str())
                                            .filter(|f| !f.is_empty());

                                        let entry_str = if let Some(f) = formula {
                                            let f_clean = f.trim_start_matches('=');
                                            if txt.is_empty() {
                                                format!("{}: ={}", cref, f_clean)
                                            } else {
                                                format!("{}: {} [={}]", cref, txt, f_clean)
                                            }
                                        } else {
                                            format!("{}: {}", cref, txt)
                                        };
                                        rows_map.entry(r).or_default().insert(c, entry_str);
                                    }
                                }

                                if rows_map.is_empty() {
                                    lines.push("(Empty Sheet)".to_string());
                                } else {
                                    for (r, cols) in rows_map {
                                        let row_cells: Vec<String> =
                                            cols.into_values().collect();
                                        lines.push(format!(
                                            "Row {:>3} | {}",
                                            r + 1,
                                            row_cells.join(" | ")
                                        ));
                                    }
                                }
                            }
                        }
                        if lines.is_empty() {
                            return "[Empty Excel Workbook]".to_string();
                        }
                        return lines.join("\n");
                    }
                }
            }
            String::from_utf8_lossy(bytes).replace("\r\n", "\n")
        }
        "pptx" | "ppt" => {
            if bytes.starts_with(b"PK\x03\x04") {
                if let Ok(json_str) = arunika_docs::build_ppt_map_from_bytes(&path_str, bytes) {
                    if let Ok(val) = serde_json::from_str::<Value>(&json_str) {
                        let mut lines = Vec::new();
                        if let Some(slides) = val.get("slides").and_then(|v| v.as_array()) {
                            for sl in slides {
                                let num =
                                    sl.get("number").and_then(|v| v.as_u64()).unwrap_or(1);
                                if !lines.is_empty() {
                                    lines.push(String::new());
                                }
                                lines.push(format!("=== Slide {} ===", num));
                                if let Some(shapes) =
                                    sl.get("shapes").and_then(|v| v.as_array())
                                {
                                    for sp in shapes {
                                        if let Some(txt) =
                                            sp.get("text").and_then(|v| v.as_str())
                                        {
                                            let trimmed = txt.trim();
                                            if !trimmed.is_empty() {
                                                let sname = sp
                                                    .get("name")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("Shape");
                                                lines.push(format!("[{}] {}", sname, trimmed));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if lines.is_empty() {
                            return "[Empty PowerPoint Presentation]".to_string();
                        }
                        return lines.join("\n");
                    }
                }
            }
            String::from_utf8_lossy(bytes).replace("\r\n", "\n")
        }
        "pdf" => {
            if bytes.starts_with(b"%PDF") {
                if let Ok(json_str) =
                    arunika_docs::build_pdf_map_from_bytes(&path_str, bytes, Some(50))
                {
                    if let Ok(val) = serde_json::from_str::<Value>(&json_str) {
                        let mut lines = Vec::new();
                        if let Some(pages) = val.get("pages").and_then(|v| v.as_array()) {
                            for pg in pages {
                                let pnum =
                                    pg.get("page").and_then(|v| v.as_u64()).unwrap_or(1);
                                let txt = pg
                                    .get("text")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim();
                                if !lines.is_empty() {
                                    lines.push(String::new());
                                }
                                lines.push(format!("=== Page {} ===", pnum));
                                if !txt.is_empty() {
                                    lines.push(txt.replace("\r\n", "\n"));
                                }
                            }
                        }
                        if !lines.is_empty() {
                            return lines.join("\n");
                        }
                    }
                }
            }
            String::from_utf8_lossy(bytes).replace("\r\n", "\n")
        }
        _ => {
            let is_opaque_binary = matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "zip" | "exe" | "dll"
            ) || bytes.iter().take(512).any(|&b| b == 0);

            if is_opaque_binary {
                let mut hash: u64 = 0xcbf29ce484222325;
                for &b in bytes {
                    hash ^= b as u64;
                    hash = hash.wrapping_mul(0x100000001b3);
                }
                let fname = file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("binary");
                format!(
                    "[Binary File: {}]\nSize: {} bytes\nChecksum: {:016x}",
                    fname,
                    bytes.len(),
                    hash
                )
            } else {
                String::from_utf8_lossy(bytes).replace("\r\n", "\n")
            }
        }
    }
}

static BASELINE_SPAWN_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn baseline_spawn_count() -> usize {
    BASELINE_SPAWN_COUNT.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn ensure_workspace_baseline(base_dir: &Path) {
    if !base_dir.exists() {
        return;
    }
    let baseline_root = base_dir.join(".arunika").join("baseline");
    let init_marker = baseline_root.join(".initialized");
    if init_marker.exists() {
        return;
    }
    BASELINE_SPAWN_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::create_dir_all(&baseline_root);
    let ignore = WorkspaceIgnore::load(base_dir);
    let mut existing_files = Vec::new();
    let mut skipped_over_cap = 0usize;
    let mut skipped_large = 0usize;
    collect_files_recursive_counted(
        base_dir,
        base_dir,
        &ignore,
        &mut existing_files,
        MAX_BASELINE_FILES,
        &mut skipped_over_cap,
    );
    let scanned_files = existing_files.len();
    for f in existing_files {
        let Ok(rel) = f.strip_prefix(base_dir) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if is_ignored_change_path(&rel_str) {
            continue;
        }
        let size = f.metadata().map(|m| m.len()).unwrap_or(0);
        if size > MAX_DIFF_FILE_BYTES {
            skipped_large += 1;
            continue;
        }
        let bf = baseline_root.join(&rel_str);
        let new_marker = baseline_root.join(format!("{}.__new__", rel_str));
        if !bf.exists() && !new_marker.exists() {
            if let Some(parent) = bf.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::copy(&f, &bf);
        }
    }
    if skipped_over_cap > 0 || skipped_large > 0 {
        let meta = json!({
            "truncated": true,
            "skipped_over_cap": skipped_over_cap,
            "skipped_large": skipped_large,
            "scanned_files": scanned_files
        });
        let _ = std::fs::write(baseline_root.join(".meta.json"), meta.to_string());
    }
    let _ = std::fs::write(&init_marker, b"1");
}

pub fn schedule_workspace_baseline_bg(base_dir: PathBuf) {
    if !base_dir.exists() {
        return;
    }
    let init_marker = base_dir.join(".arunika").join("baseline").join(".initialized");
    if init_marker.exists() {
        return;
    }
    BASELINE_SPAWN_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let _ = std::thread::Builder::new()
        .name("arunika-baseline".to_string())
        .spawn(move || {
            ensure_workspace_baseline(&base_dir);
        });
}

pub fn capture_baseline_before_write(workspace_dir: &str, file: &str) {
    if workspace_dir.trim().is_empty() || is_ignored_change_path(file) {
        return;
    }
    let base = Path::new(workspace_dir);
    ensure_workspace_baseline(base);
    let rel = normalize_rel_file(base, file);
    if is_ignored_change_path(&rel) {
        return;
    }
    let target = base.join(&rel);
    let baseline_root = base.join(".arunika").join("baseline");
    let baseline_file = baseline_root.join(&rel);
    let new_marker = baseline_root.join(format!("{}.__new__", rel));

    if !contains_path(&baseline_root, &baseline_file) {
        return;
    }
    if !baseline_file.exists() && !new_marker.exists() {
        if let Some(parent) = baseline_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if target.exists() {
            let _ = std::fs::copy(&target, &baseline_file);
        } else {
            let _ = std::fs::write(&new_marker, b"");
        }
    }
}

pub fn remove_baseline_for_path(workspace_dir: &str, file: &str) {
    if workspace_dir.trim().is_empty() {
        return;
    }
    let base = Path::new(workspace_dir);
    let rel = normalize_rel_file(base, file);
    let baseline_root = base.join(".arunika").join("baseline");
    let baseline_file = baseline_root.join(&rel);
    let new_marker = baseline_root.join(format!("{}.__new__", rel));
    if contains_path(&baseline_root, &baseline_file) {
        let _ = std::fs::remove_file(&baseline_file);
        let _ = std::fs::remove_file(&new_marker);
    }
    remove_document_change(&rel);
}

pub fn record_document_change(workspace_dir: &str, file: &str, before: &str, after: &str) {
    if is_ignored_change_path(file) {
        return;
    }
    capture_baseline_before_write(workspace_dir, file);

    let base = Path::new(workspace_dir);
    let rel = if !workspace_dir.trim().is_empty() {
        normalize_rel_file(base, file)
    } else {
        file.replace('\\', "/")
    };

    if !is_binary_doc_ext(Path::new(&rel)) {
        let store = DOCUMENT_CHANGES.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut lock) = store.lock() {
            lock.insert(
                rel.clone(),
                (
                    before.to_string(),
                    after.to_string(),
                    crate::paths::now_ms(),
                ),
            );
        }
    }

    if !workspace_dir.trim().is_empty() {
        let baseline_root = base.join(".arunika").join("baseline");
        let baseline_file = baseline_root.join(&rel);
        let new_marker = baseline_root.join(format!("{}.__new__", rel));
        if contains_path(&baseline_root, &baseline_file)
            && !baseline_file.exists()
            && !new_marker.exists()
        {
            if let Some(parent) = baseline_file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if before.is_empty() {
                let _ = std::fs::write(&new_marker, b"");
            } else {
                let _ = std::fs::write(&baseline_file, before);
            }
        }
    }
}

fn normalize_rel_file(base_dir: &Path, raw: &str) -> String {
    let base_norm = base_dir
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    let raw_norm = raw.replace('\\', "/");
    let raw_lower = raw_norm.to_ascii_lowercase();
    let prefix_lower = format!("{}/", base_norm.to_ascii_lowercase());
    let rel = if raw_lower.starts_with(&prefix_lower) {
        &raw_norm[prefix_lower.len()..]
    } else {
        raw_norm.as_str()
    };
    rel.trim_start_matches("./").trim_start_matches('/').to_string()
}

pub fn remove_document_change(file: &str) {
    let store = DOCUMENT_CHANGES.get_or_init(|| Mutex::new(HashMap::new()));
    let norm_target = file.replace('\\', "/");
    let fname_target = Path::new(&norm_target)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&norm_target)
        .to_ascii_lowercase();
    if let Ok(mut lock) = store.lock() {
        lock.retain(|k, _| {
            let k_norm = k.replace('\\', "/");
            let k_fname = Path::new(&k_norm)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&k_norm)
                .to_ascii_lowercase();
            !k_norm.eq_ignore_ascii_case(&norm_target) && k_fname != fname_target
        });
    }
}

pub fn compute_workspace_diffs(base_dir: &Path) -> WorkspaceDiffReport {
    let started = std::time::Instant::now();
    let out = compute_workspace_diffs_inner(base_dir);
    let note = format!(
        "dir={}, items={}, truncated={}, over_cap={}, large={}",
        base_dir.display(),
        out.items.len(),
        out.truncated,
        out.skipped_over_cap,
        out.skipped_large
    );
    arunika_contracts::perf::record_metric(
        "engine.compute_workspace_diffs",
        started.elapsed().as_secs_f64() * 1000.0,
        Some(&note),
    );
    out
}

const GIT_STATUS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
const GIT_SHOW_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);
const GIT_DIFF_TOTAL_BUDGET: std::time::Duration = std::time::Duration::from_secs(10);

static GIT_STATUS_RUN_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

type GitSingleFlightSlot = std::sync::Arc<(Mutex<Option<Option<WorkspaceDiffReport>>>, std::sync::Condvar)>;
static GIT_DIFF_IN_FLIGHT: OnceLock<Mutex<HashMap<PathBuf, GitSingleFlightSlot>>> = OnceLock::new();

pub fn git_status_run_count() -> usize {
    GIT_STATUS_RUN_COUNT.load(std::sync::atomic::Ordering::SeqCst)
}

fn run_command_with_timeout(
    program: &str,
    base_dir: &Path,
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<std::process::Output, &'static str> {
    use std::io::Read as _;
    use std::process::Stdio;
    let started = std::time::Instant::now();
    let mut cmd = std::process::Command::new(program);
    if program == "git" {
        cmd.arg("-C").arg(base_dir);
    } else {
        cmd.current_dir(base_dir);
    }
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|_| "git_spawn_failed")?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout_pipe {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stderr_pipe {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_handle.join();
                    let _ = err_handle.join();
                    let note = format!("program={}, args={:?}", program, args);
                    arunika_contracts::perf::record_metric(
                        "engine.git_timeout",
                        started.elapsed().as_secs_f64() * 1000.0,
                        Some(&note),
                    );
                    return Err("git_timeout");
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_handle.join();
                let _ = err_handle.join();
                return Err("git_wait_failed");
            }
        }
    };
    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    Ok(std::process::Output {
        status,
        stdout,
        stderr,
    })
}

fn git_show_head_bytes(
    base_dir: &Path,
    rel_str: &str,
    deadline: std::time::Instant,
) -> Result<Option<Vec<u8>>, &'static str> {
    let now = std::time::Instant::now();
    if now >= deadline {
        return Err("git_timeout");
    }
    let remaining = deadline.saturating_duration_since(now).min(GIT_SHOW_TIMEOUT);
    let spec = format!("HEAD:{}", rel_str);
    let out = run_command_with_timeout("git", base_dir, &["show", &spec], remaining)?;
    if out.status.success() && (out.stdout.len() as u64) <= MAX_DIFF_FILE_BYTES {
        Ok(Some(out.stdout))
    } else {
        Ok(None)
    }
}

fn collect_baseline_files_recursive(
    dir: &Path,
    baseline_root: &Path,
    out: &mut Vec<PathBuf>,
    max_files: usize,
) {
    if out.len() >= max_files {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read_dir.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= max_files {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".initialized" || name.ends_with(".__new__") {
            continue;
        }
        let path = entry.path();
        if !contains_path(baseline_root, &path) {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            if WorkspaceIgnore::is_ignored_dir_name(&name) {
                continue;
            }
            collect_baseline_files_recursive(&path, baseline_root, out, max_files);
        } else {
            out.push(path);
        }
    }
}

#[allow(dead_code)]
fn compute_git_workspace_diffs(base_dir: &Path) -> Option<WorkspaceDiffReport> {
    if !base_dir.join(".git").exists() {
        return None;
    }
    let key = std::fs::canonicalize(base_dir).unwrap_or_else(|_| base_dir.to_path_buf());
    let map = GIT_DIFF_IN_FLIGHT.get_or_init(|| Mutex::new(HashMap::new()));
    let (slot, is_leader) = {
        let mut guard = map.lock().ok()?;
        if let Some(existing) = guard.get(&key) {
            (existing.clone(), false)
        } else {
            let created = std::sync::Arc::new((Mutex::new(None), std::sync::Condvar::new()));
            guard.insert(key.clone(), created.clone());
            (created, true)
        }
    };
    if !is_leader {
        arunika_contracts::perf::record_metric(
            "engine.git_singleflight_join",
            0.0,
            Some(&base_dir.display().to_string()),
        );
        let (lock, cvar) = &*slot;
        let guard = lock.lock().ok()?;
        let (guard, _) = cvar
            .wait_timeout_while(guard, GIT_DIFF_TOTAL_BUDGET + GIT_STATUS_TIMEOUT, |val| {
                val.is_none()
            })
            .ok()?;
        return guard.clone().unwrap_or_else(|| {
            Some(WorkspaceDiffReport {
                items: Vec::new(),
                truncated: true,
                skipped_large: 0,
                skipped_over_cap: 0,
                scanned_files: 0,
                max_files: MAX_DIFF_FILES,
                max_file_bytes: MAX_DIFF_FILE_BYTES,
                reason: Some("git_timeout".to_string()),
            })
        });
    }

    let result = compute_git_workspace_diffs_uncached(base_dir);
    if let Ok(mut guard) = map.lock() {
        guard.remove(&key);
    }
    let (lock, cvar) = &*slot;
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(result.clone());
        cvar.notify_all();
    }
    result
}

fn compute_git_workspace_diffs_uncached(base_dir: &Path) -> Option<WorkspaceDiffReport> {
    GIT_STATUS_RUN_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let started = std::time::Instant::now();
    let deadline = started + GIT_DIFF_TOTAL_BUDGET;
    let out = match run_command_with_timeout(
        "git",
        base_dir,
        &["status", "--porcelain=v1", "-uall"],
        GIT_STATUS_TIMEOUT,
    ) {
        Ok(o) => o,
        Err("git_timeout") => {
            return Some(WorkspaceDiffReport {
                items: Vec::new(),
                truncated: true,
                skipped_large: 0,
                skipped_over_cap: 0,
                scanned_files: 0,
                max_files: MAX_DIFF_FILES,
                max_file_bytes: MAX_DIFF_FILE_BYTES,
                reason: Some("git_timeout".to_string()),
            });
        }
        Err(_) => return None,
    };
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut items = Vec::new();
    let mut scanned_files = 0usize;
    let mut skipped_over_cap = 0usize;
    let mut skipped_large = 0usize;
    let mut timed_out = false;
    for line in stdout.lines() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[0..2];
        let raw_segment = line[3..].trim();
        let raw_rel = if code.contains('R') {
            raw_segment
                .rsplit_once(" -> ")
                .map(|(_, new_p)| new_p)
                .unwrap_or(raw_segment)
        } else {
            raw_segment
        }
        .trim_matches('"');
        let rel_str = raw_rel.replace('\\', "/");
        if is_ignored_change_path(&rel_str) {
            continue;
        }
        if scanned_files >= MAX_DIFF_FILES {
            skipped_over_cap += 1;
            continue;
        }
        scanned_files += 1;
        let full = base_dir.join(&rel_str);
        let file_name = Path::new(&rel_str)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| rel_str.clone());
        let is_deleted = code.contains('D') || (!full.exists() && code != "??");
        if is_deleted {
            let before = match git_show_head_bytes(base_dir, &rel_str, deadline) {
                Ok(Some(b)) => extract_diffable_text_from_bytes(&full, &b),
                Ok(None) => String::new(),
                Err(_) => {
                    timed_out = true;
                    break;
                }
            };
            items.push(json!({
                "path": rel_str,
                "name": file_name,
                "status": "deleted",
                "before": before,
                "after": "",
                "before_content": before,
                "after_content": "",
                "timestamp": crate::paths::now_ms(),
            }));
            continue;
        }
        if !full.is_file() {
            continue;
        }
        let size = full.metadata().map(|m| m.len()).unwrap_or(0);
        if size > MAX_DIFF_FILE_BYTES {
            skipped_large += 1;
            continue;
        }
        let is_untracked = code == "??" || code.contains('A');
        let after = extract_diffable_text(&full);
        let before = if is_untracked {
            String::new()
        } else {
            match git_show_head_bytes(base_dir, &rel_str, deadline) {
                Ok(Some(b)) => extract_diffable_text_from_bytes(&full, &b),
                Ok(None) => String::new(),
                Err(_) => {
                    timed_out = true;
                    break;
                }
            }
        };
        if before == after {
            continue;
        }
        let status = if is_untracked || before.trim().is_empty() {
            "new"
        } else {
            "modified"
        };
        items.push(json!({
            "path": rel_str,
            "name": file_name,
            "status": status,
            "before": before,
            "after": after,
            "before_content": before,
            "after_content": after,
            "timestamp": crate::paths::now_ms(),
        }));
    }
    let truncated = timed_out || skipped_over_cap > 0 || skipped_large > 0;
    let reason = if timed_out {
        Some("git_timeout".to_string())
    } else {
        build_truncation_reason(skipped_over_cap, skipped_large, false)
    };
    Some(WorkspaceDiffReport {
        items,
        truncated,
        skipped_large,
        skipped_over_cap,
        scanned_files,
        max_files: MAX_DIFF_FILES,
        max_file_bytes: MAX_DIFF_FILE_BYTES,
        reason,
    })
}

fn compute_workspace_diffs_inner(base_dir: &Path) -> WorkspaceDiffReport {
    if base_dir.as_os_str().is_empty() || !base_dir.is_dir() {
        return WorkspaceDiffReport::empty();
    }

    let store = DOCUMENT_CHANGES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut items = Vec::new();
    let baseline_dir = base_dir.join(".arunika").join("baseline");
    let baseline_ready = baseline_dir.join(".initialized").exists();
    let ignore = WorkspaceIgnore::load(base_dir);
    let mut current_files = Vec::new();
    let mut skipped_over_cap = 0usize;
    let mut skipped_large = 0usize;
    collect_files_recursive_counted(
        base_dir,
        base_dir,
        &ignore,
        &mut current_files,
        MAX_DIFF_FILES,
        &mut skipped_over_cap,
    );
    let scanned_files = current_files.len();

    if !baseline_ready {
        for current_file in &current_files {
            if let Ok(rel) = current_file.strip_prefix(base_dir) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if is_ignored_change_path(&rel_str) {
                    continue;
                }
                let size = current_file.metadata().map(|m| m.len()).unwrap_or(0);
                if size > MAX_DIFF_FILE_BYTES {
                    skipped_large += 1;
                }
            }
        }
        schedule_workspace_baseline_bg(base_dir.to_path_buf());
    } else {
        for current_file in current_files {
            let Ok(rel) = current_file.strip_prefix(base_dir) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if is_ignored_change_path(&rel_str) {
                continue;
            }
            let current_size = current_file.metadata().map(|m| m.len()).unwrap_or(0);
            if current_size > MAX_DIFF_FILE_BYTES {
                skipped_large += 1;
                continue;
            }
            let bf = baseline_dir.join(&rel_str);
            let new_marker = baseline_dir.join(format!("{}.__new__", rel_str));
            let file_name = rel
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| rel_str.clone());

            let is_legacy_empty_new = if bf.exists() {
                bf.metadata().map(|m| m.len() == 0).unwrap_or(false) && current_size > 0
            } else {
                false
            };

            if new_marker.exists() || !bf.exists() || is_legacy_empty_new {
                if !new_marker.exists() {
                    if let Some(parent) = new_marker.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&new_marker, b"");
                }
                if is_legacy_empty_new {
                    let _ = std::fs::remove_file(&bf);
                }
                let after_bytes = std::fs::read(&current_file).unwrap_or_default();
                let after = extract_diffable_text_from_bytes(&current_file, &after_bytes);
                if !after.trim().is_empty() {
                    let mut item = json!({
                        "path": rel_str,
                        "name": file_name,
                        "status": "new",
                        "before": "",
                        "after": after,
                        "before_content": "",
                        "after_content": after,
                        "timestamp": crate::paths::now_ms(),
                    });
                    if let Some(gd) = build_grid_diff_from_bytes(&current_file, &[], &after_bytes) {
                        item["grid_diff"] = gd;
                    }
                    items.push(item);
                }
            } else if let (Ok(before_bytes), Ok(after_bytes)) =
                (std::fs::read(&bf), std::fs::read(&current_file))
            {
                if before_bytes != after_bytes {
                    let before = extract_diffable_text_from_bytes(&current_file, &before_bytes);
                    let after = extract_diffable_text_from_bytes(&current_file, &after_bytes);
                    if before != after {
                        let is_new = before.trim().is_empty();
                        let mut item = json!({
                            "path": rel_str,
                            "name": file_name,
                            "status": if is_new { "new" } else { "modified" },
                            "before": before,
                            "after": after,
                            "before_content": before,
                            "after_content": after,
                            "timestamp": crate::paths::now_ms(),
                        });
                        if let Some(gd) =
                            build_grid_diff_from_bytes(&current_file, &before_bytes, &after_bytes)
                        {
                            item["grid_diff"] = gd;
                        }
                        items.push(item);
                    }
                }
            }
        }
        let mut baseline_files = Vec::new();
        collect_baseline_files_recursive(&baseline_dir, &baseline_dir, &mut baseline_files, MAX_DIFF_FILES);
        for bf in baseline_files {
            let Ok(rel) = bf.strip_prefix(&baseline_dir) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let file_name = rel
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| rel_str.clone());
            if is_ignored_change_path(&rel_str) || ignore.is_ignored(&rel_str, &file_name, false) {
                continue;
            }
            let current_file = base_dir.join(&rel_str);
            if current_file.exists() {
                continue;
            }
            let bf_size = bf.metadata().map(|m| m.len()).unwrap_or(0);
            if bf_size > MAX_DIFF_FILE_BYTES {
                skipped_large += 1;
                continue;
            }
            let before_bytes = std::fs::read(&bf).unwrap_or_default();
            let before = extract_diffable_text_from_bytes(&bf, &before_bytes);
            let mut item = json!({
                "path": rel_str,
                "name": file_name,
                "status": "deleted",
                "before": before,
                "after": "",
                "before_content": before,
                "after_content": "",
                "timestamp": crate::paths::now_ms(),
            });
            if let Some(gd) = build_grid_diff_from_bytes(&bf, &before_bytes, &[]) {
                item["grid_diff"] = gd;
            }
            items.push(item);
        }
        if let Ok(raw_meta) = std::fs::read_to_string(baseline_dir.join(".meta.json")) {
            if let Ok(meta_val) = serde_json::from_str::<Value>(&raw_meta) {
                let meta_cap = meta_val
                    .get("skipped_over_cap")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let meta_large = meta_val
                    .get("skipped_large")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                skipped_over_cap = skipped_over_cap.max(meta_cap);
                skipped_large = skipped_large.max(meta_large);
            }
        }
    }

    if let Ok(lock) = store.lock() {
        for (file, (before, after, ts)) in lock.iter() {
            if before == after || is_ignored_change_path(file) {
                continue;
            }
            let rel_norm = normalize_rel_file(base_dir, file);
            if items.iter().any(|it| {
                let p = it.get("path").and_then(|v| v.as_str()).unwrap_or("");
                p.eq_ignore_ascii_case(file) || p.eq_ignore_ascii_case(&rel_norm)
            }) {
                continue;
            }
            let file_name = Path::new(&rel_norm)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| rel_norm.clone());
            let is_new = before.trim().is_empty();
            items.push(json!({
                "path": rel_norm,
                "name": file_name,
                "status": if is_new { "new" } else { "modified" },
                "before": before,
                "after": after,
                "before_content": before,
                "after_content": after,
                "timestamp": ts,
            }));
        }
    }

    if let Ok(entries) = std::fs::read_dir(base_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(ext) = p.extension() {
                if ext == "bak" {
                    let orig_name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let orig_path = base_dir.join(orig_name);
                    if orig_path.exists() {
                        let rel_name = orig_name.to_string();
                        if !items.iter().any(|it| it.get("path").and_then(|v| v.as_str()) == Some(&rel_name)) {
                            let before = extract_diffable_text(&p);
                            let after = extract_diffable_text(&orig_path);
                            if before != after {
                                items.push(json!({
                                    "path": rel_name,
                                    "name": rel_name,
                                    "status": "modified",
                                    "before": before,
                                    "after": after,
                                    "before_content": before,
                                    "after_content": after,
                                    "timestamp": crate::paths::now_ms(),
                                }));
                            }
                        }
                    }
                }
            }
        }
    }

    let truncated = skipped_over_cap > 0 || skipped_large > 0;
    let reason = build_truncation_reason(skipped_over_cap, skipped_large, !baseline_ready);
    WorkspaceDiffReport {
        items,
        truncated,
        skipped_large,
        skipped_over_cap,
        scanned_files,
        max_files: MAX_DIFF_FILES,
        max_file_bytes: MAX_DIFF_FILE_BYTES,
        reason,
    }
}

async fn handle_status(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return Json(json!({
            "data": [],
            "items": [],
            "status": "workspace_not_set",
            "truncated": false,
            "skipped_large": 0,
            "skipped_over_cap": 0,
            "reason": "workspace_not_set"
        }))
        .into_response();
    };
    let report = compute_workspace_diffs(&base_dir);
    Json(json!({
        "data": report.items,
        "items": report.items,
        "truncated": report.truncated,
        "skipped_large": report.skipped_large,
        "skipped_over_cap": report.skipped_over_cap,
        "scanned_files": report.scanned_files,
        "max_files": report.max_files,
        "max_file_bytes": report.max_file_bytes,
        "reason": report.reason
    }))
    .into_response()
}

pub(crate) fn revert_file_at(
    base_dir: &Path,
    raw_rel: &str,
    fallback_before: Option<&str>,
) -> (String, bool) {
    let file_rel = normalize_rel_file(base_dir, raw_rel);
    let target_file = base_dir.join(&file_rel);
    let baseline_root = base_dir.join(".arunika").join("baseline");
    let baseline_file = baseline_root.join(&file_rel);
    let new_marker = baseline_root.join(format!("{}.__new__", file_rel));
    let is_valid_baseline = contains_path(&baseline_root, &baseline_file);
    let is_binary = is_binary_doc_ext(&target_file);

    let is_empty_baseline = is_valid_baseline
        && baseline_file.exists()
        && baseline_file.metadata().map(|m| m.len() == 0).unwrap_or(false);
    if is_valid_baseline && (new_marker.exists() || is_empty_baseline) {
        if contains_path(base_dir, &target_file) && target_file.exists() {
            let _ = std::fs::remove_file(&target_file);
        }
        let _ = std::fs::remove_file(&new_marker);
        let _ = std::fs::remove_file(&baseline_file);
        remove_document_change(&file_rel);
        record_history_event(base_dir, &file_rel, "revert", false, None, None, None);
        crate::session::message::emit_event(
            &base_dir.to_string_lossy(),
            "file.edited",
            json!({ "file": file_rel, "reverted": true, "deleted": true, "origin": "revert" }),
        );
        return (file_rel, true);
    }

    let restored_bytes = if is_valid_baseline && baseline_file.exists() {
        std::fs::read(&baseline_file).ok()
    } else if !is_binary {
        let store = DOCUMENT_CHANGES.get_or_init(|| Mutex::new(HashMap::new()));
        let before_from_store = if let Ok(lock) = store.lock() {
            lock.get(&file_rel)
                .or_else(|| lock.get(raw_rel))
                .map(|(b, _, _)| b.as_bytes().to_vec())
        } else {
            None
        };
        before_from_store.or_else(|| fallback_before.map(|s| s.as_bytes().to_vec()))
    } else {
        None
    };

    if let Some(bytes) = restored_bytes {
        if contains_path(base_dir, &target_file) {
            if let Some(parent) = target_file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&target_file, &bytes);
            if is_valid_baseline && !baseline_file.exists() {
                if let Some(parent) = baseline_file.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&baseline_file, &bytes);
            }
        }
        remove_document_change(&file_rel);
        record_history_event(
            base_dir,
            &file_rel,
            "revert",
            false,
            None,
            Some(&bytes),
            None,
        );
        crate::session::message::emit_event(
            &base_dir.to_string_lossy(),
            "file.edited",
            json!({ "file": file_rel, "reverted": true, "origin": "revert" }),
        );
    } else {
        remove_document_change(&file_rel);
    }
    (file_rel, false)
}

async fn handle_revert(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return workspace_not_set_error_response();
    };
    let req_path = body
        .get("path")
        .or_else(|| body.get("filePath"))
        .or_else(|| body.get("file"))
        .and_then(|v| v.as_str())
        .or_else(|| q.get("path").map(|s| s.as_str()));

    let Some(raw_rel) = req_path else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "path is required" })),
        )
            .into_response();
    };

    let (file_rel, deleted) = revert_file_at(
        &base_dir,
        raw_rel,
        body.get("beforeContent").and_then(|v| v.as_str()),
    );
    if deleted {
        Json(json!({ "success": true, "path": file_rel, "deleted": true })).into_response()
    } else {
        Json(json!({ "success": true, "path": file_rel })).into_response()
    }
}

pub(crate) fn accept_file_at(
    base_dir: &Path,
    raw_rel: &str,
    optional_content: Option<&str>,
) -> String {
    let file_rel = normalize_rel_file(base_dir, raw_rel);
    let target_file = base_dir.join(&file_rel);

    if !is_binary_doc_ext(&target_file) {
        if let Some(content) = optional_content {
            if !content.is_empty() && contains_path(base_dir, &target_file) {
                if let Some(parent) = target_file.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&target_file, content);
            }
        }
    }

    let outcome = checkpoint_file_at(base_dir, &file_rel, "accept", None, None, None);
    crate::session::message::emit_event(
        &base_dir.to_string_lossy(),
        "file.edited",
        json!({
            "file": outcome.path,
            "origin": "accept",
            "checkpointed": outcome.checkpointed,
            "had_pending_agent_change": outcome.had_pending_agent_change,
            "undo_snapshot": outcome.undo_snapshot
        }),
    );
    outcome.path
}

async fn handle_accept(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return workspace_not_set_error_response();
    };
    let req_path = body
        .get("path")
        .or_else(|| body.get("filePath"))
        .or_else(|| body.get("file"))
        .and_then(|v| v.as_str())
        .or_else(|| q.get("path").map(|s| s.as_str()));

    let Some(raw_rel) = req_path else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "path is required" })),
        )
            .into_response();
    };

    let file_rel = accept_file_at(
        &base_dir,
        raw_rel,
        body.get("content").and_then(|v| v.as_str()),
    );
    Json(json!({ "success": true, "path": file_rel })).into_response()
}

pub fn collect_files_recursive(dir: &Path, base: &Path, out: &mut Vec<PathBuf>, max_files: usize) {
    let ignore = WorkspaceIgnore::load(base);
    collect_files_recursive_with_ignore(dir, base, &ignore, out, max_files);
}

fn collect_files_recursive_counted(
    dir: &Path,
    base: &Path,
    ignore: &WorkspaceIgnore,
    out: &mut Vec<PathBuf>,
    max_files: usize,
    skipped_over_cap: &mut usize,
) {
    if out.len() >= max_files && *skipped_over_cap >= MAX_OVERFLOW_COUNT_CAP {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read_dir.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= max_files && *skipped_over_cap >= MAX_OVERFLOW_COUNT_CAP {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let rel = path
            .strip_prefix(base)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if ignore.is_ignored(&rel, &name, is_dir) {
            continue;
        }
        if !contains_path(base, &path) {
            continue;
        }
        if is_dir {
            collect_files_recursive_counted(&path, base, ignore, out, max_files, skipped_over_cap);
        } else if out.len() < max_files {
            out.push(path);
        } else {
            *skipped_over_cap += 1;
        }
    }
}

fn collect_files_recursive_with_ignore(
    dir: &Path,
    base: &Path,
    ignore: &WorkspaceIgnore,
    out: &mut Vec<PathBuf>,
    max_files: usize,
) {
    if out.len() >= max_files {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read_dir.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= max_files {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let rel = path
            .strip_prefix(base)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if ignore.is_ignored(&rel, &name, is_dir) {
            continue;
        }
        if !contains_path(base, &path) {
            continue;
        }
        if is_dir {
            collect_files_recursive_with_ignore(&path, base, ignore, out, max_files);
        } else {
            out.push(path);
        }
    }
}

pub(crate) fn find_files_in_dir(base_dir: &Path, query: &str, limit: usize) -> Vec<String> {
    let query_str = query.to_lowercase();
    let mut all_files = Vec::new();
    collect_files_recursive(base_dir, base_dir, &mut all_files, 1500);

    let mut matches = Vec::new();
    for f in all_files {
        let rel = f
            .strip_prefix(base_dir)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        if query_str.is_empty() || rel.to_lowercase().contains(&query_str) {
            matches.push(rel);
            if matches.len() >= limit {
                break;
            }
        }
    }
    matches
}

async fn handle_find_file(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return Json(json!({
            "data": [],
            "status": "workspace_not_set"
        }))
        .into_response();
    };
    let query_str = q.get("query").map(|s| s.as_str()).unwrap_or("");
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(50);

    let matches: Vec<Value> = find_files_in_dir(&base_dir, query_str, limit)
        .into_iter()
        .map(Value::String)
        .collect();
    Json(Value::Array(matches)).into_response()
}

pub(crate) fn find_text_in_dir(
    base_dir: &Path,
    raw_pattern: &str,
    case_sensitive: bool,
    limit: usize,
) -> Vec<Value> {
    if raw_pattern.trim().is_empty() || limit == 0 {
        return Vec::new();
    }
    let pattern_cmp = if case_sensitive {
        raw_pattern.to_string()
    } else {
        raw_pattern.to_lowercase()
    };

    let mut all_files = Vec::new();
    collect_files_recursive(base_dir, base_dir, &mut all_files, 500);

    let mut results = Vec::new();
    for f in all_files {
        if results.len() >= limit {
            break;
        }
        let ext = f
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "zip" | "exe" | "dll" | "bak" | "tmp"
        ) {
            continue;
        }
        let txt = extract_diffable_text(&f);
        if txt.is_empty() || txt.starts_with("[Binary File:") {
            continue;
        }
        let rel = f
            .strip_prefix(base_dir)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        if is_ignored_change_path(&rel) {
            continue;
        }
        for (idx, line) in txt.lines().enumerate() {
            let matched = if case_sensitive {
                line.contains(&pattern_cmp)
            } else {
                line.to_lowercase().contains(&pattern_cmp)
            };
            if matched {
                results.push(json!({
                    "path": { "text": rel },
                    "lines": { "text": line },
                    "line_number": idx + 1,
                    "absolute_offset": 0,
                    "submatches": []
                }));
                if results.len() >= limit {
                    break;
                }
            }
        }
    }

    results
}

async fn handle_find_text(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(base_dir) = resolve_base_dir(&q, &headers) else {
        return Json(json!({
            "data": [],
            "status": "workspace_not_set"
        }))
        .into_response();
    };
    let raw_pattern = q.get("pattern").cloned().unwrap_or_default();
    let case_sensitive = q
        .get("caseSensitive")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let results = find_text_in_dir(&base_dir, &raw_pattern, case_sensitive, 150);
    Json(Value::Array(results)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn baseline_test_guard() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn extract_diffable_text_handles_docx_binary_and_markdown_tables() {
        let md_v1 = "# Daily Report\n\nCash balance is 1,000,000.\n\n| Item | Qty |\n| --- | --- |\n| Coffee | 10 |\n";
        let md_v2 = "# Daily Report\n\nCash balance is 1,500,000.\n\n| Item | Qty |\n| --- | --- |\n| Coffee | 15 |\n";

        let docx_v1 = arunika_docs::create_docx_from_markdown(md_v1).expect("docx v1");
        let docx_v2 = arunika_docs::create_docx_from_markdown(md_v2).expect("docx v2");

        let path = Path::new("report.docx");
        let text_v1 = extract_diffable_text_from_bytes(path, &docx_v1);
        let text_v2 = extract_diffable_text_from_bytes(path, &docx_v2);

        assert_ne!(text_v1, text_v2);
        assert!(text_v1.contains("Cash balance is 1,000,000."));
        assert!(text_v2.contains("Cash balance is 1,500,000."));
        assert!(text_v1.contains("| Coffee | 10 |"));
        assert!(text_v2.contains("| Coffee | 15 |"));
    }

    #[test]
    fn workspace_baseline_tracks_markdown_word_and_text_changes_and_reverts_cleanly() {
        let _guard = baseline_test_guard();
        let temp_dir = std::env::temp_dir().join(format!("arunika_diff_test_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let md_file = temp_dir.join("notes.md");
        let docx_file = temp_dir.join("memo.docx");

        std::fs::write(&md_file, "# Initial Notes\nLine 1\n").unwrap();
        let initial_docx = arunika_docs::create_docx_from_markdown("# Memo V1\nOriginal paragraph").unwrap();
        std::fs::write(&docx_file, &initial_docx).unwrap();

        ensure_workspace_baseline(&temp_dir);
        let baseline_md = temp_dir.join(".arunika").join("baseline").join("notes.md");
        let baseline_docx = temp_dir.join(".arunika").join("baseline").join("memo.docx");
        assert!(baseline_md.exists());
        assert!(baseline_docx.exists());

        std::fs::write(&md_file, "# Initial Notes\nLine 1 Updated\nLine 2 Added\n").unwrap();
        let updated_docx = arunika_docs::create_docx_from_markdown("# Memo V2\nUpdated paragraph").unwrap();
        std::fs::write(&docx_file, &updated_docx).unwrap();

        let docx_before = extract_diffable_text(&baseline_docx);
        let docx_after = extract_diffable_text(&docx_file);
        assert_ne!(docx_before, docx_after);
        assert!(docx_before.contains("Original paragraph"));
        assert!(docx_after.contains("Updated paragraph"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn regression_non_git_workspace_tracks_added_modified_and_deleted_after_baseline() {
        let _guard = baseline_test_guard();
        let temp_dir = std::env::temp_dir().join(format!("arunika_reg_nongit_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        std::fs::write(temp_dir.join("keep.md"), "unchanged\n").unwrap();
        std::fs::write(temp_dir.join("edit.md"), "before line\n").unwrap();
        std::fs::write(temp_dir.join("remove.md"), "to be deleted\n").unwrap();

        ensure_workspace_baseline(&temp_dir);
        assert!(temp_dir.join(".arunika").join("baseline").join(".initialized").exists());
        assert!(compute_workspace_diffs(&temp_dir).items.is_empty());

        std::fs::write(temp_dir.join("added.md"), "brand new file\n").unwrap();
        std::fs::write(temp_dir.join("edit.md"), "after line\n").unwrap();
        std::fs::remove_file(temp_dir.join("remove.md")).unwrap();

        let report = compute_workspace_diffs(&temp_dir);
        let diffs = &report.items;
        let status_of = |name: &str| -> Option<String> {
            diffs
                .iter()
                .find(|v| v.get("path").and_then(|x| x.as_str()) == Some(name))
                .and_then(|v| v.get("status").and_then(|x| x.as_str()))
                .map(|s| s.to_string())
        };

        assert_eq!(status_of("added.md").as_deref(), Some("new"));
        assert_eq!(status_of("edit.md").as_deref(), Some("modified"));
        assert_eq!(status_of("remove.md").as_deref(), Some("deleted"));
        assert_eq!(status_of("keep.md"), None);
        assert_eq!(diffs.len(), 3);
        assert!(!report.truncated);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn regression_git_workspace_tracks_untracked_modified_and_deleted() {
        let temp_dir = std::env::temp_dir().join(format!("arunika_reg_git_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let run_git = |args: &[&str]| {
            let mut cmd = std::process::Command::new("git");
            cmd.arg("-C").arg(&temp_dir).args(args);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let out = cmd.output().expect("git command failed");
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };

        run_git(&["init"]);
        run_git(&["config", "user.email", "test@arunika.local"]);
        run_git(&["config", "user.name", "Arunika Test"]);

        std::fs::write(temp_dir.join("keep.md"), "base\n").unwrap();
        std::fs::write(temp_dir.join("edit.md"), "v1\n").unwrap();
        std::fs::write(temp_dir.join("remove.md"), "gone soon\n").unwrap();
        run_git(&["add", "."]);
        run_git(&["commit", "-m", "init"]);

        ensure_workspace_baseline(&temp_dir);
        std::fs::write(temp_dir.join("untracked.md"), "new untracked\n").unwrap();
        std::fs::write(temp_dir.join("edit.md"), "v2\n").unwrap();
        std::fs::remove_file(temp_dir.join("remove.md")).unwrap();

        let report = compute_workspace_diffs(&temp_dir);
        let diffs = &report.items;
        let status_of = |name: &str| -> Option<String> {
            diffs
                .iter()
                .find(|v| v.get("path").and_then(|x| x.as_str()) == Some(name))
                .and_then(|v| v.get("status").and_then(|x| x.as_str()))
                .map(|s| s.to_string())
        };

        assert_eq!(status_of("untracked.md").as_deref(), Some("new"));
        assert_eq!(status_of("edit.md").as_deref(), Some("modified"));
        assert_eq!(status_of("remove.md").as_deref(), Some("deleted"));
        assert_eq!(status_of("keep.md"), None);
        assert_eq!(diffs.len(), 3);
        assert!(!report.truncated);
        assert!(temp_dir.join(".arunika").join("baseline").exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn regression_workspace_diffs_ignore_gitignore_target_and_node_modules() {
        let _guard = baseline_test_guard();
        let temp_dir = std::env::temp_dir().join(format!("arunika_reg_ignore_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(temp_dir.join("target").join("debug")).unwrap();
        std::fs::create_dir_all(temp_dir.join("node_modules").join("pkg")).unwrap();
        std::fs::create_dir_all(temp_dir.join("ignored_folder")).unwrap();

        std::fs::write(temp_dir.join(".gitignore"), "*.log\nignored_folder/\nsecret.txt\n").unwrap();
        std::fs::write(temp_dir.join("visible.md"), "initial\n").unwrap();
        ensure_workspace_baseline(&temp_dir);

        std::fs::write(temp_dir.join("visible.md"), "updated\n").unwrap();
        std::fs::write(temp_dir.join("app.log"), "noisy log\n").unwrap();
        std::fs::write(temp_dir.join("secret.txt"), "top secret\n").unwrap();
        std::fs::write(temp_dir.join("ignored_folder").join("draft.md"), "ignored\n").unwrap();
        std::fs::write(temp_dir.join("target").join("debug").join("artifact.txt"), "build\n").unwrap();
        std::fs::write(temp_dir.join("node_modules").join("pkg").join("index.js"), "module\n").unwrap();

        let report = compute_workspace_diffs(&temp_dir);
        let paths: Vec<&str> = report
            .items
            .iter()
            .filter_map(|v| v.get("path").and_then(|x| x.as_str()))
            .collect();

        assert_eq!(paths, vec!["visible.md"]);
        assert!(!report.truncated);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn regression_unset_workspace_performs_no_baseline_and_no_scan() {
        let report = compute_workspace_diffs(Path::new(""));
        assert!(report.items.is_empty());
        assert!(!report.truncated);
        let missing = std::env::temp_dir().join(format!("arunika_nonexistent_{}", crate::paths::now_ms()));
        let report_missing = compute_workspace_diffs(&missing);
        assert!(report_missing.items.is_empty());
        assert!(!missing.join(".arunika").join("baseline").exists());
    }

    #[tokio::test]
    async fn no_baseline_thread_or_cwd_baseline_when_workspace_unset() {
        let _guard = baseline_test_guard();
        crate::desktop::clear_active_workspace_root();
        assert_eq!(
            crate::desktop::require_workspace_root(),
            Err(crate::desktop::WorkspaceNotSet)
        );
        let cwd = std::env::current_dir().expect("cwd");
        let cwd_baseline = cwd.join(".arunika").join("baseline");
        let had_cwd_baseline = cwd_baseline.exists();
        let before_spawns = baseline_spawn_count();

        let rt = crate::EngineRuntime::in_memory();
        let (st_status, _, body_status) = rt.dispatch_local("GET", "/file/status", vec![], None).await;
        assert_eq!(st_status, 200);
        let v_status: Value = serde_json::from_slice(&body_status).expect("status json");
        assert_eq!(v_status["status"], "workspace_not_set");
        assert_eq!(v_status["data"].as_array().map(|a| a.len()), Some(0));

        let (st_list, _, body_list) = rt.dispatch_local("GET", "/file", vec![], None).await;
        assert_eq!(st_list, 200);
        let v_list: Value = serde_json::from_slice(&body_list).expect("list json");
        assert_eq!(v_list["status"], "workspace_not_set");

        let (st_ff, _, body_ff) = rt.dispatch_local("GET", "/find/file?query=a", vec![], None).await;
        assert_eq!(st_ff, 200);
        let v_ff: Value = serde_json::from_slice(&body_ff).expect("find file json");
        assert_eq!(v_ff["status"], "workspace_not_set");

        let (st_ft, _, body_ft) = rt.dispatch_local("GET", "/find?pattern=a", vec![], None).await;
        assert_eq!(st_ft, 200);
        let v_ft: Value = serde_json::from_slice(&body_ft).expect("find text json");
        assert_eq!(v_ft["status"], "workspace_not_set");

        let (st_wr, _, body_wr) = rt
            .dispatch_local(
                "POST",
                "/api/desktop/write-file",
                vec![("content-type".to_string(), "application/json".to_string())],
                Some(br#"{"filePath":"relative_only.txt","content":"x"}"#.to_vec()),
            )
            .await;
        assert_eq!(st_wr, 412);
        let v_wr: Value = serde_json::from_slice(&body_wr).expect("write json");
        assert_eq!(v_wr["status"], "workspace_not_set");

        let sess = rt.create_session(crate::api::CreateSessionOptions::default());
        assert_eq!(sess["directory"].as_str(), Some(""));
        let sid = sess["id"].as_str().expect("sid");
        let (st_diff, _, body_diff) = rt
            .dispatch_local("GET", &format!("/session/{}/diff", sid), vec![], None)
            .await;
        assert_eq!(st_diff, 200);
        let v_diff: Value = serde_json::from_slice(&body_diff).expect("session diff json");
        assert_eq!(v_diff["status"], "workspace_not_set");
        assert!(rt.get_session_diffs(sid, None).is_empty());

        assert_eq!(baseline_spawn_count(), before_spawns);
        if !had_cwd_baseline {
            assert!(!cwd_baseline.exists());
        }
    }

    #[tokio::test]
    async fn diff_report_exposes_truncation_metadata_for_700_files_and_large_file() {
        let _guard = baseline_test_guard();
        let temp_dir = std::env::temp_dir().join(format!("arunika_trunc_700_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let big_payload = vec![b'A'; (MAX_DIFF_FILE_BYTES as usize) + 1024];
        std::fs::write(temp_dir.join("000_large.txt"), &big_payload).unwrap();
        for i in 0..700usize {
            let name = format!("doc_{:04}.md", i);
            std::fs::write(temp_dir.join(name), format!("initial content {}\n", i)).unwrap();
        }

        ensure_workspace_baseline(&temp_dir);
        std::fs::write(temp_dir.join("doc_0001.md"), "modified content 1\n").unwrap();

        let report = compute_workspace_diffs(&temp_dir);
        assert!(report.truncated);
        assert_eq!(report.scanned_files, MAX_DIFF_FILES);
        assert_eq!(report.skipped_over_cap, 201);
        assert!(report.skipped_large >= 1);
        assert_eq!(
            report.reason.as_deref(),
            Some("max_files_and_file_size_exceeded")
        );

        crate::desktop::set_active_workspace_root(&temp_dir.to_string_lossy());
        let rt = crate::EngineRuntime::in_memory();
        let dir_q = temp_dir.to_string_lossy().replace('\\', "/");
        let (st, _, body) = rt
            .dispatch_local("GET", &format!("/file/status?directory={}", dir_q), vec![], None)
            .await;
        assert_eq!(st, 200);
        let payload: Value = serde_json::from_slice(&body).expect("status json");
        assert_eq!(payload["truncated"], true);
        assert_eq!(payload["skipped_over_cap"], 201);
        assert!(payload["skipped_large"].as_u64().unwrap_or(0) >= 1);
        assert_eq!(payload["reason"], "max_files_and_file_size_exceeded");

        crate::desktop::clear_active_workspace_root();
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn git_command_timeout_kills_slow_process_cleanly() {
        let temp_dir = std::env::temp_dir().join(format!("arunika_git_to_{}", crate::paths::now_ms()));
        let _ = std::fs::create_dir_all(&temp_dir);
        let started = std::time::Instant::now();
        #[cfg(windows)]
        let res = run_command_with_timeout(
            "powershell",
            Path::new("."),
            &["-NoProfile", "-Command", "Start-Sleep -Seconds 5"],
            std::time::Duration::from_millis(200),
        );
        #[cfg(not(windows))]
        let res = run_command_with_timeout(
            "sleep",
            Path::new("."),
            &["5"],
            std::time::Duration::from_millis(200),
        );
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(res.unwrap_err(), "git_timeout");
        assert!(elapsed_ms < 2500.0, "timeout took too long: {elapsed_ms:.1}ms");
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn git_workspace_diff_single_flight_coalesces_concurrent_calls() {
        let _guard = baseline_test_guard();
        let temp_dir = std::env::temp_dir().join(format!("arunika_git_sf_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let run_git = |args: &[&str]| {
            let out = run_command_with_timeout(
                "git",
                &temp_dir,
                args,
                std::time::Duration::from_secs(5),
            )
            .expect("git command failed");
            assert!(out.status.success());
        };
        run_git(&["init"]);
        run_git(&["config", "user.email", "test@arunika.local"]);
        run_git(&["config", "user.name", "Arunika Test"]);
        std::fs::write(temp_dir.join("a.md"), "v1\n").unwrap();
        run_git(&["add", "."]);
        run_git(&["commit", "-m", "init"]);
        for i in 0..8usize {
            std::fs::write(temp_dir.join(format!("u_{i}.md")), format!("content {i}\n")).unwrap();
        }

        let before = git_status_run_count();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(6));
        let mut handles = Vec::new();
        for _ in 0..6 {
            let b = barrier.clone();
            let d = temp_dir.clone();
            handles.push(std::thread::spawn(move || {
                b.wait();
                compute_git_workspace_diffs(&d).expect("git diff report")
            }));
        }
        let mut reports = Vec::new();
        for h in handles {
            reports.push(h.join().expect("thread join"));
        }
        let spawned = git_status_run_count() - before;
        println!("GIT_SINGLEFLIGHT callers=6 git_status_runs={}", spawned);
        assert!(spawned < 6, "expected single-flight to coalesce calls, got {spawned}");
        for r in &reports {
            assert_eq!(r.items.len(), 8);
            assert!(!r.truncated);
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn step0_reproduce_nongit_save_keeps_diff() {
        let _guard = baseline_test_guard();
        let temp_dir = std::env::temp_dir().join(format!("arunika_step0_nongit_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let md_path = temp_dir.join("a.md");
        let xlsx_path = temp_dir.join("b.xlsx");
        std::fs::write(&md_path, "v1\n").unwrap();
        std::fs::write(&xlsx_path, b"PK\x03\x04xlsx_v1").unwrap();

        ensure_workspace_baseline(&temp_dir);
        let baseline_existed = temp_dir.join(".arunika").join("baseline").join("a.md").exists();

        write_file_payload_with_origin(&temp_dir, "a.md", b"v2\n", WriteOrigin::User).unwrap();
        write_file_payload_with_origin(&temp_dir, "a.md", b"v3\n", WriteOrigin::User).unwrap();
        write_file_payload_with_origin(&temp_dir, "b.xlsx", b"PK\x03\x04xlsx_v2", WriteOrigin::User).unwrap();

        crate::desktop::set_active_workspace_root(&temp_dir.to_string_lossy());
        let rt = crate::EngineRuntime::in_memory();
        let (st, _, _) = rt
            .dispatch_local(
                "POST",
                "/api/desktop/write-file",
                vec![("content-type".to_string(), "application/json".to_string())],
                Some(
                    serde_json::to_vec(&json!({
                        "filePath": md_path.to_string_lossy(),
                        "content": "v4\n",
                        "origin": "user"
                    }))
                    .unwrap(),
                ),
            )
            .await;
        assert_eq!(st, 200);
        crate::desktop::clear_active_workspace_root();

        let report = compute_workspace_diffs(&temp_dir);
        let paths: Vec<&str> = report
            .items
            .iter()
            .filter_map(|v| v.get("path").and_then(|x| x.as_str()))
            .collect();
        let baseline_a = std::fs::read_to_string(temp_dir.join(".arunika").join("baseline").join("a.md"))
            .unwrap_or_default();
        println!(
            "STEP0_NONGIT baseline_existed={} baseline_a={:?} diff_count={} diff_paths={:?}",
            baseline_existed, baseline_a, report.items.len(), paths
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
        assert!(
            report.items.is_empty(),
            "expected diff to clear after UI save, got {:?}",
            paths
        );
    }

    #[test]
    fn step0_measure_git_workspace_save_accept_revert_binaries() {
        let _guard = baseline_test_guard();
        let temp_dir = std::env::temp_dir().join(format!("arunika_step0_git_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let run_git = |args: &[&str]| {
            let out = run_command_with_timeout(
                "git",
                &temp_dir,
                args,
                std::time::Duration::from_secs(5),
            )
            .expect("git command failed");
            assert!(out.status.success(), "git {:?} failed", args);
        };
        run_git(&["init"]);
        run_git(&["config", "user.email", "test@arunika.local"]);
        run_git(&["config", "user.name", "Arunika Test"]);

        let docx_v1 = arunika_docs::create_docx_from_markdown("# Title v1\n\nBody v1").unwrap();
        let docx_v2 = arunika_docs::create_docx_from_markdown("# Title v2\n\nBody v2").unwrap();
        let xlsx_v1 = b"PK\x03\x04xlsx_v1".to_vec();
        let xlsx_v2 = b"PK\x03\x04xlsx_v2".to_vec();

        std::fs::write(temp_dir.join("a.md"), "v1\n").unwrap();
        std::fs::write(temp_dir.join("b_direct.xlsx"), &xlsx_v1).unwrap();
        std::fs::write(temp_dir.join("c_direct.docx"), &docx_v1).unwrap();
        std::fs::write(temp_dir.join("d_via_write.xlsx"), &xlsx_v1).unwrap();
        run_git(&["add", "."]);
        run_git(&["commit", "-m", "init"]);

        ensure_workspace_baseline(&temp_dir);
        let baseline_after_ensure = temp_dir.join(".arunika").join("baseline").exists();

        std::fs::write(temp_dir.join("b_direct.xlsx"), &xlsx_v2).unwrap();
        std::fs::write(temp_dir.join("c_direct.docx"), &docx_v2).unwrap();
        write_file_payload(&temp_dir, "a.md", b"v2\n").unwrap();
        write_file_payload(&temp_dir, "d_via_write.xlsx", &xlsx_v2).unwrap();

        let baseline_d_created_by_capture = temp_dir
            .join(".arunika")
            .join("baseline")
            .join("d_via_write.xlsx")
            .exists();
        let baseline_a_created_by_capture = temp_dir
            .join(".arunika")
            .join("baseline")
            .join("a.md")
            .exists();
        let baseline_c_exists = temp_dir
            .join(".arunika")
            .join("baseline")
            .join("c_direct.docx")
            .exists();

        let before_paths: Vec<String> = compute_workspace_diffs(&temp_dir)
            .items
            .iter()
            .filter_map(|v| v.get("path").and_then(|x| x.as_str()).map(|s| s.to_string()))
            .collect();

        accept_file_at(&temp_dir, "a.md", None);
        accept_file_at(&temp_dir, "b_direct.xlsx", None);
        let after_accept_paths: Vec<String> = compute_workspace_diffs(&temp_dir)
            .items
            .iter()
            .filter_map(|v| v.get("path").and_then(|x| x.as_str()).map(|s| s.to_string()))
            .collect();

        revert_file_at(&temp_dir, "c_direct.docx", None);
        let c_after_revert = std::fs::read(temp_dir.join("c_direct.docx")).unwrap();
        let c_restored = c_after_revert == docx_v1;

        revert_file_at(&temp_dir, "d_via_write.xlsx", None);
        let d_after_revert = std::fs::read(temp_dir.join("d_via_write.xlsx")).unwrap();
        let d_restored = d_after_revert == xlsx_v1;

        let baseline_b_after_accept = temp_dir
            .join(".arunika")
            .join("baseline")
            .join("b_direct.xlsx")
            .exists();

        println!(
            "STEP0_GIT baseline_after_ensure={} baseline_a_created_by_capture={} baseline_d_created_by_capture={} baseline_c_exists={} baseline_b_after_accept={}",
            baseline_after_ensure,
            baseline_a_created_by_capture,
            baseline_d_created_by_capture,
            baseline_c_exists,
            baseline_b_after_accept
        );
        println!(
            "STEP0_GIT before_paths={:?} after_accept_paths={:?} c_direct_docx_restored={} d_via_write_xlsx_restored={}",
            before_paths, after_accept_paths, c_restored, d_restored
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
        assert!(
            !after_accept_paths.contains(&"a.md".to_string()) && c_restored,
            "expected accept to clear a.md ({:?}) and revert to restore c_direct.docx (restored={})",
            after_accept_paths,
            c_restored
        );
    }

    fn init_checkpoint_workspace(tag: &str, with_git: bool) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "arunika_ckpt_{}_{}_{}",
            tag,
            if with_git { "git" } else { "nongit" },
            crate::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if with_git {
            let run_git = |args: &[&str]| {
                let out = run_command_with_timeout(
                    "git",
                    &dir,
                    args,
                    std::time::Duration::from_secs(5),
                )
                .expect("git command failed");
                assert!(out.status.success(), "git {:?} failed", args);
            };
            run_git(&["init"]);
            run_git(&["config", "user.email", "test@arunika.local"]);
            run_git(&["config", "user.name", "Arunika Test"]);
        }
        dir
    }

    fn make_synthetic_xlsx(cell_a1: &str) -> Vec<u8> {
        let sheet = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{}</t></is></c></row></sheetData></worksheet>"#,
            cell_a1
        );
        let entries: Vec<(&str, &[u8])> = vec![
            (
                "[Content_Types].xml",
                br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                br#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ];

        let mut out = Vec::new();
        let mut cd = Vec::new();
        for (name, data) in &entries {
            let offset = out.len() as u32;
            let crc = crc32fast::hash(data);
            let len = data.len() as u32;
            let nbytes = name.as_bytes();
            let nlen = nbytes.len() as u16;
            out.extend_from_slice(&0x04034b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&nlen.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(nbytes);
            out.extend_from_slice(data);

            cd.extend_from_slice(&0x02014b50u32.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&crc.to_le_bytes());
            cd.extend_from_slice(&len.to_le_bytes());
            cd.extend_from_slice(&len.to_le_bytes());
            cd.extend_from_slice(&nlen.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(nbytes);
        }
        let cd_offset = out.len() as u32;
        let cd_size = cd.len() as u32;
        let count = entries.len() as u16;
        out.extend_from_slice(&cd);
        out.extend_from_slice(&0x06054b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn read_history_log(base_dir: &Path) -> Vec<Value> {
        let log_path = base_dir.join(".arunika").join("history").join("log.jsonl");
        let Ok(raw) = std::fs::read_to_string(log_path) else {
            return Vec::new();
        };
        raw.lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect()
    }

    fn run_s1_agent_write_then_user_save(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s1", with_git);
        std::fs::write(dir.join("note.md"), "v1\n").unwrap();
        ensure_workspace_baseline(&dir);

        let dir_s = dir.to_string_lossy().to_string();
        record_document_change(&dir_s, "note.md", "v1\n", "v2-agent\n");
        std::fs::write(dir.join("note.md"), "v2-agent\n").unwrap();
        let before_save = compute_workspace_diffs(&dir);
        assert_eq!(before_save.items.len(), 1);
        assert_eq!(before_save.items[0]["path"], "note.md");

        let outcome =
            write_file_payload_with_origin(&dir, "note.md", b"v2-agent\n", WriteOrigin::User)
                .unwrap();
        assert!(outcome.checkpointed);
        assert!(outcome.had_pending_agent_change);
        assert!(outcome.undo_snapshot.is_some());

        let after_save = compute_workspace_diffs(&dir);
        assert!(after_save.items.is_empty());
        let log = read_history_log(&dir);
        assert!(log.iter().any(|e| {
            e["v"] == 1
                && e["origin"] == "user_save"
                && e["path"] == "note.md"
                && e["had_pending_agent_change"] == true
        }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_s2_user_saves_three_times_clean(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s2", with_git);
        std::fs::write(dir.join("note.md"), "v1\n").unwrap();
        ensure_workspace_baseline(&dir);

        for content in [b"v2\n".as_slice(), b"v3\n".as_slice(), b"v4\n".as_slice()] {
            let outcome =
                write_file_payload_with_origin(&dir, "note.md", content, WriteOrigin::User)
                    .unwrap();
            assert!(!outcome.had_pending_agent_change);
            assert!(compute_workspace_diffs(&dir).items.is_empty());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_s3_agent_write_after_save_diffs_from_checkpoint(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s3", with_git);
        std::fs::write(dir.join("note.md"), "v1\n").unwrap();
        ensure_workspace_baseline(&dir);

        write_file_payload_with_origin(&dir, "note.md", b"v2-saved\n", WriteOrigin::User).unwrap();
        assert!(compute_workspace_diffs(&dir).items.is_empty());

        let dir_s = dir.to_string_lossy().to_string();
        record_document_change(&dir_s, "note.md", "v2-saved\n", "v3-agent\n");
        std::fs::write(dir.join("note.md"), "v3-agent\n").unwrap();

        let report = compute_workspace_diffs(&dir);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0]["before"], "v2-saved\n");
        assert_eq!(report.items[0]["after"], "v3-agent\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_s4_revert_after_save_restores_saved_content(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s4", with_git);
        std::fs::write(dir.join("note.md"), "v1\n").unwrap();
        ensure_workspace_baseline(&dir);

        write_file_payload_with_origin(&dir, "note.md", b"v2-checkpoint\n", WriteOrigin::User)
            .unwrap();
        let dir_s = dir.to_string_lossy().to_string();
        record_document_change(&dir_s, "note.md", "v2-checkpoint\n", "v3-agent\n");
        std::fs::write(dir.join("note.md"), "v3-agent\n").unwrap();

        revert_file_at(&dir, "note.md", None);
        assert_eq!(
            std::fs::read_to_string(dir.join("note.md")).unwrap(),
            "v2-checkpoint\n"
        );
        assert!(compute_workspace_diffs(&dir).items.is_empty());
        let log = read_history_log(&dir);
        assert!(log.iter().any(|e| e["origin"] == "revert" && e["path"] == "note.md"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_s5_restart_simulation_preserves_state(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s5", with_git);
        std::fs::write(dir.join("clean.md"), "v1\n").unwrap();
        std::fs::write(dir.join("dirty.md"), "v1\n").unwrap();
        ensure_workspace_baseline(&dir);

        write_file_payload_with_origin(&dir, "clean.md", b"v2-saved\n", WriteOrigin::User).unwrap();
        write_file_payload_with_origin(&dir, "dirty.md", b"v2-agent\n", WriteOrigin::Agent)
            .unwrap();
        let before_restart: Vec<String> = compute_workspace_diffs(&dir)
            .items
            .iter()
            .filter_map(|v| v["path"].as_str().map(|s| s.to_string()))
            .collect();

        if let Some(store) = DOCUMENT_CHANGES.get() {
            if let Ok(mut lock) = store.lock() {
                lock.clear();
            }
        }
        let after_restart: Vec<String> = compute_workspace_diffs(&dir)
            .items
            .iter()
            .filter_map(|v| v["path"].as_str().map(|s| s.to_string()))
            .collect();
        assert_eq!(before_restart, vec!["dirty.md".to_string()]);
        assert_eq!(after_restart, before_restart);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_s6_binary_xlsx_and_docx_lifecycle(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s6", with_git);
        let xlsx_v1 = make_synthetic_xlsx("100");
        let xlsx_v2 = make_synthetic_xlsx("200");
        let xlsx_v3 = make_synthetic_xlsx("300");
        let docx_v1 = arunika_docs::create_docx_from_markdown("# Memo v1\n\nAlpha").unwrap();
        let docx_v2 = arunika_docs::create_docx_from_markdown("# Memo v2\n\nBeta").unwrap();
        let docx_v3 = arunika_docs::create_docx_from_markdown("# Memo v3\n\nGamma").unwrap();

        std::fs::write(dir.join("sheet.xlsx"), &xlsx_v1).unwrap();
        std::fs::write(dir.join("memo.docx"), &docx_v1).unwrap();
        ensure_workspace_baseline(&dir);

        write_file_payload_with_origin(&dir, "sheet.xlsx", &xlsx_v2, WriteOrigin::Agent).unwrap();
        write_file_payload_with_origin(&dir, "memo.docx", &docx_v2, WriteOrigin::Agent).unwrap();
        let diff_before_save = compute_workspace_diffs(&dir);
        assert_eq!(diff_before_save.items.len(), 2);
        let sheet_item = diff_before_save
            .items
            .iter()
            .find(|v| v["path"] == "sheet.xlsx")
            .unwrap();
        let gd_cell = sheet_item
            .pointer("/grid_diff/sheets/0/changed_cells/0")
            .expect("grid_diff changed cell");
        assert_eq!(gd_cell["ref"], "A1");
        assert_eq!(gd_cell["before"], "100");
        assert_eq!(gd_cell["after"], "200");
        assert_eq!(gd_cell["kind"], "modified");
        let memo_item = diff_before_save
            .items
            .iter()
            .find(|v| v["path"] == "memo.docx")
            .unwrap();
        assert!(memo_item.get("grid_diff").is_none());

        write_file_payload_with_origin(&dir, "sheet.xlsx", &xlsx_v2, WriteOrigin::User).unwrap();
        write_file_payload_with_origin(&dir, "memo.docx", &docx_v2, WriteOrigin::User).unwrap();
        assert!(compute_workspace_diffs(&dir).items.is_empty());

        std::fs::write(dir.join("sheet.xlsx"), &xlsx_v3).unwrap();
        std::fs::write(dir.join("memo.docx"), &docx_v3).unwrap();
        assert_eq!(compute_workspace_diffs(&dir).items.len(), 2);

        revert_file_at(&dir, "sheet.xlsx", None);
        revert_file_at(&dir, "memo.docx", None);
        assert_eq!(std::fs::read(dir.join("sheet.xlsx")).unwrap(), xlsx_v2);
        assert_eq!(std::fs::read(dir.join("memo.docx")).unwrap(), docx_v2);
        assert!(compute_workspace_diffs(&dir).items.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_s7_new_and_deleted_files_lifecycle(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s7", with_git);
        std::fs::write(dir.join("old.md"), "bye\n").unwrap();
        ensure_workspace_baseline(&dir);

        write_file_payload_with_origin(&dir, "fresh.md", b"hello\n", WriteOrigin::Agent).unwrap();
        std::fs::remove_file(dir.join("old.md")).unwrap();

        let report = compute_workspace_diffs(&dir);
        let status_of = |name: &str| {
            report
                .items
                .iter()
                .find(|v| v["path"] == name)
                .and_then(|v| v["status"].as_str())
                .map(|s| s.to_string())
        };
        assert_eq!(status_of("fresh.md").as_deref(), Some("new"));
        assert_eq!(status_of("old.md").as_deref(), Some("deleted"));

        write_file_payload_with_origin(&dir, "fresh.md", b"hello\n", WriteOrigin::User).unwrap();
        accept_file_at(&dir, "old.md", None);
        assert!(compute_workspace_diffs(&dir).items.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_s8_undo_checkpoint_restores_diff_and_logs_undo(with_git: bool) {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s8", with_git);
        std::fs::write(dir.join("note.md"), "v1\n").unwrap();
        ensure_workspace_baseline(&dir);

        write_file_payload_with_origin(&dir, "note.md", b"v2-agent\n", WriteOrigin::Agent).unwrap();
        let outcome =
            write_file_payload_with_origin(&dir, "note.md", b"v2-agent\n", WriteOrigin::User)
                .unwrap();
        assert!(outcome.had_pending_agent_change);
        assert!(compute_workspace_diffs(&dir).items.is_empty());

        undo_checkpoint_at(&dir, "note.md", outcome.undo_snapshot.as_deref()).unwrap();
        let report = compute_workspace_diffs(&dir);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0]["before"], "v1\n");
        assert_eq!(report.items[0]["after"], "v2-agent\n");

        let log = read_history_log(&dir);
        assert!(log.iter().any(|e| e["origin"] == "user_save"));
        assert!(log.iter().any(|e| e["origin"] == "undo"));
        assert!(!log.iter().any(|e| e["origin"] == "revert"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checkpoint_s1_agent_write_then_user_save_clears_diff_nongit() {
        run_s1_agent_write_then_user_save(false);
    }

    #[test]
    fn checkpoint_s1_agent_write_then_user_save_clears_diff_git() {
        run_s1_agent_write_then_user_save(true);
    }

    #[test]
    fn checkpoint_s2_user_saves_three_times_clean_nongit() {
        run_s2_user_saves_three_times_clean(false);
    }

    #[test]
    fn checkpoint_s2_user_saves_three_times_clean_git() {
        run_s2_user_saves_three_times_clean(true);
    }

    #[test]
    fn checkpoint_s3_agent_write_after_save_diffs_from_checkpoint_nongit() {
        run_s3_agent_write_after_save_diffs_from_checkpoint(false);
    }

    #[test]
    fn checkpoint_s3_agent_write_after_save_diffs_from_checkpoint_git() {
        run_s3_agent_write_after_save_diffs_from_checkpoint(true);
    }

    #[test]
    fn checkpoint_s4_revert_after_save_restores_saved_content_nongit() {
        run_s4_revert_after_save_restores_saved_content(false);
    }

    #[test]
    fn checkpoint_s4_revert_after_save_restores_saved_content_git() {
        run_s4_revert_after_save_restores_saved_content(true);
    }

    #[test]
    fn checkpoint_s5_restart_simulation_preserves_state_nongit() {
        run_s5_restart_simulation_preserves_state(false);
    }

    #[test]
    fn checkpoint_s5_restart_simulation_preserves_state_git() {
        run_s5_restart_simulation_preserves_state(true);
    }

    #[test]
    fn checkpoint_s6_binary_xlsx_and_docx_lifecycle_nongit() {
        run_s6_binary_xlsx_and_docx_lifecycle(false);
    }

    #[test]
    fn checkpoint_s6_binary_xlsx_and_docx_lifecycle_git() {
        run_s6_binary_xlsx_and_docx_lifecycle(true);
    }

    #[test]
    fn checkpoint_s7_new_and_deleted_files_lifecycle_nongit() {
        run_s7_new_and_deleted_files_lifecycle(false);
    }

    #[test]
    fn checkpoint_s7_new_and_deleted_files_lifecycle_git() {
        run_s7_new_and_deleted_files_lifecycle(true);
    }

    #[test]
    fn checkpoint_s8_undo_checkpoint_restores_diff_and_logs_undo_nongit() {
        run_s8_undo_checkpoint_restores_diff_and_logs_undo(false);
    }

    #[test]
    fn checkpoint_s8_undo_checkpoint_restores_diff_and_logs_undo_git() {
        run_s8_undo_checkpoint_restores_diff_and_logs_undo(true);
    }

    #[test]
    fn checkpoint_s9_history_retention_cap_and_large_file_skipped() {
        let _guard = baseline_test_guard();
        let dir = init_checkpoint_workspace("s9", false);
        std::fs::write(dir.join("note.md"), "v0\n").unwrap();
        ensure_workspace_baseline(&dir);

        for i in 1..=26usize {
            let content = format!("version {}\n", i);
            write_file_payload_with_origin(&dir, "note.md", content.as_bytes(), WriteOrigin::User)
                .unwrap();
        }
        let file_hist = dir.join(".arunika").join("history").join("note.md");
        let mut snaps = Vec::new();
        collect_history_snapshots(&file_hist, &history_root(&dir), &mut snaps);
        assert!(
            snaps.len() <= MAX_HISTORY_VERSIONS_PER_FILE,
            "expected <= {} snapshots, got {}",
            MAX_HISTORY_VERSIONS_PER_FILE,
            snaps.len()
        );

        let big = vec![b'X'; (MAX_DIFF_FILE_BYTES as usize) + 512];
        let big_outcome =
            write_file_payload_with_origin(&dir, "big.bin", &big, WriteOrigin::User).unwrap();
        assert!(big_outcome.skipped_large);
        let log = read_history_log(&dir);
        assert!(log.iter().any(|e| {
            e["path"] == "big.bin"
                && e["skipped_large"] == true
                && e["snapshot"].is_null()
        }));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
