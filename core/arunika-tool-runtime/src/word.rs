use super::resolve_isolated_path;
use arunika_word::{
    apply_word_ir, export_docx_bytes, import_docx_bytes, Block, WordEngine, WordIrAction,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static TOOL_WORDS: OnceLock<Mutex<HashMap<String, WordEngine>>> = OnceLock::new();

fn store() -> &'static Mutex<HashMap<String, WordEngine>> {
    TOOL_WORDS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn word_ir_tool_definition() -> Value {
    let mut action_props = match json!({
        "op": {
            "type": "string",
            "enum": [
                "add_paragraph",
                "set_paragraph",
                "format_runs",
                "remove_block",
                "add_heading",
                "add_list",
                "add_table",
                "set_table_cell",
                "merge_table_cells",
                "add_page_break",
                "set_section",
                "add_comment",
                "add_footnote",
                "find_replace",
                "add_toc",
                "track_change",
                "accept_revisions",
                "reject_revisions",
                "add_image",
                "mail_merge",
                "add_equation",
                "add_endnote",
                "add_content_control",
                "set_protection",
                "set_paragraph_layout",
                "transform_case",
                "eval_table_formula",
                "sort_table",
                "convert_text_to_table",
                "convert_table_to_text",
                "add_shape",
                "add_citation",
                "add_bibliography",
                "define_style",
                "add_section_break",
                "set_table_cell_style",
                "add_field",
                "add_chart",
                "add_smart_art",
                "add_dictionary_word",
                "undo",
                "redo"
            ]
        },
        "index": { "type": "integer", "minimum": 0 },
        "text": { "type": "string" },
        "runs": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "text": { "type": "string" },
                    "bold": { "type": "boolean" },
                    "italic": { "type": "boolean" },
                    "underline": { "type": "boolean" },
                    "strike": { "type": "boolean" },
                    "font_family": { "type": "string" },
                    "font_size_pt": { "type": "number" },
                    "color": { "type": "string" },
                    "highlight": { "type": "string" },
                    "hyperlink": { "type": "string" }
                },
                "required": ["text"]
            }
        },
        "style_id": { "type": "string", "description": "Normal, Title, Heading1..Heading6, Quote" },
        "align": { "type": "string", "enum": ["left", "center", "right", "justify"] },
        "level": { "type": "integer", "minimum": 0, "maximum": 6 },
        "kind": { "type": "string", "enum": ["bullet", "numbered", "insert", "delete"] },
        "watermark": { "type": "string" },
        "title": { "type": "string" },
        "media_id": { "type": "string" },
        "width_pt": { "type": "number" },
        "height_pt": { "type": "number" },
        "alt": { "type": "string" },
        "records": {
            "type": "array",
            "items": { "type": "object" }
        },
        "items": { "type": "array", "items": { "type": "string" } },
        "rows": {
            "type": "array",
            "items": { "type": "array", "items": { "type": "string" } }
        },
        "has_header": { "type": "boolean" },
        "row": { "type": "integer", "minimum": 0 },
        "col": { "type": "integer", "minimum": 0 },
        "shading": { "type": "string" }
    }) {
        Value::Object(m) => m,
        _ => unreachable!(),
    };
    if let Value::Object(extra) = json!({
        "r1": { "type": "integer", "minimum": 0 },
        "c1": { "type": "integer", "minimum": 0 },
        "r2": { "type": "integer", "minimum": 0 },
        "c2": { "type": "integer", "minimum": 0 },
        "orientation": { "type": "string", "enum": ["portrait", "landscape"] },
        "columns": { "type": "integer", "minimum": 1 },
        "header_text": { "type": "string" },
        "footer_text": { "type": "string" },
        "page_numbers": { "type": "boolean" },
        "author": { "type": "string" },
        "find": { "type": "string" },
        "replace": { "type": "string" },
        "case_sensitive": { "type": "boolean" },
        "bookmark": { "type": "string" }
    }) {
        action_props.extend(extra);
    }

    json!({
        "type": "function",
        "function": {
            "name": "word_ir",
            "description": "Execute declarative Word IR actions on an internal pure-Rust Word document engine (headings, styled paragraphs, lists, tables, sections, headers/footers, comments, footnotes, find/replace) and export directly to .docx, .md, .html, or .txt without Python.",
            "parameters": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Document identifier in session" },
                    "title": { "type": "string", "description": "Document title" },
                    "actions": {
                        "type": "array",
                        "description": "Ordered list of declarative Word IR actions",
                        "items": {
                            "type": "object",
                            "properties": action_props,
                            "required": ["op"]
                        }
                    },
                    "input_path": { "type": "string", "description": "Optional workspace-relative .docx file path to load before applying actions" },
                    "read_blocks": { "type": "boolean", "description": "If true, returns structured blocks after applying IR" },
                    "output_path": { "type": "string", "description": "Optional workspace-relative .docx, .md, .html, or .txt file path to write directly from the Rust Word engine" }
                },
                "required": ["id"]
            }
        }
    })
}

fn execute_word_ir_inner(workspace_dir: &str, arguments: &Value) -> Result<Value, String> {
    let id = arguments
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "[CHECK] `id` is required".to_string())?;

    let actions: Vec<WordIrAction> = match arguments.get("actions") {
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
        let doc = import_docx_bytes(&bytes).map_err(|e| format!("[CHECK] {e}"))?;
        guard.insert(id.to_string(), WordEngine::from_doc(doc));
    }

    let title = arguments
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Document 1");
    let eng = guard
        .entry(id.to_string())
        .or_insert_with(|| WordEngine::new(title));
    if let Some(t) = arguments.get("title").and_then(|v| v.as_str()) {
        eng.doc.title = t.to_string();
    }

    let summary = apply_word_ir(eng, &actions)?;

    let read_blocks = if arguments
        .get("read_blocks")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let blocks: Vec<Value> = eng
            .doc
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| match b {
                Block::Para(p) => json!({
                    "index": i,
                    "kind": "paragraph",
                    "style": p.props.style_id,
                    "text": p.text(),
                }),
                Block::Table(t) => json!({
                    "index": i,
                    "kind": "table",
                    "rows": t.rows.len(),
                }),
                Block::PageBreak => json!({
                    "index": i,
                    "kind": "page_break",
                }),
                Block::Toc { title } => json!({
                    "index": i,
                    "kind": "toc",
                    "title": title,
                }),
                Block::Image { media_id, width_pt, height_pt, alt } => json!({
                    "index": i,
                    "kind": "image",
                    "media_id": media_id,
                    "width_pt": width_pt,
                    "height_pt": height_pt,
                    "alt": alt,
                }),
                Block::Equation { latex } => json!({
                    "index": i,
                    "kind": "equation",
                    "latex": latex,
                }),
                Block::ContentControl { tag, alias, control_kind, value, checked, .. } => json!({
                    "index": i,
                    "kind": "content_control",
                    "tag": tag,
                    "alias": alias,
                    "control_kind": control_kind,
                    "value": value,
                    "checked": checked,
                }),
                Block::Shape { shape_kind, text, width_pt, height_pt, fill_color, border_color } => json!({
                    "index": i,
                    "kind": "shape",
                    "shape_kind": shape_kind,
                    "text": text,
                    "width_pt": width_pt,
                    "height_pt": height_pt,
                    "fill_color": fill_color,
                    "border_color": border_color,
                }),
                Block::Bibliography { title, style } => json!({
                    "index": i,
                    "kind": "bibliography",
                    "title": title,
                    "style": style,
                }),
                Block::SectionBreak(sec) => json!({
                    "index": i,
                    "kind": "section_break",
                    "orientation": sec.orientation,
                    "columns": sec.columns,
                    "break_type": sec.break_type,
                }),
                Block::Field { field_kind, target, label } => json!({
                    "index": i,
                    "kind": "field",
                    "field_kind": field_kind,
                    "target": target,
                    "label": label,
                }),
                Block::Chart { title, chart_kind, categories, series } => json!({
                    "index": i,
                    "kind": "chart",
                    "title": title,
                    "chart_kind": chart_kind,
                    "categories": categories.len(),
                    "series": series.len(),
                }),
                Block::SmartArt { layout, items } => json!({
                    "index": i,
                    "kind": "smart_art",
                    "layout": layout,
                    "items": items,
                }),
            })
            .collect();
        Some(blocks)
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
        if lower.ends_with(".md") {
            std::fs::write(&target, eng.doc.to_markdown().as_bytes()).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".html") || lower.ends_with(".htm") {
            std::fs::write(&target, eng.doc.to_html().as_bytes()).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".rtf") {
            std::fs::write(&target, eng.doc.to_rtf().as_bytes()).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".tex") {
            std::fs::write(&target, eng.doc.to_latex().as_bytes()).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".txt") {
            std::fs::write(&target, eng.doc.plain_text().as_bytes()).map_err(|e| e.to_string())?;
        } else if lower.ends_with(".odt") {
            let bytes = arunika_word::export_odt_bytes(&eng.doc)?;
            std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        } else {
            let bytes = export_docx_bytes(&eng.doc)?;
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
        "stats": eng.doc.stats(),
        "blocks": read_blocks,
        "output_path": written_path,
    }))
}

pub fn execute_word_ir(workspace_dir: &str, arguments: &Value) -> Value {
    match execute_word_ir_inner(workspace_dir, arguments) {
        Ok(val) => val,
        Err(err) => json!({ "ok": false, "error": err }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_ir_executes_declarative_json_and_exports_docx() {
        let tmp = std::env::temp_dir().join(format!(
            "arunika_word_ir_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let ws = tmp.to_string_lossy().to_string();

        let req = json!({
            "id": "memo-test",
            "title": "Executive Memo",
            "actions": [
                { "op": "add_heading", "level": 1, "text": "Executive Summary" },
                {
                    "op": "add_paragraph",
                    "runs": [
                        { "text": "Revenue: ", "bold": true },
                        { "text": "$250,000", "color": "#16A34A" }
                    ]
                },
                {
                    "op": "add_table",
                    "rows": [
                        ["Branch", "Revenue"],
                        ["Jakarta", "250000"]
                    ],
                    "has_header": true
                },
                {
                    "op": "set_section",
                    "header_text": "INTERNAL",
                    "footer_text": "Arunika",
                    "page_numbers": true
                }
            ],
            "read_blocks": true,
            "output_path": "memo.docx"
        });
        let res = execute_word_ir(&ws, &req);
        assert_eq!(res["ok"], true);
        assert_eq!(res["summary"]["block_count"], 3);
        let bytes = std::fs::read(tmp.join("memo.docx")).unwrap();
        assert!(bytes.starts_with(b"PK"));

        let reimport = execute_word_ir(
            &ws,
            &json!({
                "id": "memo-reimport",
                "input_path": "memo.docx",
                "read_blocks": true,
                "output_path": "memo.md"
            }),
        );
        assert_eq!(reimport["ok"], true);
        assert_eq!(reimport["blocks"][0]["text"], "Executive Summary");
        let md = std::fs::read_to_string(tmp.join("memo.md")).unwrap();
        assert!(md.contains("# Executive Summary"));

        let bad = execute_word_ir(
            &ws,
            &json!({
                "id": "memo-bad",
                "actions": [{ "op": "add_heading", "level": 9, "text": "Bad" }]
            }),
        );
        assert_eq!(bad["ok"], false);
        assert!(bad["error"].as_str().unwrap_or("").starts_with("[CHECK]"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
