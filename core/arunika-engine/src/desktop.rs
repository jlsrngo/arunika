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

pub fn get_active_workspace_root() -> Option<String> {
    ACTIVE_WORKSPACE_ROOT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

pub fn set_active_workspace_root(dir: &str) {
    let norm = normalize_workspace_path(dir);
    if let Ok(mut guard) = ACTIVE_WORKSPACE_ROOT
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        crate::session::watcher::seed_baseline_snapshot(&norm);
        crate::files::ensure_workspace_baseline(Path::new(&norm));
        *guard = Some(norm);
    }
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
        .route("/api/desktop/parse-excel", post(handle_parse_excel))
        .route("/api/desktop/parse-word", post(handle_parse_word))
        .route("/api/desktop/parse-deck", post(handle_parse_deck))
        .route("/api/desktop/export-deck-pdf", post(handle_export_deck_pdf))
        .route("/api/desktop/open-ppt", post(handle_open_ppt))
        .route("/api/desktop/parse-ppt", post(handle_parse_ppt))
        .route("/api/desktop/parse-pdf", post(handle_parse_pdf))
        .route("/api/desktop/write-excel", post(handle_write_excel))
        .route("/api/desktop/read-binary", post(handle_read_binary))
        .route("/api/desktop/read-clipboard-image", post(handle_read_clipboard_image))
        .route("/api/desktop/engine-info", get(handle_engine_info))
        .route("/api/desktop/pos-config", get(handle_get_pos_config).post(handle_save_pos_config))
        .route("/api/pos/status", get(handle_pos_status))
        .route("/api/sop/playbooks", get(handle_list_sop_playbooks).post(handle_list_sop_playbooks_post))
        .route("/api/sop/generate", post(handle_generate_sop_playbooks))
        .route("/api/sop/save", post(handle_save_sop_playbook))
        .route("/api/sop/delete", post(handle_delete_sop_playbook))
        .route("/api/sop/execute", post(handle_execute_sop_playbook))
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

fn build_tree_recursive(dir: &Path, depth: usize) -> Vec<Value> {
    if depth > 6 {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || name.starts_with("~$")
            || matches!(
                name.as_str(),
                "node_modules" | "dist" | "build" | "__pycache__" | ".git" | "target"
            )
        {
            continue;
        }
        let full_path = entry.path();
        let full_str = full_path.to_string_lossy().to_string();
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                let children = build_tree_recursive(&full_path, depth + 1);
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
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let ws_root = get_active_workspace_root().unwrap_or_else(|| {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|c| c.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
    });
    crate::files::capture_baseline_before_write(&ws_root, &path.to_string_lossy());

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
            crate::session::message::emit_event(
                &ws_root,
                "file.edited",
                json!({ "file": path.to_string_lossy() }),
            );
            Json(json!({ "success": true })).into_response()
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

async fn handle_parse_ppt(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    match arunika_docs::build_ppt_map(&path.to_string_lossy()) {
        Ok(json_str) => {
            let parsed: Value = serde_json::from_str(&json_str).unwrap_or_else(|_| json!({}));
            Json(json!({
                "success": true,
                "data": parsed
            }))
            .into_response()
        }
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

async fn handle_parse_pdf(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return Json(json!({ "error": e.to_string() })).into_response(),
    };
    match arunika_pdf::import_pdf_bytes(&bytes) {
        Ok(doc) => {
            let val = serde_json::to_value(&doc).unwrap_or_else(|_| json!({}));
            Json(json!({
                "success": true,
                "data": val
            }))
            .into_response()
        }
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

async fn handle_parse_word(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let is_docx = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("docx"))
        .unwrap_or(false);
    if is_docx {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(doc) = arunika_word::import_docx_bytes(&bytes) {
                if let Ok(mut val) = serde_json::to_value(&doc) {
                    if let Some(obj) = val.as_object_mut() {
                        let media_b64: serde_json::Map<String, Value> = doc
                            .media
                            .iter()
                            .map(|(k, v)| {
                                use base64::Engine as _;
                                (k.clone(), json!(base64::engine::general_purpose::STANDARD.encode(v)))
                            })
                            .collect();
                        obj.insert("media_base64".to_string(), Value::Object(media_b64));
                    }
                    return Json(json!({
                        "success": true,
                        "data": val
                    }))
                    .into_response();
                }
            }
        }
    }
    match arunika_docs::build_word_map(&path.to_string_lossy()) {
        Ok(json_str) => {
            let parsed: Value = serde_json::from_str(&json_str).unwrap_or_else(|_| json!({}));
            Json(json!({
                "success": true,
                "data": parsed
            }))
            .into_response()
        }
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

async fn handle_parse_deck(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return Json(json!({ "error": e.to_string() })).into_response(),
    };
    match arunika_deck::import_pptx_bytes(&bytes) {
        Ok(doc) => {
            let mut val = serde_json::to_value(&doc).unwrap_or_else(|_| json!({}));
            if let Some(obj) = val.as_object_mut() {
                let media_b64: serde_json::Map<String, Value> = doc
                    .media
                    .iter()
                    .map(|(k, v)| {
                        use base64::Engine as _;
                        (k.clone(), json!(base64::engine::general_purpose::STANDARD.encode(v)))
                    })
                    .collect();
                obj.insert("media_base64".to_string(), Value::Object(media_b64));
            }
            Json(json!({
                "success": true,
                "data": val
            }))
            .into_response()
        }
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

async fn handle_export_deck_pdf(Json(body): Json<Value>) -> Response {
    let fp = body
        .get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let path = match check_allowed_path(Path::new(fp)) {
        Ok(p) => p,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
    };
    let doc = match arunika_deck::import_pptx_bytes(&bytes) {
        Ok(d) => d,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    };

    let mut opts = arunika_deck::PdfOptions::default();
    if let Some(layout_str) = body.get("layout").and_then(|v| v.as_str()) {
        if let Some(parsed) = arunika_deck::parse_page_layout(layout_str, None) {
            opts.layout = parsed;
        }
    }
    if let Some(paper_id) = body.get("paper").and_then(|v| v.as_str()) {
        let landscape = body.get("landscape").and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(sz) = arunika_deck::paper_size(paper_id, landscape) {
            opts.paper = sz;
        }
    }
    if let Some(include_hidden) = body.get("includeHidden").and_then(|v| v.as_bool()) {
        opts.include_hidden = include_hidden;
    }
    if let Some(range) = body.get("slidesRange").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
        match arunika_deck::parse_slides_range(range, doc.slides.len()) {
            Ok(indices) => opts.slides = Some(indices),
            Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        }
    }

    match arunika_deck::export_pdf_bytes(&doc, &opts) {
        Ok(pdf_bytes) => {
            let file_stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("presentation");
            let safe_name: String = file_stem
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
                .collect();
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/pdf".to_string()),
                    (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{safe_name}.pdf\"")),
                ],
                Body::from(pdf_bytes),
            )
                .into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    }
}

fn serialize_grid_model_sheet(sheet: &arunika_grid::GridModel) -> Value {
    let row_count = (sheet.row_count as usize).clamp(1, 2000);
    let col_count = (sheet.col_count as usize).clamp(1, 200);
    let mut rows = Vec::with_capacity(row_count);
    for r in 0..row_count {
        let mut row_cells = Vec::with_capacity(col_count);
        for c in 0..col_count {
            row_cells.push(sheet.display_cell(arunika_grid::CellRef::new(r as u32, c as u32)));
        }
        rows.push(row_cells);
    }

    let mut styles_map = serde_json::Map::new();
    for (addr, style) in &sheet.styles {
        if (addr.row as usize) < row_count && (addr.col as usize) < col_count {
            styles_map.insert(
                format!("{},{}", addr.row, addr.col),
                json!({
                    "fillHex": style.fill_hex,
                    "fontColorHex": style.font_color_hex,
                    "bold": style.bold,
                    "italic": style.italic,
                    "align": style.align,
                    "numFmt": style.num_fmt,
                }),
            );
        }
    }

    let mut formulas_map = serde_json::Map::new();
    for (addr, expr) in &sheet.formulas {
        if (addr.row as usize) < row_count && (addr.col as usize) < col_count {
            formulas_map.insert(format!("{},{}", addr.row, addr.col), json!(format!("={expr}")));
        }
    }

    let merges: Vec<Value> = sheet
        .merges
        .iter()
        .map(|m| {
            json!({
                "start": { "row": m.start.row, "col": m.start.col },
                "end": { "row": m.end.row, "col": m.end.col },
            })
        })
        .collect();

    let freeze_panes = sheet
        .freeze_panes
        .map(|p| json!({ "row": p.row, "col": p.col }));

    let row_heights: Vec<f32> = (0..row_count)
        .map(|r| sheet.row_height(r as u32))
        .collect();
    let col_widths: Vec<f32> = (0..col_count)
        .map(|c| sheet.col_width(c as u32))
        .collect();

    json!({
        "name": sheet.name,
        "rows": rows,
        "styles": styles_map,
        "formulas": formulas_map,
        "merges": merges,
        "freezePanes": freeze_panes,
        "rowHeights": row_heights,
        "colWidths": col_widths,
    })
}

async fn handle_parse_excel(Json(body): Json<Value>) -> Response {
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
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "xlsx" || ext == "xlsm" {
        match std::fs::read(&path).and_then(|bytes| {
            arunika_grid::import_xlsx_bytes(&bytes)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        }) {
            Ok(eng) => {
                let mut sheets = serde_json::Map::new();
                let mut rich_sheets = Vec::new();
                let mut first_sheet_name = String::new();
                let mut first_rows: Vec<Vec<String>> = Vec::new();

                for (idx, sh) in eng.all_sheets().into_iter().enumerate() {
                    let rich = serialize_grid_model_sheet(sh);
                    let row_grid = rich.get("rows").cloned().unwrap_or_else(|| json!([[""]]));
                    if idx == 0 {
                        first_sheet_name = sh.name.clone();
                        first_rows = serde_json::from_value(row_grid.clone()).unwrap_or_default();
                    }
                    sheets.insert(sh.name.clone(), row_grid);
                    rich_sheets.push(rich);
                }

                return Json(json!({
                    "success": true,
                    "sheetName": first_sheet_name,
                    "sheets": sheets,
                    "richSheets": rich_sheets,
                    "rows": first_rows
                }))
                .into_response();
            }
            Err(_) => {}
        }
    } else if ext == "csv" || ext == "tsv" {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let mut model = arunika_grid::GridModel::new("Sheet1", 1, 1);
            if ext == "tsv" {
                let normalized: String = text
                    .lines()
                    .map(|line| {
                        line.split('\t')
                            .map(|cell| {
                                if cell.contains(',') || cell.contains('"') {
                                    format!("\"{}\"", cell.replace('"', "\"\""))
                                } else {
                                    cell.to_string()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                model.from_csv(&normalized);
            } else {
                model.from_csv(&text);
            }
            let rich = serialize_grid_model_sheet(&model);
            let rows_val = rich.get("rows").cloned().unwrap_or_else(|| json!([[""]]));
            let first_rows: Vec<Vec<String>> =
                serde_json::from_value(rows_val.clone()).unwrap_or_default();
            let mut sheets = serde_json::Map::new();
            sheets.insert("Sheet1".to_string(), rows_val);
            return Json(json!({
                "success": true,
                "sheetName": "Sheet1",
                "sheets": sheets,
                "richSheets": [rich],
                "rows": first_rows
            }))
            .into_response();
        }
    }

    match arunika_docs::build_excel_map(&path.to_string_lossy()) {
        Ok(json_str) => {
            let parsed: Value = serde_json::from_str(&json_str).unwrap_or_else(|_| json!({}));
            let mut sheets = serde_json::Map::new();
            let mut first_sheet_name = String::new();
            let mut first_rows: Vec<Vec<String>> = Vec::new();

            if let Some(sh_arr) = parsed.get("sheets").and_then(|v| v.as_array()) {
                for (idx, sh) in sh_arr.iter().enumerate() {
                    let sname = sh
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Sheet1")
                        .to_string();
                    if idx == 0 {
                        first_sheet_name = sname.clone();
                    }
                    let row_count = sh.get("rowCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let col_count = sh.get("colCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let mut grid = vec![vec![String::new(); col_count.max(1)]; row_count.min(500)];
                    if let Some(cells_arr) = sh.get("cells").and_then(|v| v.as_array()) {
                        for cell in cells_arr {
                            if let Some(cref) = cell.get("ref").and_then(|v| v.as_str()) {
                                if let Some((r, c)) = arunika_docs::parse_cell_ref(cref) {
                                    if r < 500 {
                                        while grid.len() <= r {
                                            grid.push(vec![String::new(); col_count.max(c + 1)]);
                                        }
                                        if grid[r].len() <= c {
                                            grid[r].resize(c + 1, String::new());
                                        }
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
                                        grid[r][c] = txt;
                                    }
                                }
                            }
                        }
                    }
                    if idx == 0 {
                        first_rows = grid.clone();
                    }
                    sheets.insert(sname, json!(grid));
                }
            }
            Json(json!({
                "success": true,
                "sheetName": first_sheet_name,
                "sheets": sheets,
                "rows": first_rows
            }))
            .into_response()
        }
        Err(e) => Json(json!({ "error": e })).into_response(),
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
    crate::files::capture_baseline_before_write(&ws_root, &fp);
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
            crate::session::message::emit_event(
                &ws_root,
                "file.edited",
                json!({ "file": fp_for_event }),
            );
            Json(json!({ "success": true })).into_response()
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
        Ok(_) => Json(json!({ "success": true })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

async fn handle_pos_status() -> Response {
    let discovered = crate::tool::zen::discover_live_pos_endpoint();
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
    if let Ok(cwd) = std::env::current_dir() {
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
  // Suppress browser context menu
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
    // The UI reads `result.path` (same contract as the Electron preload), so answer { path }.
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
    // No engineFetch / bridgeFetch / SSE relay here on purpose: the page is served from the
    // engine's own origin, so lib/api.ts talks to /api over plain same-origin HTTP. The old
    // relay shims had the wrong signature (opts object vs (path, init)) and returned
    // { data } instead of { body }, which made every API call throw and left History,
    // Knowledge and Model Providers empty.
  };
})();
"#;

#[cfg(windows)]
pub fn hide_console_window() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleWindow() -> *mut std::ffi::c_void;
    }
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: *mut std::ffi::c_void, n_cmd_show: i32) -> i32;
    }
    unsafe {
        let hwnd = GetConsoleWindow();
        if !hwnd.is_null() {
            ShowWindow(hwnd, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn hide_console_window() {}

#[derive(Debug, Clone, Copy)]
pub enum DesktopAction {
    Minimize,
    Maximize,
    Close,
    Drag,
}

pub fn launch_desktop_window(url: &str) {
    use tao::{
        dpi::LogicalSize,
        event::{Event, WindowEvent},
        event_loop::{ControlFlow, EventLoopBuilder},
        window::{Theme, WindowBuilder},
    };
    use wry::WebViewBuilder;

    let event_loop = EventLoopBuilder::<DesktopAction>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    #[cfg(target_os = "windows")]
    use tao::platform::windows::WindowBuilderExtWindows;

    let mut builder = WindowBuilder::new()
        .with_title("Arunika")
        .with_inner_size(LogicalSize::new(1360.0, 860.0))
        .with_min_inner_size(LogicalSize::new(960.0, 640.0))
        .with_theme(Some(Theme::Dark))
        .with_decorations(false)
        .with_resizable(true);

    let icon_rgba = include_bytes!("icon_64x64.rgba");
    if let Ok(icon) = tao::window::Icon::from_rgba(icon_rgba.to_vec(), 64, 64) {
        builder = builder.with_window_icon(Some(icon));
    }

    #[cfg(target_os = "windows")]
    {
        builder = builder.with_undecorated_shadow(false);
    }

    let window = builder
        .build(&event_loop)
        .expect("Failed to create Arunika desktop window");

    window.set_decorations(false);

    #[cfg(target_os = "windows")]
    unsafe {
        use tao::platform::windows::WindowExtWindows;
        let hwnd = window.hwnd();

        #[link(name = "user32")]
        extern "system" {
            fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, new_long: isize) -> isize;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                flags: u32,
            ) -> i32;
        }

        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        const GWL_STYLE: i32 = -16;
        const WS_CAPTION: isize = 0x00C00000;
        const WS_THICKFRAME: isize = 0x00040000;
        const SWP_FRAMECHANGED: u32 = 0x0020;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOZORDER: u32 = 0x0004;

        let mut style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        style &= !WS_CAPTION;
        style |= WS_THICKFRAME;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);

        let dark_mode: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            20,
            &dark_mode as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        let round_preference: u32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd,
            33,
            &round_preference as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let border_color: u32 = 0xFFFFFFFE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            34,
            &border_color as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }

    let proxy_c = proxy.clone();

    let data_dir = arunika_dot_dir().join("webview2");
    let _ = std::fs::create_dir_all(&data_dir);
    let mut web_context = wry::WebContext::new(Some(data_dir));

    let _webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_initialization_script(DESKTOP_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let msg = req.body().as_str();
            match msg {
                "minimize" => {
                    let _ = proxy_c.send_event(DesktopAction::Minimize);
                }
                "maximize" => {
                    let _ = proxy_c.send_event(DesktopAction::Maximize);
                }
                "close" => {
                    let _ = proxy_c.send_event(DesktopAction::Close);
                }
                "drag" => {
                    let _ = proxy_c.send_event(DesktopAction::Drag);
                }
                _ => {}
            }
        })
        .with_url(url)
        .build(&window)
        .expect("Failed to initialize WebView2 runtime");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(DesktopAction::Minimize) => {
                window.set_minimized(true);
            }
            Event::UserEvent(DesktopAction::Maximize) => {
                window.set_maximized(!window.is_maximized());
            }
            Event::UserEvent(DesktopAction::Close) => {
                *control_flow = ControlFlow::Exit;
                std::process::exit(0);
            }
            Event::UserEvent(DesktopAction::Drag) => {
                let _ = window.drag_window();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
                std::process::exit(0);
            }
            _ => {}
        }
    });
}

async fn handle_list_sop_playbooks() -> impl IntoResponse {
    let workspace = get_active_workspace_root().unwrap_or_else(|| ".".to_string());
    let playbooks = crate::tool::sop::load_workspace_playbooks(&workspace);
    Json(serde_json::json!({
        "status": "success",
        "workspace_dir": workspace,
        "count": playbooks.len(),
        "playbooks": playbooks
    }))
}

async fn handle_list_sop_playbooks_post(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let playbooks = crate::tool::sop::load_workspace_playbooks(&workspace);
    Json(serde_json::json!({
        "status": "success",
        "workspace_dir": workspace,
        "count": playbooks.len(),
        "playbooks": playbooks
    }))
}

async fn handle_generate_sop_playbooks(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let res = crate::tool::sop::generate_playbooks_from_folder(&workspace);
    Json(res)
}

async fn handle_save_sop_playbook(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let res = crate::tool::sop::save_custom_playbook(&workspace, &payload);
    Json(res)
}

async fn handle_delete_sop_playbook(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let playbook_id = payload.get("playbook_id").and_then(|v| v.as_str()).unwrap_or("");
    let res = crate::tool::sop::delete_custom_playbook(&workspace, playbook_id);
    Json(res)
}

async fn handle_execute_sop_playbook(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    
    let session_id = payload.get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("sop_session");

    let res = crate::tool::sop::execute_sop_playbook(&crate::host::EngineToolHost::default(), session_id, &workspace, &payload);
    Json(res)
}

async fn handle_reconcile_audit(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    
    let session_id = payload.get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("reconcile_session");

    let res = crate::tool::reconcile::execute_audit_reconciliation(&crate::host::EngineToolHost::default(), session_id, &workspace, &payload);
    Json(res)
}

async fn handle_folder_watch(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let detect_all = payload.get("detect_all").and_then(|v| v.as_bool()).unwrap_or(false);
    let res = crate::session::watcher::scan_workspace_directory(&workspace, detect_all);
    Json(res)
}

async fn handle_folder_watch_ack(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let filenames = payload.get("filenames")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect::<Vec<String>>());
    let res = crate::session::watcher::acknowledge_detected_documents(&workspace, filenames);
    Json(res)
}
async fn handle_executive_synthesize(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let session_id = payload.get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("executive_session");
    let res = crate::tool::synthesize::execute_generate_executive_summary(&crate::host::EngineToolHost::default(), session_id, &workspace, &payload);
    Json(res)
}
async fn handle_governance_manage(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload.get("workspace_dir")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
    let session_id = payload.get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("governance_session");
    let res = crate::tool::governance::execute_manage_governance(&crate::host::EngineToolHost::default(), session_id, &workspace, &payload);
    Json(res)
}
async fn handle_telegram_dispatch(Json(payload): Json<Value>) -> impl IntoResponse {
    let workspace = payload
        .get("workspace_dir")
        .or_else(|| payload.get("directory"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| get_active_workspace_root())
        .unwrap_or_else(|| ".".to_string());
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
        crate::tool::telegram::execute_send_telegram_alert(&crate::host::EngineToolHost::default(), session_id, &workspace, &payload).await
    } else {
        crate::tool::telegram::execute_dispatch_telegram_report(&crate::host::EngineToolHost::default(), session_id, &workspace, &payload).await
    };
    Json(res)
}

async fn handle_desktop_notify(Json(payload): Json<Value>) -> impl IntoResponse {
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Arunika Workstation")
        .to_string();
    let body = payload
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("Document response completed.")
        .to_string();

    tokio::task::spawn_blocking(move || {
        #[cfg(windows)]
        {
            const ARUNIKA_ICON_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");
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
            let script = format!(
                "try {{\n\
                    New-Item -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Force | Out-Null\n\
                    Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Name 'DisplayName' -Value 'Arunika' -Force\n\
                    Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Name 'IconUri' -Value '{}' -Force\n\
                    Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\AppUserModelId\\Arunika' -Name 'IconBackgroundColor' -Value '00000000' -Force\n\
                    [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null\n\
                    [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null\n\
                    $xml = New-Object Windows.Data.Xml.Dom.XmlDocument\n\
                    $xml.LoadXml('<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text><image placement=\"appLogoOverride\" src=\"{}\"/></binding></visual></toast>')\n\
                    $toast = [Windows.UI.Notifications.ToastNotification]::new($xml)\n\
                    $toast.Tag = 'arunika-status'\n\
                    $toast.Group = 'arunika'\n\
                    [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Arunika').Show($toast)\n\
                }} catch {{}}",
                icon_win_escaped, t_xml, b_xml, icon_uri_escaped
            );
            let _ = arunika_docs::run_powershell_script("notify", &script);
        }
    });

    Json(json!({ "ok": true }))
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
