
use serde_json::{json, Value};

use super::resolve_isolated_path;
use arunika_contracts::ToolHost;

pub fn write_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "write",
            "description": include_str!("prompt/write.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "filePath": { "type": "string", "description": "Relative path to the file inside workspace." },
                    "content": { "type": "string", "description": "Full file content to write." }
                },
                "required": ["filePath", "content"]
            }
        }
    })
}

pub fn execute_write(host: &dyn ToolHost, session_id: &str, workspace_dir: &str, arguments: &Value) -> Value {
    let fp = arguments
        .get("filePath")
        .or_else(|| arguments.get("path"))
        .or_else(|| arguments.get("file"))
        .or_else(|| arguments.get("target"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let content = arguments
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if crate::governance::is_document_locked(workspace_dir, fp) {
        return json!({ "error": format!("Document Governance Lock: '{}' is marked FINAL_LOCKED and is read-only. Unlock via manage_document_governance before editing.", fp) });
    }
    match resolve_isolated_path(workspace_dir, fp) {
        Ok(p) => {
            let before_content = std::fs::read_to_string(&p).unwrap_or_default();
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            host.capture_baseline_before_write(workspace_dir, fp);
            host.record_document_change(workspace_dir, fp, &before_content, content);
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let write_res = if ext == "docx" && !content.starts_with("PK\x03\x04") {
                match arunika_docs::create_docx_from_markdown(content) {
                    Ok(docx_bytes) => std::fs::write(&p, docx_bytes),
                    Err(_) => std::fs::write(&p, content),
                }
            } else {
                std::fs::write(&p, content)
            };
            match write_res {
                Ok(_) => {
                    host.event_sink().emit(
                        workspace_dir,
                        "file.edited",
                        json!({
                            "file": fp,
                            "sessionID": session_id,
                            "before": before_content,
                            "after": content
                        }),
                    );
                    let _ = crate::format::format_file(workspace_dir, &p.to_string_lossy());
                    let diags = crate::lsp::collect_file_diagnostics(workspace_dir, &p);
                    if let Some(block) = crate::lsp::format_diagnostics_report(fp, &diags) {
                        json!({
                            "ok": true,
                            "bytesWritten": content.len(),
                            "output": format!("Wrote file successfully.\n\nLSP errors detected in this file, please fix:\n{}", block)
                        })
                    } else {
                        json!({ "ok": true, "bytesWritten": content.len() })
                    }
                }
                Err(e) => json!({ "error": format!("Write error: {}", e) }),
            }
        }
        Err(e) => json!({ "error": e }),
    }
}
