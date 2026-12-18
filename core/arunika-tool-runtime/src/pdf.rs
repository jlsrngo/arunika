use super::resolve_isolated_path;
use arunika_pdf::{apply_pdf_ir, export_pdf_bytes, import_pdf_bytes, PdfEngine, PdfIrAction};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static TOOL_PDFS: OnceLock<Mutex<HashMap<String, PdfEngine>>> = OnceLock::new();

fn store() -> &'static Mutex<HashMap<String, PdfEngine>> {
    TOOL_PDFS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn pdf_ir_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "pdf_ir",
            "description": "Create, edit, merge, or inspect PDF files in pure Rust (arunika-pdf) using declarative PDF IR actions, with direct .pdf/.md/.txt export and .pdf import.",
            "parameters": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "PDF session identifier" },
                    "title": { "type": "string", "description": "PDF document title" },
                    "input_path": { "type": "string", "description": "Optional workspace-relative .pdf file to import before applying actions" },
                    "merge_path": { "type": "string", "description": "Optional workspace-relative .pdf file to append/merge into this document" },
                    "output_path": { "type": "string", "description": "Optional workspace-relative output path (.pdf, .md, .txt)" },
                    "read_pages": { "type": "boolean", "description": "Return page text and metadata in response" },
                    "actions": {
                        "type": "array",
                        "description": "Ordered list of PDF IR actions",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": {
                                    "type": "string",
                                    "enum": [
                                        "add_page",
                                        "remove_page",
                                        "rotate_page",
                                        "add_heading",
                                        "add_text",
                                        "add_table",
                                        "add_shape",
                                        "add_chart",
                                        "add_annotation",
                                        "set_watermark",
                                        "set_header_footer",
                                        "add_bookmark",
                                        "find_replace",
                                        "undo",
                                        "redo"
                                    ]
                                },
                                "page_index": { "type": "integer", "minimum": 0 },
                                "text": { "type": "string" },
                                "title": { "type": "string" },
                                "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" } } }
                            },
                            "required": ["op"]
                        }
                    }
                },
                "required": ["id"]
            }
        }
    })
}

fn execute_pdf_ir_inner(workspace_dir: &str, arguments: &Value) -> Result<Value, String> {
    let id = arguments
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "[CHECK] pdf_ir requires non-empty string 'id'".to_string())?;

    let mut imported_doc = None;
    if let Some(in_rel) = arguments.get("input_path").and_then(|v| v.as_str()) {
        let in_path = resolve_isolated_path(workspace_dir, in_rel)?;
        let bytes = std::fs::read(&in_path)
            .map_err(|e| format!("Failed to read input_path '{in_rel}': {e}"))?;
        imported_doc = Some(import_pdf_bytes(&bytes)?);
    }

    let mut merge_doc = None;
    if let Some(m_rel) = arguments.get("merge_path").and_then(|v| v.as_str()) {
        let m_path = resolve_isolated_path(workspace_dir, m_rel)?;
        let bytes = std::fs::read(&m_path)
            .map_err(|e| format!("Failed to read merge_path '{m_rel}': {e}"))?;
        merge_doc = Some(import_pdf_bytes(&bytes)?);
    }

    let mut actions: Vec<PdfIrAction> = Vec::new();
    if let Some(arr) = arguments.get("actions").and_then(|v| v.as_array()) {
        for (i, item) in arr.iter().enumerate() {
            let act: PdfIrAction = serde_json::from_value(item.clone())
                .map_err(|e| format!("[CHECK] invalid pdf action at index {i}: {e}"))?;
            actions.push(act);
        }
    }

    let mut guard = store()
        .lock()
        .map_err(|_| "pdf store mutex poisoned".to_string())?;
    let title = arguments
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled PDF");
    let eng = if let Some(doc) = imported_doc {
        let e = guard.entry(id.to_string()).or_insert_with(|| PdfEngine::new(title));
        *e = PdfEngine::from_document(doc);
        e
    } else {
        guard
            .entry(id.to_string())
            .or_insert_with(|| PdfEngine::new(title))
    };

    if let Some(mdoc) = merge_doc {
        eng.merge_document(mdoc);
    }

    let summary = apply_pdf_ir(eng, &actions)?;

    let mut written_path: Option<String> = None;
    if let Some(out_rel) = arguments.get("output_path").and_then(|v| v.as_str()) {
        let out_path = resolve_isolated_path(workspace_dir, out_rel)?;
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output directory: {e}"))?;
        }
        let lower = out_rel.to_ascii_lowercase();
        let bytes = if lower.ends_with(".md") {
            eng.doc.to_markdown().into_bytes()
        } else if lower.ends_with(".txt") {
            eng.doc.plain_text().into_bytes()
        } else {
            export_pdf_bytes(&eng.doc)?
        };
        std::fs::write(&out_path, bytes)
            .map_err(|e| format!("Failed to write '{out_rel}': {e}"))?;
        written_path = Some(out_path.to_string_lossy().into_owned());
    }

    let read_pages = arguments
        .get("read_pages")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let pages_info = if read_pages {
        Some(
            eng.doc
                .pages
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    json!({
                        "index": i,
                        "width_pt": p.width_pt,
                        "height_pt": p.height_pt,
                        "rotation_deg": p.rotation_deg,
                        "element_count": p.elements.len(),
                        "text": p.plain_text(),
                    })
                })
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };

    Ok(json!({
        "ok": true,
        "id": id,
        "summary": summary,
        "output_path": written_path,
        "pages": pages_info,
    }))
}

pub fn execute_pdf_ir(workspace_dir: &str, arguments: &Value) -> Value {
    match execute_pdf_ir_inner(workspace_dir, arguments) {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn pdf_ir_executes_declarative_json_and_exports_pdf() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let ws = std::env::temp_dir().join(format!("arunika_pdf_ir_test_{nanos}"));
        std::fs::create_dir_all(&ws).unwrap();
        let ws_str = ws.to_string_lossy().into_owned();

        let req = json!({
            "id": "pdf1",
            "title": "Board Memo",
            "output_path": "out/memo.pdf",
            "read_pages": true,
            "actions": [
                { "op": "add_page", "size": "a4" },
                { "op": "add_heading", "page_index": 0, "level": 1, "text": "Q4 Board Memo" },
                { "op": "add_text", "page_index": 0, "text": "Revenue grew 42% YoY.", "y_pt": 90.0 }
            ]
        });
        let res = execute_pdf_ir(&ws_str, &req);
        assert_eq!(res["ok"], true);
        assert!(ws.join("out/memo.pdf").exists());

        let reimport = execute_pdf_ir(
            &ws_str,
            &json!({
                "id": "pdf2",
                "input_path": "out/memo.pdf",
                "read_pages": true
            }),
        );
        assert_eq!(reimport["ok"], true);
        assert!(reimport["pages"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("Q4 Board Memo"));

        let _ = std::fs::remove_dir_all(&ws);
    }
}
