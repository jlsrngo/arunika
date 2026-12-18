use super::resolve_isolated_path;
use arunika_deck::{
    apply_deck_ir, export_pdf_bytes, export_pptx_bytes, import_pptx_bytes, paper_size,
    parse_page_layout, parse_slides_range, DeckEngine, DeckIrAction, PdfOptions,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static TOOL_DECKS: OnceLock<Mutex<HashMap<String, DeckEngine>>> = OnceLock::new();

fn store() -> &'static Mutex<HashMap<String, DeckEngine>> {
    TOOL_DECKS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn deck_ir_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "deck_ir",
            "description": "Create or edit presentations in pure Rust (arunika-deck) using declarative Deck IR actions, with direct .pptx/.pdf/.md/.html/.txt export and .pptx import.",
            "parameters": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Presentation session identifier" },
                    "title": { "type": "string", "description": "Deck title" },
                    "input_path": { "type": "string", "description": "Optional workspace-relative .pptx file to import before applying actions" },
                    "output_path": { "type": "string", "description": "Optional workspace-relative output path (.pptx, .pdf, .md, .html, .txt)" },
                    "pdf_layout": { "type": "string", "enum": ["slides", "notes", "handouts", "handouts_2", "handouts_3", "handouts_4", "handouts_6", "handouts_9"], "description": "Optional PDF layout when output_path ends with .pdf" },
                    "pdf_paper": { "type": "string", "enum": ["letter", "a4", "legal", "a3"], "description": "Optional PDF paper size for notes/handouts layouts" },
                    "pdf_landscape": { "type": "boolean", "description": "Rotate PDF paper orientation to landscape for notes/handouts" },
                    "handouts_per_page": { "type": "integer", "minimum": 1, "maximum": 9 },
                    "include_hidden": { "type": "boolean", "description": "Include hidden slides in PDF export" },
                    "slides_range": { "type": "string", "description": "Optional 1-based slide selection e.g. '1-3, 5' for PDF export" },
                    "read_slides": { "type": "boolean", "description": "Return slide titles, element counts, and notes in response" },
                    "actions": {
                        "type": "array",
                        "description": "Ordered list of Deck IR actions",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": {
                                    "type": "string",
                                    "enum": [
                                        "add_slide",
                                        "remove_slide",
                                        "duplicate_slide",
                                        "reorder_slide",
                                        "set_slide_title",
                                        "add_textbox",
                                        "add_bullets",
                                        "add_shape",
                                        "add_table",
                                        "add_image",
                                        "add_chart",
                                        "add_smartart",
                                        "add_animation",
                                        "set_section",
                                        "set_layout",
                                        "set_notes",
                                        "set_transition",
                                        "set_background",
                                        "set_theme",
                                        "find_replace",
                                        "undo",
                                        "redo"
                                    ]
                                },
                                "slide_index": { "type": "integer", "minimum": 0 },
                                "title": { "type": "string" },
                                "subtitle": { "type": "string" },
                                "text": { "type": "string" },
                                "items": { "type": "array", "items": { "type": "string" } },
                                "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" } } },
                                "notes": { "type": "string" },
                                "background_color": { "type": "string" },
                                "transition": { "type": "string", "enum": ["none", "fade", "push", "wipe"] }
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

fn execute_deck_ir_inner(workspace_dir: &str, arguments: &Value) -> Result<Value, String> {
    let id = arguments
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "[CHECK] `id` is required".to_string())?;

    let actions: Vec<DeckIrAction> = match arguments.get("actions") {
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| format!("[CHECK] invalid `actions` IR payload: {e}"))?,
        None => Vec::new(),
    };

    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(in_rel) = arguments
        .get("input_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let src = resolve_isolated_path(workspace_dir, in_rel)
            .map_err(|e| format!("[CHECK] invalid `input_path` `{in_rel}`: {e}"))?;
        let bytes = std::fs::read(&src).map_err(|e| format!("[CHECK] read `{in_rel}`: {e}"))?;
        let doc = import_pptx_bytes(&bytes).map_err(|e| format!("[CHECK] {e}"))?;
        guard.insert(id.to_string(), DeckEngine::from_doc(doc));
    }

    let title = arguments
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Deck 1");
    let eng = guard
        .entry(id.to_string())
        .or_insert_with(|| DeckEngine::new(title));
    if let Some(t) = arguments.get("title").and_then(|v| v.as_str()) {
        eng.doc.title = t.to_string();
    }

    let summary = apply_deck_ir(eng, &actions)?;

    let read_slides = if arguments
        .get("read_slides")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let slides: Vec<Value> = eng
            .doc
            .slides
            .iter()
            .enumerate()
            .map(|(i, s)| {
                json!({
                    "index": i,
                    "title": s.title,
                    "subtitle": s.subtitle,
                    "elements": s.elements.len(),
                    "notes": s.notes,
                })
            })
            .collect();
        Some(slides)
    } else {
        None
    };

    let written_path = if let Some(out_rel) = arguments
        .get("output_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let target = resolve_isolated_path(workspace_dir, out_rel)
            .map_err(|e| format!("[CHECK] invalid `output_path` `{out_rel}`: {e}"))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let lower = out_rel.to_ascii_lowercase();
        if lower.ends_with(".pdf") {
            let mut pdf_opts = PdfOptions::default();
            if let Some(layout_str) = arguments.get("pdf_layout").and_then(|v| v.as_str()) {
                let per_page = arguments
                    .get("handouts_per_page")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as u8);
                pdf_opts.layout = parse_page_layout(layout_str, per_page).ok_or_else(|| {
                    format!("[CHECK] unsupported `pdf_layout` `{layout_str}`")
                })?;
            }
            if let Some(paper_id) = arguments.get("pdf_paper").and_then(|v| v.as_str()) {
                let landscape = arguments
                    .get("pdf_landscape")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                pdf_opts.paper = paper_size(paper_id, landscape).ok_or_else(|| {
                    format!("[CHECK] unsupported `pdf_paper` `{paper_id}`")
                })?;
            }
            if let Some(include_hidden) = arguments.get("include_hidden").and_then(|v| v.as_bool()) {
                pdf_opts.include_hidden = include_hidden;
            }
            if let Some(range_str) = arguments
                .get("slides_range")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let indices = parse_slides_range(range_str, eng.doc.slides.len())
                    .map_err(|e| format!("[CHECK] {e}"))?;
                pdf_opts.slides = Some(indices);
            }
            let bytes = export_pdf_bytes(&eng.doc, &pdf_opts).map_err(|e| format!("[CHECK] {e}"))?;
            std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".md") {
            std::fs::write(&target, eng.doc.to_markdown().as_bytes()).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".html") || lower.ends_with(".htm") {
            std::fs::write(&target, eng.doc.to_html().as_bytes()).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".txt") {
            std::fs::write(&target, eng.doc.plain_text().as_bytes()).map_err(|e| e.to_string())?;
        } else {
            let bytes = export_pptx_bytes(&eng.doc)?;
            std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        }
        Some(target.to_string_lossy().to_string())
    } else {
        None
    };

    Ok(json!({
        "ok": true,
        "id": id,
        "summary": summary,
        "slides": read_slides,
        "output_path": written_path,
    }))
}

pub fn execute_deck_ir(workspace_dir: &str, arguments: &Value) -> Value {
    match execute_deck_ir_inner(workspace_dir, arguments) {
        Ok(val) => val,
        Err(err) => json!({ "ok": false, "error": err }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_ir_executes_declarative_json_and_exports_pptx() {
        let ws = std::env::temp_dir().join(format!(
            "arunika_deck_ir_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&ws).unwrap();
        let ws_str = ws.to_string_lossy().to_string();

        let req = json!({
            "id": "deck-demo",
            "title": "Q4 Board Deck",
            "output_path": "out/board.pptx",
            "read_slides": true,
            "actions": [
                { "op": "add_slide", "title": "Revenue Growth", "subtitle": "FY26" },
                { "op": "add_bullets", "slide_index": 0, "items": ["ARR +42%", "NRR 118%"] },
                { "op": "set_notes", "slide_index": 0, "notes": "Emphasize enterprise retention." }
            ]
        });
        let res = execute_deck_ir(&ws_str, &req);
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["summary"]["slide_count"], 1);
        assert!(ws.join("out/board.pptx").exists());

        let reimport = execute_deck_ir(
            &ws_str,
            &json!({
                "id": "deck-reimport",
                "input_path": "out/board.pptx",
                "read_slides": true
            }),
        );
        assert_eq!(reimport["ok"], true, "{reimport}");
        assert_eq!(reimport["slides"][0]["title"], "Revenue Growth");
        assert_eq!(
            reimport["slides"][0]["notes"],
            "Emphasize enterprise retention."
        );

        let bad = execute_deck_ir(
            &ws_str,
            &json!({
                "id": "deck-bad",
                "actions": [{ "op": "remove_slide", "slide_index": 99 }]
            }),
        );
        assert_eq!(bad["ok"], false);
        assert!(bad["error"].as_str().unwrap().contains("[CHECK]"));

        let pdf_req = json!({
            "id": "deck-demo",
            "output_path": "out/board-notes.pdf",
            "pdf_layout": "notes",
            "pdf_paper": "a4",
            "slides_range": "1"
        });
        let pdf_res = execute_deck_ir(&ws_str, &pdf_req);
        assert_eq!(pdf_res["ok"], true, "{pdf_res}");
        let pdf_bytes = std::fs::read(ws.join("out/board-notes.pdf")).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-"));

        let bad_range = execute_deck_ir(
            &ws_str,
            &json!({
                "id": "deck-demo",
                "output_path": "out/invalid.pdf",
                "slides_range": "99"
            }),
        );
        assert_eq!(bad_range["ok"], false);
        assert!(bad_range["error"].as_str().unwrap().contains("[CHECK]"));

        let _ = std::fs::remove_dir_all(&ws);
    }
}
