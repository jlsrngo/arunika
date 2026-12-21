use crate::bridge::LOCAL_CLI_BRIDGE_PORT;
use crate::paths::{arunika_dot_dir, contains_path, normalize_workspace_path, now_ms};
use axum::{
    body::Body,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::Engine as _;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static ACTIVE_WORKSPACE_ROOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static CWD_FALLBACK_WARNED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceNotSet;

impl std::fmt::Display for WorkspaceNotSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("workspace_not_set")
    }
}

impl std::error::Error for WorkspaceNotSet {}

pub fn get_active_workspace_root() -> Option<String> {
    let wait_start = std::time::Instant::now();
    let res = ACTIVE_WORKSPACE_ROOT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone());
    arunika_contracts::perf::record_metric(
        "engine.get_active_workspace_root",
        wait_start.elapsed().as_secs_f64() * 1000.0,
        None,
    );
    res
}

pub fn require_workspace_root() -> Result<PathBuf, WorkspaceNotSet> {
    match get_active_workspace_root() {
        Some(root) if !root.trim().is_empty() => Ok(PathBuf::from(root)),
        _ => Err(WorkspaceNotSet),
    }
}

pub fn clear_active_workspace_root() {
    if let Ok(mut guard) = ACTIVE_WORKSPACE_ROOT
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *guard = None;
    }
}

pub fn fallback_current_dir_for_tool(caller: &str) -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok();
    if !CWD_FALLBACK_WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        let note = format!(
            "warn: current_dir fallback used by {} -> {}",
            caller,
            cwd.as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "<unavailable>".to_string())
        );
        eprintln!("[arunika-engine] {}", note);
        arunika_contracts::perf::record_metric("engine.cwd_fallback_warn", 0.0, Some(&note));
    }
    cwd
}

pub fn set_active_workspace_root(dir: &str) {
    let norm = normalize_workspace_path(dir);
    let wait_start = std::time::Instant::now();
    if let Ok(mut guard) = ACTIVE_WORKSPACE_ROOT
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        let wait_ms = wait_start.elapsed().as_secs_f64() * 1000.0;
        let hold_start = std::time::Instant::now();
        *guard = Some(norm.clone());
        let hold_ms = hold_start.elapsed().as_secs_f64() * 1000.0;
        drop(guard);
        arunika_contracts::perf::record_metric("engine.set_active_workspace_root.lock_wait", wait_ms, Some(&norm));
        arunika_contracts::perf::record_metric("engine.set_active_workspace_root.lock_hold", hold_ms, Some(&norm));
    }
    let bg_norm = norm.clone();
    let _ = std::thread::Builder::new()
        .name("arunika-ws-seed".to_string())
        .spawn(move || {
            let _ = arunika_contracts::memory::ensure_workspace_memory_scaffold(&bg_norm);
            crate::session::watcher::seed_baseline_snapshot(&bg_norm);
            let _ = arunika_tool_runtime::graph::build_or_update_graph(&bg_norm, false);
        });
    crate::files::schedule_workspace_baseline_bg(PathBuf::from(norm));
}

pub fn router() -> Router {
    Router::new()
        .route("/api/desktop/pick-folder", post(handle_pick_folder))
        .route("/api/desktop/folder-tree", post(handle_folder_tree))
        .route("/api/desktop/read-file", post(handle_read_file))
        .route("/api/desktop/write-file", post(handle_write_file))
        .route("/api/desktop/create-folder", post(handle_create_folder))
        .route("/api/desktop/backup-folder", post(handle_backup_folder))
        .route("/api/desktop/delete-path", post(handle_delete_path))
        .route("/api/desktop/rename-path", post(handle_rename_path))
        .route("/api/desktop/open-path", post(handle_open_path))
        .route("/api/desktop/open-excel", post(handle_open_excel))
        .route("/api/desktop/open-word", post(handle_open_word))
        .route("/api/desktop/open-ppt", post(handle_open_ppt))
        .route("/api/desktop/write-excel", post(handle_write_excel))
        .route("/api/desktop/read-binary", post(handle_read_binary))
        .route("/api/desktop/read-clipboard-image", post(handle_read_clipboard_image))
        .route("/api/desktop/engine-info", get(handle_engine_info))
        .route("/api/desktop/pos-config", get(handle_get_pos_config).post(handle_save_pos_config))
        .route("/api/pos/status", get(handle_pos_status))
        .route("/api/reconcile/audit", post(handle_reconcile_audit))
        .route("/api/executive/synthesize", post(handle_executive_synthesize))
        .route("/api/governance/manage", post(handle_governance_manage))
        .route("/api/telegram/dispatch", post(handle_telegram_dispatch))
        .route("/api/desktop/folder-watch", post(handle_folder_watch))
        .route("/api/desktop/folder-watch/acknowledge", post(handle_folder_watch_ack))
        .route("/api/desktop/notify", post(handle_desktop_notify))
        .route("/api/desktop/open-url", post(handle_open_url))
        .route("/api/desktop/check-updates", get(handle_check_updates).post(handle_check_updates))
        .route("/api/desktop/quit", post(handle_quit))
}

fn check_allowed_path(target: &Path) -> Result<PathBuf, String> {
    if let Some(root) = get_active_workspace_root() {
        let root_path = Path::new(&root);
        let resolved = if target.is_relative() {
            root_path.join(target)
        } else {
            target.to_path_buf()
        };
        if !contains_path(root_path, &resolved) {
            return Err(format!(
                "Security: Access denied for path outside active workspace: {}",
                target.display()
            ));
        }
        Ok(resolved)
    } else {
        Ok(target.to_path_buf())
    }
}

async fn handle_pick_folder() -> Response {
    let picked = tokio::task::spawn_blocking(|| -> Option<String> {
        #[cfg(windows)]
        {
            let ps_script = r#"
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object System.Windows.Forms.FolderBrowserDialog
$f.Description = 'Pilih Folder Proyek Arunika'
$f.ShowNewFolderButton = $true
if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    [Console]::Out.Write($f.SelectedPath)
}
"#;
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            if let Ok(out) = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    })
    .await
    .ok()
    .flatten();

    if let Some(ref p) = picked {
        set_active_workspace_root(p);
    }
    Json(json!({ "path": picked })).into_response()
}

pub(crate) fn build_tree_recursive(dir: &Path, depth: usize) -> Vec<Value> {
    let ignore = crate::files::WorkspaceIgnore::load(dir);
    let mut remaining = 2500usize;
    build_tree_recursive_capped(dir, dir, depth, &ignore, &mut remaining)
}

fn build_tree_recursive_capped(
    base: &Path,
    dir: &Path,
    depth: usize,
    ignore: &crate::files::WorkspaceIgnore,
    remaining: &mut usize,
) -> Vec<Value> {
    if depth > 6 || *remaining == 0 {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in entries.flatten() {
        if *remaining == 0 {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let full_path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let rel = full_path
            .strip_prefix(base)
            .unwrap_or(&full_path)
            .to_string_lossy()
            .replace('\\', "/");
        if ignore.is_ignored(&rel, &name, ft.is_dir()) {
            continue;
        }
        let full_str = full_path.to_string_lossy().to_string();
        *remaining = remaining.saturating_sub(1);
        if ft.is_dir() {
            let children = build_tree_recursive_capped(base, &full_path, depth + 1, ignore, remaining);
            dirs.push((
                name.to_lowercase(),
                json!({
                    "name": name,
                    "path": full_str,
                    "type": "directory",
                    "children": children
                }),
            ));
        } else if ft.is_file() {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let ext = full_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| format!(".{}", e.to_lowercase()))
                .unwrap_or_default();
            files.push((
                name.to_lowercase(),
                json!({
                    "name": name,
                    "path": full_str,
                    "type": "file",
                    "size": size,
                    "ext": ext
                }),
            ));
        }
    }

    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    files.sort_by(|a, b| a.0.cmp(&b.0));

    dirs.into_iter()
        .map(|(_, v)| v)
        .chain(files.into_iter().map(|(_, v)| v))
        .collect()
}

async fn handle_folder_tree(Json(body): Json<Value>) -> Response {
    let folder_path = body
        .get("folderPath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if folder_path.trim().is_empty() {
        return Json(json!({ "error": "folderPath is required" })).into_response();
    }
    set_active_workspace_root(folder_path);
    let path = Path::new(folder_path);
    let folder_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(folder_path);
    let tree = build_tree_recursive(path, 0);
    Json(json!({
        "tree": tree,
        "folderName": folder_name,
        "folderPath": folder_path
    }))
    .into_response()
}

async fn handle_read_file(Json(body): Json<Value>) -> Response {
    if let Some(dir) = body
        .get("directory")
        .or_else(|| body.get("workspacePath"))
        .and_then(|v| v.as_str())
    {
        if !dir.trim().is_empty() {
            set_active_workspace_root(dir);
        }
    }
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let is_binary = matches!(
        ext.as_str(),
        "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "xlsx" | "xls" | "docx" | "doc" | "pptx" | "ppt" | "zip"
    );
    if is_binary {
        match std::fs::read(&path) {
            Ok(mut bytes) => {
                if ext == "docx" && !bytes.starts_with(b"PK\x03\x04") {
                    let text = String::from_utf8_lossy(&bytes).to_string();
                    if let Ok(repaired) = arunika_docs::create_docx_from_markdown(&text) {
                        let _ = std::fs::write(&path, &repaired);
                        bytes = repaired;
                    }
                }
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                Json(json!({ "content": b64, "encoding": "base64" })).into_response()
            }
            Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
        }
    } else {
        match std::fs::read_to_string(&path) {
            Ok(txt) => Json(json!({ "content": txt, "encoding": "utf-8" })).into_response(),
            Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
        }
    }
}

async fn handle_write_file(Json(body): Json<Value>) -> Response {
    if let Some(dir) = body
        .get("directory")
        .or_else(|| body.get("workspacePath"))
        .and_then(|v| v.as_str())
    {
        if !dir.trim().is_empty() {
            set_active_workspace_root(dir);
        }
    }
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let content = body.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let origin = crate::files::WriteOrigin::from_opt_str(
        body.get("origin").and_then(|v| v.as_str()),
    );
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let mut pre_pending = None;
    let mut pre_undo = None;
    let ws_root = match require_workspace_root() {
        Ok(root) => {
            let root_str = root.to_string_lossy().to_string();
            if origin == crate::files::WriteOrigin::User {
                crate::files::ensure_workspace_baseline(&root);
                let rel = path
                    .strip_prefix(&root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"));
                let pending = crate::files::has_pending_change_for_rel_pub(&root, &rel);
                pre_pending = Some(pending);
                if pending {
                    pre_undo = crate::files::capture_undo_snapshot_pub(&root, &rel);
                }
            } else {
                crate::files::capture_baseline_before_write(&root_str, &path.to_string_lossy());
            }
            root_str
        }
        Err(WorkspaceNotSet) => {
            if !path.is_absolute() {
                return (
                    StatusCode::PRECONDITION_FAILED,
                    Json(json!({
                        "error": "workspace_not_set",
                        "status": "workspace_not_set"
                    })),
                )
                    .into_response();
            }
            String::new()
        }
    };
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let is_binary = matches!(
        ext.as_str(),
        "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "xlsx" | "xls" | "docx" | "doc" | "pptx" | "ppt" | "zip"
    );

    let write_res = if content.starts_with("data:") && content.contains(";base64,") {
        if let Some((_, b64)) = content.split_once(";base64,") {
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                Some(std::fs::write(&path, bytes))
            } else {
                None
            }
        } else {
            None
        }
    } else if is_binary || content.starts_with("UEsDB") || content.starts_with("JVBER") {
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(content.trim()) {
            Some(std::fs::write(&path, bytes))
        } else {
            None
        }
    } else {
        None
    };

    let final_res = if let Some(res) = write_res {
        res
    } else if ext == "docx" {
        if let Ok(docx_bytes) = arunika_docs::create_docx_from_markdown(content) {
            std::fs::write(&path, docx_bytes)
        } else {
            std::fs::write(&path, content)
        }
    } else {
        std::fs::write(&path, content)
    };

    match final_res {
        Ok(_) => {
            let (checkpointed, had_pending, undo_snapshot) = if origin == crate::files::WriteOrigin::User && !ws_root.is_empty() {
                let outcome = crate::files::checkpoint_file_at(
                    Path::new(&ws_root),
                    &path.to_string_lossy(),
                    "user_save",
                    None,
                    pre_pending,
                    pre_undo,
                );
                (outcome.checkpointed, outcome.had_pending_agent_change, outcome.undo_snapshot)
            } else {
                (false, false, None)
            };
            if !ws_root.is_empty() && !arunika_contracts::ignore::is_ignored_temp_or_internal_path(&path.to_string_lossy()) {
                crate::session::watcher::schedule_graph_refresh_debounced(&ws_root);
            }
            crate::session::message::emit_event(
                &ws_root,
                "file.edited",
                json!({
                    "file": path.to_string_lossy(),
                    "origin": origin.as_str(),
                    "checkpointed": checkpointed,
                    "had_pending_agent_change": had_pending,
                    "undo_snapshot": undo_snapshot
                }),
            );
            Json(json!({
                "success": true,
                "origin": origin.as_str(),
                "checkpointed": checkpointed,
                "had_pending_agent_change": had_pending,
                "undo_snapshot": undo_snapshot
            }))
            .into_response()
        }
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_create_folder(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("folderPath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    match std::fs::create_dir_all(&path) {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        } else {
            std::fs::copy(entry.path(), dst.join(entry.file_name()))?;
        }
    }
    Ok(())
}

async fn handle_backup_folder(Json(body): Json<Value>) -> Response {
    let src = body
        .get("sourcePath")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let src_path = Path::new(src);
    if !src_path.exists() {
        return Json(json!({ "error": "Source folder does not exist" })).into_response();
    }
    let parent = src_path.parent().unwrap_or_else(|| Path::new("."));
    let base_name = src_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("folder");
    let backup_path = parent.join(format!("{}_backup_{}", base_name, now_ms()));
    match copy_dir_recursive(src_path, &backup_path) {
        Ok(_) => Json(json!({
            "success": true,
            "backupPath": backup_path.to_string_lossy()
        }))
        .into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_delete_path(Json(body): Json<Value>) -> Response {
    let tp = body
        .get("targetPath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(tp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let res = if path.is_dir() {
        std::fs::remove_dir_all(&path)
    } else {
        std::fs::remove_file(&path)
    };
    match res {
        Ok(_) => {
            if let Some(ws_root) = get_active_workspace_root() {
                crate::files::remove_baseline_for_path(&ws_root, &path.to_string_lossy());
            }
            Json(json!({ "success": true })).into_response()
        }
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_rename_path(Json(body): Json<Value>) -> Response {
    let old_p = body.get("oldPath").and_then(|v| v.as_str()).unwrap_or("");
    let new_p = body.get("newPath").and_then(|v| v.as_str()).unwrap_or("");
    let old_path = match check_allowed_path(Path::new(old_p)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let new_path = match check_allowed_path(Path::new(new_p)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    match std::fs::rename(&old_path, &new_path) {
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_open_path(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(&path).spawn();
    }
    Json(json!({ "success": true })).into_response()
}

async fn handle_open_excel(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let resolved_fp = match check_allowed_path(Path::new(&fp)) {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let res = tokio::task::spawn_blocking(move || {
        let params = arunika_docs::ExcelComParams {
            action: "open".to_string(),
            file_path: Some(resolved_fp),
            sheet_name: None,
            cell: None,
            value: None,
            cells: Vec::new(),
            bold: None,
            italic: None,
            font_size: None,
            bg_color: None,
            alignment: None,
            source_sheet: None,
            new_sheet_name: None,
        };
        let script = arunika_docs::build_excel_com_script(&params);
        arunika_docs::run_powershell_script("excel_open", &script)
    })
    .await;

    match res {
        Ok(Ok(_)) => Json(json!({ "success": true })).into_response(),
        Ok(Err(e)) => Json(json!({ "error": e })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_open_word(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let resolved_fp = match check_allowed_path(Path::new(&fp)) {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let res = tokio::task::spawn_blocking(move || {
        let params = arunika_docs::WordComParams {
            action: "open".to_string(),
            file_path: Some(resolved_fp),
            text: None,
            paragraph_index: None,
            find_text: None,
            replace_text: None,
            bold: None,
            font_size: None,
            alignment: None,
        };
        let script = arunika_docs::build_word_com_script(&params);
        arunika_docs::run_powershell_script("word_open", &script)
    })
    .await;

    match res {
        Ok(Ok(_)) => Json(json!({ "success": true })).into_response(),
        Ok(Err(e)) => Json(json!({ "error": e })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_open_ppt(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let res = tokio::task::spawn_blocking(move || {
        let params = arunika_docs::PptComParams {
            action: "open".to_string(),
            file_path: Some(fp),
            slide_number: None,
            shape_index: None,
            shape_name: None,
            text: None,
            title: None,
            layout: None,
        };
        let script = arunika_docs::build_ppt_com_script(&params);
        arunika_docs::run_powershell_script("ppt_open", &script)
    })
    .await;

    match res {
        Ok(Ok(_)) => Json(json!({ "success": true })).into_response(),
        Ok(Err(e)) => Json(json!({ "error": e })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_write_excel(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let sheet_name = body
        .get("sheetName")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let rows = body
        .get("rows")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut cells: Vec<(String, String)> = Vec::new();
    for (r_idx, row_val) in rows.iter().enumerate() {
        if let Some(cols) = row_val.as_array() {
            for (c_idx, cell_val) in cols.iter().enumerate() {
                let col_letter = col_idx_to_letter(c_idx);
                let cell_ref = format!("{}{}", col_letter, r_idx + 1);
                let val_str = match cell_val {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                if !val_str.is_empty() {
                    cells.push((cell_ref, val_str));
                }
            }
        }
    }

    let ws_root = get_active_workspace_root().unwrap_or_default();
    let origin = crate::files::WriteOrigin::from_opt_str(
        body.get("origin").and_then(|v| v.as_str()),
    );
    let mut pre_pending = None;
    let mut pre_undo = None;
    if !ws_root.is_empty() {
        let root_path = Path::new(&ws_root);
        if origin == crate::files::WriteOrigin::User {
            crate::files::ensure_workspace_baseline(root_path);
            let pending = crate::files::has_pending_change_for_rel_pub(root_path, &fp);
            pre_pending = Some(pending);
            if pending {
                pre_undo = crate::files::capture_undo_snapshot_pub(root_path, &fp);
            }
        } else {
            crate::files::capture_baseline_before_write(&ws_root, &fp);
        }
    }
    let fp_for_event = fp.clone();

    let res = tokio::task::spawn_blocking(move || {
        let params = arunika_docs::ExcelComParams {
            action: "write_range".to_string(),
            file_path: Some(fp),
            sheet_name,
            cell: None,
            value: None,
            cells,
            bold: None,
            italic: None,
            font_size: None,
            bg_color: None,
            alignment: None,
            source_sheet: None,
            new_sheet_name: None,
        };
        let script = arunika_docs::build_excel_com_script(&params);
        arunika_docs::run_powershell_script("excel_write_grid", &script)
    })
    .await;

    match res {
        Ok(Ok(_)) => {
            let (checkpointed, had_pending, undo_snapshot) = if origin == crate::files::WriteOrigin::User && !ws_root.is_empty() {
                let outcome = crate::files::checkpoint_file_at(
                    Path::new(&ws_root),
                    &fp_for_event,
                    "user_save",
                    None,
                    pre_pending,
                    pre_undo,
                );
                (outcome.checkpointed, outcome.had_pending_agent_change, outcome.undo_snapshot)
            } else {
                (false, false, None)
            };
            if !ws_root.is_empty() && !arunika_contracts::ignore::is_ignored_temp_or_internal_path(&fp_for_event) {
                crate::session::watcher::schedule_graph_refresh_debounced(&ws_root);
            }
            crate::session::message::emit_event(
                &ws_root,
                "file.edited",
                json!({
                    "file": fp_for_event,
                    "origin": origin.as_str(),
                    "checkpointed": checkpointed,
                    "had_pending_agent_change": had_pending,
                    "undo_snapshot": undo_snapshot
                }),
            );
            Json(json!({
                "success": true,
                "origin": origin.as_str(),
                "checkpointed": checkpointed,
                "had_pending_agent_change": had_pending,
                "undo_snapshot": undo_snapshot
            }))
            .into_response()
        }
        Ok(Err(e)) => Json(json!({ "error": e })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

fn col_idx_to_letter(mut idx: usize) -> String {
    let mut out = String::new();
    loop {
        let rem = idx % 26;
        out.insert(0, (b'A' + rem as u8) as char);
        if idx < 26 {
            break;
        }
        idx = idx / 26 - 1;
    }
    out
}

async fn handle_read_binary(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            Json(json!({ "success": true, "base64": b64 })).into_response()
        }
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_engine_info() -> Response {
    let info_path = arunika_dot_dir().join("engine-info.json");
    if let Ok(raw) = std::fs::read_to_string(&info_path) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            return Json(val).into_response();
        }
    }
    Json(json!({
        "port": 4096,
        "hostname": "127.0.0.1",
        "url": "http://127.0.0.1:4096",
        "bridgePort": LOCAL_CLI_BRIDGE_PORT,
        "runtime": "rust"
    }))
    .into_response()
}

async fn handle_get_pos_config() -> Response {
    let p = arunika_dot_dir().join("pos-config.json");
    if let Ok(raw) = std::fs::read_to_string(&p) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            return Json(json!({ "data": val })).into_response();
        }
    }
    let discovered = crate::tool::zen::load_pos_config();
    Json(json!({
        "data": {
            "hostUrl": discovered.host_url,
            "apiKey": discovered.api_key,
            "username": discovered.username,
            "password": discovered.password
        }
    }))
    .into_response()
}

async fn handle_save_pos_config(Json(body): Json<Value>) -> Response {
    let p = arunika_dot_dir().join("pos-config.json");
    match std::fs::write(&p, serde_json::to_string_pretty(&body).unwrap_or_default()) {
        Ok(_) => {
            crate::tool::zen::invalidate_pos_discovery_cache();
            Json(json!({ "success": true })).into_response()
        }
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_pos_status() -> Response {
    let started = std::time::Instant::now();
    let discovered = tokio::task::spawn_blocking(crate::tool::zen::discover_live_pos_endpoint)
        .await
        .unwrap_or_else(|_| json!({ "url": Value::Null, "apiKey": Value::Null, "reachable": false }));
    arunika_contracts::perf::record_metric(
        "engine.handle_pos_status",
        started.elapsed().as_secs_f64() * 1000.0,
        None,
    );
    Json(json!({
        "data": discovered
    }))
    .into_response()
}

async fn handle_read_clipboard_image() -> Response {
    let data_url = tokio::task::spawn_blocking(|| -> Option<String> {
        #[cfg(windows)]
        {
            let ps_script = r#"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$img = [System.Windows.Forms.Clipboard]::GetImage()
if ($img -ne $null) {
    $ms = New-Object System.IO.MemoryStream
    $img.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    [Console]::Out.Write('data:image/png;base64,' + [Convert]::ToBase64String($ms.ToArray()))
}
"#;
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            if let Ok(out) = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if s.starts_with("data:image/") {
                    return Some(s);
                }
            }
        }
        None
    })
    .await
    .ok()
    .flatten();

    Json(json!({ "dataUrl": data_url })).into_response()
}

async fn handle_open_url(Json(body): Json<Value>) -> Response {
    let raw_url = body.get("url").and_then(|v| v.as_str()).unwrap_or("");
    if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("cmd")
                .args(&["/c", "start", "", raw_url])
                .spawn();
        }
        return Json(json!({ "success": true, "url": raw_url })).into_response();
    }
    Json(json!({ "error": "Invalid URL" })).into_response()
}

async fn handle_quit() -> Response {
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        std::process::exit(0);
    });
    Json(json!({ "ok": true })).into_response()
}

pub fn locate_web_dist() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("ARUNIKA_WEB_DIST") {
        let p = PathBuf::from(custom);
        if p.join("index.html").exists() {
            return Some(p);
        }
    }

    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("web"));
            candidates.push(exe_dir.join("apps/dist"));
            candidates.push(exe_dir.join("apps/web/dist"));
            let mut cur = Some(exe_dir);
            for _ in 0..5 {
                if let Some(d) = cur {
                    candidates.push(d.join("apps/dist"));
                    candidates.push(d.join("apps/web/dist"));
                    candidates.push(d.join("apps/desktop/web"));
                    candidates.push(d.join("web"));
                    cur = d.parent();
                }
            }
        }
    }
    if let Some(cwd) = fallback_current_dir_for_tool("desktop::locate_web_dist") {
        candidates.push(cwd.join("apps/dist"));
        candidates.push(cwd.join("apps/web/dist"));
        candidates.push(cwd.join("apps/desktop/web"));
    }

    candidates.into_iter().find(|p| p.join("index.html").exists())
}

pub fn try_serve_static_asset(uri_path: &str) -> Option<Response> {
    if uri_path.starts_with("/api/")
        || uri_path.starts_with("/session")
        || uri_path.starts_with("/provider")
        || uri_path.starts_with("/messaging")
        || uri_path.starts_with("/knowledge")
    {
        return None;
    }

    let dist_dir = locate_web_dist()?;
    let rel = uri_path.trim_start_matches('/');
    let target_file = if rel.is_empty() {
        dist_dir.join("index.html")
    } else {
        let candidate = dist_dir.join(rel);
        if candidate.is_file() {
            candidate
        } else {
            dist_dir.join("index.html")
        }
    };

    let bytes = std::fs::read(&target_file).ok()?;
    let mime = mime_guess::from_path(&target_file).first_or_octet_stream();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime.as_ref())
        .body(Body::from(bytes))
        .ok()
}

pub const DESKTOP_INIT_SCRIPT: &str = r#"
(function() {
  window.addEventListener('contextmenu', function(e) {
    e.preventDefault();
  }, true);

  if (window.arunikaDesktop) return;
  const ORIGIN = window.location.origin || 'http://127.0.0.1:4096';
  const postJson = async (path, body) => {
    const r = await fetch(ORIGIN + path, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body || {})
    });
    return await r.json();
  };

  window.arunikaDesktop = {
    isDesktop: true,
    platform: 'win32',
    runtime: 'rust-tauri-wry',
    minimize: () => {
      try { if (window.ipc) window.ipc.postMessage('minimize'); } catch {}
    },
    maximize: () => {
      try { if (window.ipc) window.ipc.postMessage('maximize'); } catch {}
    },
    close: () => {
      try { if (window.ipc) window.ipc.postMessage('close'); else postJson('/api/desktop/quit', {}); } catch {}
    },
    quit: () => {
      try { if (window.ipc) window.ipc.postMessage('close'); else postJson('/api/desktop/quit', {}); } catch {}
    },
    startDrag: () => {
      try { if (window.ipc) window.ipc.postMessage('drag'); } catch {}
    },
    isMaximized: async () => false,
    onMaximizedChange: () => () => {},
    pickFolder: async () => {
      const res = await postJson('/api/desktop/pick-folder', {});
      return { path: res && res.path ? res.path : null };
    },
    getFolderTree: (folderPath) => postJson('/api/desktop/folder-tree', { folderPath }),
    readFile: (filePath) => postJson('/api/desktop/read-file', { filePath }),
    writeFile: (filePath, content) => postJson('/api/desktop/write-file', { filePath, content }),
    createFolder: (folderPath) => postJson('/api/desktop/create-folder', { folderPath }),
    backupFolder: (sourcePath) => postJson('/api/desktop/backup-folder', { sourcePath: sourcePath || localStorage.getItem('arunika_active_folder') || '' }),
    deletePath: (targetPath) => postJson('/api/desktop/delete-path', { targetPath }),
    renamePath: (oldPath, newPath) => postJson('/api/desktop/rename-path', { oldPath, newPath }),
    openPath: (filePath) => postJson('/api/desktop/open-path', { filePath }),
    openExcelNative: (filePath) => postJson('/api/desktop/open-excel', { filePath }),
    openWordNative: (filePath) => postJson('/api/desktop/open-word', { filePath }),
    openPptNative: (filePath) => postJson('/api/desktop/open-ppt', { filePath }),
    parseExcel: (filePath) => postJson('/api/desktop/parse-excel', { filePath }),
    parseWord: (filePath) => postJson('/api/desktop/parse-word', { filePath }),
    parseDeck: (filePath) => postJson('/api/desktop/parse-deck', { filePath }),
    parsePpt: (filePath) => postJson('/api/desktop/parse-ppt', { filePath }),
    parsePdf: (filePath, maxPages) => postJson('/api/desktop/parse-pdf', { filePath, maxPages }),
    writeExcel: (filePath, rows, sheetName) => postJson('/api/desktop/write-excel', { filePath, rows, sheetName }),
    readBinaryFile: (filePath) => postJson('/api/desktop/read-binary', { filePath }),
    readClipboardImage: async () => {
      const res = await postJson('/api/desktop/read-clipboard-image', {});
      return res && res.dataUrl ? res.dataUrl : null;
    },
    getEngineInfo: async () => {
      const r = await fetch(ORIGIN + '/api/desktop/engine-info');
      return await r.json();
    },
    ping: () => Promise.resolve('desktop'),
    resetZoom: () => {},
    setTheme: (_theme) => Promise.resolve(),
    notify: (payload) => {
      try {
        if (typeof Notification !== 'undefined' && Notification.permission === 'granted') {
          new Notification(payload.title || 'Arunika', { body: payload.body || '' });
        }
      } catch {}
    },
    getSystemInfo: () => ({
      runtime: 'Native Rust Hybrid',
      engine: 'Axum v0.7 + Tokio v1.40',
      desktop: 'Tauri v2 + Microsoft Edge WebView2',
      docs: 'Native Win32 COM Sidecar (arunika-docs)',
      os: 'Windows_NT x64'
    }),
  };
})();
"#;

fn resolve_handler_workspace(payload: Option<&Value>) -> Result<String, Response> {
    if let Some(dir) = payload
        .and_then(|p| p.get("workspace_dir").or_else(|| p.get("directory")))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(dir.to_string());
    }
    require_workspace_root()
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|_| {
            (
                StatusCode::PRECONDITION_FAILED,
                Json(json!({
                    "error": "workspace_not_set",
                    "status": "workspace_not_set"
                })),
            )
                .into_response()
        })
}

async fn handle_reconcile_audit(Json(payload): Json<Value>) -> Response {
    let workspace = match resolve_handler_workspace(Some(&payload)) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let session_id = payload
        .get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("reconcile_session");
    let res = crate::tool::reconcile::execute_audit_reconciliation(
        &crate::host::EngineToolHost::default(),
        session_id,
        &workspace,
        &payload,
    );
    Json(res).into_response()
}

async fn handle_folder_watch(Json(payload): Json<Value>) -> Response {
    let workspace = match resolve_handler_workspace(Some(&payload)) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let detect_all = payload.get("detect_all").and_then(|v| v.as_bool()).unwrap_or(false);
    let res = crate::session::watcher::scan_workspace_directory(&workspace, detect_all);
    Json(res).into_response()
}

async fn handle_folder_watch_ack(Json(payload): Json<Value>) -> Response {
    let workspace = match resolve_handler_workspace(Some(&payload)) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let filenames = payload
        .get("filenames")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect::<Vec<String>>()
        });
    let res = crate::session::watcher::acknowledge_detected_documents(&workspace, filenames);
    Json(res).into_response()
}

async fn handle_executive_synthesize(Json(payload): Json<Value>) -> Response {
    let workspace = match resolve_handler_workspace(Some(&payload)) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let session_id = payload
        .get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("executive_session");
    let res = crate::tool::synthesize::execute_generate_executive_summary(
        &crate::host::EngineToolHost::default(),
        session_id,
        &workspace,
        &payload,
    );
    Json(res).into_response()
}

async fn handle_governance_manage(Json(payload): Json<Value>) -> Response {
    let workspace = match resolve_handler_workspace(Some(&payload)) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let session_id = payload
        .get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("governance_session");
    let res = crate::tool::governance::execute_manage_governance(
        &crate::host::EngineToolHost::default(),
        session_id,
        &workspace,
        &payload,
    );
    Json(res).into_response()
}

async fn handle_telegram_dispatch(Json(payload): Json<Value>) -> Response {
    let workspace = match resolve_handler_workspace(Some(&payload)) {
        Ok(w) => w,
        Err(resp) => return resp,
    };
    let session_id = payload
        .get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("telegram_session");
    let kind = payload
        .get("kind")
        .or_else(|| payload.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("alert");
    let res = if kind == "alert" {
        crate::tool::telegram::execute_send_telegram_alert(
            &crate::host::EngineToolHost::default(),
            session_id,
            &workspace,
            &payload,
        )
        .await
    } else {
        crate::tool::telegram::execute_dispatch_telegram_report(
            &crate::host::EngineToolHost::default(),
            session_id,
            &workspace,
            &payload,
        )
        .await
    };
    Json(res).into_response()
}

fn extract_notify_fields(payload: &Value) -> (String, String) {
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Arunika Workstation")
        .to_string();
    let body = payload
        .get("body")
        .or_else(|| payload.get("message"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Document response completed.")
        .to_string();
    (title, body)
}

async fn handle_desktop_notify(Json(payload): Json<Value>) -> impl IntoResponse {
    let (title, body) = extract_notify_fields(&payload);

    let result = tokio::task::spawn_blocking(move || -> Result<String, String> {
        #[cfg(windows)]
        {
            const ARUNIKA_ICON_BYTES: &[u8] = include_bytes!("../assets/128x128.png");
            let icon_path = std::env::var("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir())
                .join("Arunika")
                .join("arunika-logo.png");
            if let Some(parent) = icon_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if !icon_path.exists() {
                let _ = std::fs::write(&icon_path, ARUNIKA_ICON_BYTES);
            }
            let icon_win_path = icon_path.to_string_lossy().to_string();
            let icon_file_uri = format!("file:///{}", icon_win_path.replace('\\', "/"));
            let exe_path = std::env::current_exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let xml_escape = |s: &str| -> String {
                s.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('"', "&quot;")
                    .replace('\'', "&apos;")
            };
            let ps_escape = |s: &str| -> String { s.replace('\'', "''") };
            let t_xml = ps_escape(&xml_escape(&title));
            let b_xml = ps_escape(&xml_escape(&body));
            let icon_win_escaped = ps_escape(&icon_win_path);
            let icon_uri_escaped = ps_escape(&xml_escape(&icon_file_uri));
            let exe_escaped = ps_escape(&exe_path);
            let tag = format!("arunika-{}", crate::paths::now_ms());
            let script = format!(
                "$ErrorActionPreference = 'Stop'\n\
                try {{\n\
                    New-Item -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Force | Out-Null\n\
                    Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Name 'DisplayName' -Value 'Arunika' -Force\n\
                    Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Name 'IconUri' -Value '{}' -Force\n\
                    Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Name 'IconBackgroundColor' -Value '00000000' -Force\n\
                    $nsKey = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\Arunika'\n\
                    New-Item -Path $nsKey -Force | Out-Null\n\
                    Set-ItemProperty -Path $nsKey -Name 'ShowInActionCenter' -Type DWord -Value 1 -Force\n\
                    Set-ItemProperty -Path $nsKey -Name 'ShowBanner' -Type DWord -Value 1 -Force\n\
                    $lnkPath = Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Arunika.lnk'\n\
                    $targetExe = '{}'\n\
                    if ($targetExe -and (-not (Test-Path $lnkPath))) {{\n\
                        $lnkDir = Split-Path -Parent $lnkPath\n\
                        if (-not (Test-Path $lnkDir)) {{ New-Item -ItemType Directory -Path $lnkDir -Force | Out-Null }}\n\
                        $ws = New-Object -ComObject WScript.Shell\n\
                        $sc = $ws.CreateShortcut($lnkPath)\n\
                        $sc.TargetPath = $targetExe\n\
                        $sc.WorkingDirectory = Split-Path -Parent $targetExe\n\
                        $sc.Description = 'Arunika Workstation'\n\
                        $sc.IconLocation = $targetExe + ',0'\n\
                        $sc.Save()\n\
                        Add-Type -TypeDefinition @\"\n\
using System;\n\
using System.Runtime.InteropServices;\n\
using System.Runtime.InteropServices.ComTypes;\n\
public static class ArunikaShortcutAumid {{\n\
    [ComImport, Guid(\"00021401-0000-0000-C000-000000000046\")] class CShellLink {{ }}\n\
    [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid(\"886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99\")]\n\
    interface IPropertyStore {{\n\
        int GetCount(out uint cProps);\n\
        int GetAt(uint iProp, out PropertyKey pkey);\n\
        int GetValue(ref PropertyKey key, out PropVariant pv);\n\
        int SetValue(ref PropertyKey key, ref PropVariant pv);\n\
        int Commit();\n\
    }}\n\
    [StructLayout(LayoutKind.Sequential, Pack = 4)] public struct PropertyKey {{ public Guid fmtid; public uint pid; }}\n\
    [StructLayout(LayoutKind.Explicit)] public struct PropVariant {{\n\
        [FieldOffset(0)] public ushort vt;\n\
        [FieldOffset(8)] public IntPtr p;\n\
    }}\n\
    public static void Set(string lnkPath, string aumid) {{\n\
        var link = new CShellLink();\n\
        var pf = (IPersistFile)link;\n\
        pf.Load(lnkPath, 2);\n\
        var store = (IPropertyStore)link;\n\
        var key = new PropertyKey {{ fmtid = new Guid(\"9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3\"), pid = 5 }};\n\
        var pv = new PropVariant {{ vt = 31, p = Marshal.StringToCoTaskMemUni(aumid) }};\n\
        try {{ store.SetValue(ref key, ref pv); store.Commit(); pf.Save(lnkPath, true); }}\n\
        finally {{ Marshal.FreeCoTaskMem(pv.p); }}\n\
    }}\n\
}}\n\
\"@\n\
                        [ArunikaShortcutAumid]::Set($lnkPath, 'Arunika')\n\
                    }}\n\
                    [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null\n\
                    [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime] | Out-Null\n\
                    $notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Arunika')\n\
                    if ($notifier.Setting -ne 'Enabled') {{\n\
                        Write-Output ('SETTING:' + $notifier.Setting)\n\
                        exit 0\n\
                    }}\n\
                    $xml = New-Object Windows.Data.Xml.Dom.XmlDocument\n\
                    $xml.LoadXml('<toast duration=\"short\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text><image placement=\"appLogoOverride\" src=\"{}\"/></binding></visual><audio src=\"ms-winsoundevent:Notification.Default\"/></toast>')\n\
                    $toast = [Windows.UI.Notifications.ToastNotification]::new($xml)\n\
                    $toast.Tag = '{}'\n\
                    $toast.Group = 'arunika'\n\
                    $notifier.Show($toast)\n\
                    Write-Output 'OK'\n\
                }} catch {{\n\
                    Write-Output ('ERR:' + $_.Exception.Message)\n\
                }}",
                icon_win_escaped, exe_escaped, t_xml, b_xml, icon_uri_escaped, tag
            );
            let out = arunika_docs::run_powershell_script("notify", &script)?;
            if let Some(setting) = out.strip_prefix("SETTING:") {
                return Err(format!("Windows notifications are disabled ({}).", setting.trim()));
            }
            if let Some(err) = out.strip_prefix("ERR:") {
                return Err(err.trim().to_string());
            }
            Ok(out)
        }
        #[cfg(not(windows))]
        {
            let _ = (&title, &body);
            Ok("skipped".to_string())
        }
    })
    .await;

    match result {
        Ok(Ok(_)) => Json(json!({ "ok": true })),
        Ok(Err(e)) => Json(json!({ "ok": false, "error": e })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

async fn handle_check_updates() -> impl IntoResponse {
    let current_version = crate::installation::version();
    let client = reqwest::Client::builder()
        .user_agent(crate::installation::user_agent("updater"))
        .timeout(std::time::Duration::from_secs(6))
        .build();

    let client = match client {
        Ok(c) => c,
        Err(e) => {
            return Json(json!({
                "status": "error",
                "message": format!("Failed to create HTTP client: {}", e),
                "has_update": false,
                "current_version": current_version,
            }));
        }
    };

    let url = "https://api.github.com/repos/jlsrngo/Arunika/releases/latest";
    let res = client.get(url).send().await;

    match res {
        Ok(resp) => {
            if resp.status().is_success() {
                if let Ok(rel) = resp.json::<Value>().await {
                    let tag = rel.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").trim();
                    let latest_version = tag.trim_start_matches('v');
                    let release_url = rel.get("html_url").and_then(|v| v.as_str()).unwrap_or("https://github.com/jlsrngo/Arunika/releases");
                    let release_notes = rel.get("body").and_then(|v| v.as_str()).unwrap_or("");

                    let has_update = !latest_version.is_empty() && latest_version != current_version;

                    let mut download_url = release_url.to_string();
                    if let Some(assets) = rel.get("assets").and_then(|a| a.as_array()) {
                        for asset in assets {
                            if let Some(name) = asset.get("name").and_then(|n| n.as_str()) {
                                if name.ends_with(".exe") || name.ends_with(".msi") {
                                    if let Some(dl) = asset.get("browser_download_url").and_then(|u| u.as_str()) {
                                        download_url = dl.to_string();
                                        break;
                                    }
                                }
                            }
                        }
                    }

                    return Json(json!({
                        "status": "ok",
                        "has_update": has_update,
                        "current_version": current_version,
                        "latest_version": latest_version,
                        "release_url": release_url,
                        "download_url": download_url,
                        "release_notes": release_notes,
                    }));
                }
            }
            Json(json!({
                "status": "ok",
                "has_update": false,
                "current_version": current_version,
                "latest_version": current_version,
                "message": "Repository is up to date.",
            }))
        }
        Err(e) => Json(json!({
            "status": "offline_or_error",
            "has_update": false,
            "current_version": current_version,
            "message": format!("Could not reach GitHub Releases: {}", e),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn desktop_workspace_handlers_return_workspace_not_set_when_unset() {
        clear_active_workspace_root();
        let rt = crate::EngineRuntime::in_memory();
        let routes = [
            ("POST", "/api/reconcile/audit"),
            ("POST", "/api/desktop/folder-watch"),
            ("POST", "/api/desktop/folder-watch/acknowledge"),
            ("POST", "/api/executive/synthesize"),
            ("POST", "/api/governance/manage"),
            ("POST", "/api/telegram/dispatch"),
        ];
        for (method, path) in routes {
            let body = if method == "POST" {
                Some(b"{}".to_vec())
            } else {
                None
            };
            let headers = if method == "POST" {
                vec![("content-type".to_string(), "application/json".to_string())]
            } else {
                vec![]
            };
            let (status, _, bytes) = rt.dispatch_local(method, path, headers, body).await;
            assert_eq!(status, 412, "expected 412 for {method} {path}");
            let v: Value = serde_json::from_slice(&bytes).expect("json body");
            assert_eq!(
                v["status"].as_str(),
                Some("workspace_not_set"),
                "unexpected status for {method} {path}: {v}"
            );
        }
    }

    #[test]
    fn extract_notify_fields_supports_body_message_and_defaults() {
        assert_eq!(
            super::extract_notify_fields(&json!({ "title": "Hi", "body": "Body text" })),
            ("Hi".to_string(), "Body text".to_string())
        );
        assert_eq!(
            super::extract_notify_fields(&json!({ "title": "Alert", "message": "Fallback msg" })),
            ("Alert".to_string(), "Fallback msg".to_string())
        );
        assert_eq!(
            super::extract_notify_fields(&json!({})),
            (
                "Arunika Workstation".to_string(),
                "Document response completed.".to_string()
            )
        );
    }
}
