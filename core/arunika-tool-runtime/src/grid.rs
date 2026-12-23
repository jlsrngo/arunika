use super::resolve_isolated_path;
use arunika_grid::{
    apply_ir, export_workbook_xlsx_bytes, import_xlsx_bytes_with_warnings, CellRef, GridEngine,
    GridIrAction, RangeRef,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static TOOL_GRIDS: OnceLock<Mutex<HashMap<String, GridEngine>>> = OnceLock::new();
static TOOL_GRID_WARNINGS: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();

fn store() -> &'static Mutex<HashMap<String, GridEngine>> {
    TOOL_GRIDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn warnings_store() -> &'static Mutex<HashMap<String, Vec<String>>> {
    TOOL_GRID_WARNINGS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn safe_copy_xlsx_path(target: &Path) -> PathBuf {
    let ext = target
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s == "xlsx" || s == "xlsm")
        .unwrap_or_else(|| "xlsx".to_string());
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("workbook");
    let new_name = if stem.ends_with(".arunika") {
        format!("{stem}.{ext}")
    } else {
        format!("{stem}.arunika.{ext}")
    };
    match target.parent() {
        Some(parent) => parent.join(new_name),
        None => PathBuf::from(new_name),
    }
}

pub fn grid_ir_tool_definition() -> Value {
    let mut action_props = match json!({
        "op": {
            "type": "string",
            "enum": [
                "set_cell",
                "set_range",
                "add_row",
                "remove_row",
                "add_column",
                "remove_column",
                "resize_row",
                "resize_column",
                "set_style",
                "set_cond_format",
                "merge_cells",
                "unmerge_cells",
                "set_autofilter",
                "add_table",
                "add_chart",
                "set_validation",
                "define_name",
                "set_page_setup",
                "set_comment",
                "freeze_panes",
                "add_sheet",
                "switch_sheet",
                "sort_range",
                "fill_series",
                "select",
                "undo",
                "redo"
            ]
        },
        "cell": { "type": "string" },
        "name": { "type": "string", "description": "Sheet, table, or defined range name" },
        "value": { "type": "string" },
        "start": { "type": "string" },
        "values": {
            "type": "array",
            "items": { "type": "array", "items": { "type": "string" } }
        },
        "at": { "type": "integer", "minimum": 0 },
        "index": { "type": "integer", "minimum": 0 },
        "height": { "type": "number" },
        "width": { "type": "number" },
        "range": { "type": "string" },
        "fill": { "type": "string", "description": "Hex RGB background color e.g. #CF6613" },
        "font_color": { "type": "string", "description": "Hex RGB text color e.g. #FFFFFF" },
        "bold": { "type": "boolean" },
        "italic": { "type": "boolean" },
        "underline": { "type": "boolean" },
        "font_family": { "type": "string", "description": "Font family name e.g. Calibri, Arial, Georgia" },
        "font_size": { "type": "integer", "minimum": 1, "description": "Font size in points e.g. 11" },
        "wrap_text": { "type": "boolean" },
        "indent": { "type": "integer", "minimum": 0, "description": "Horizontal text indent level" },
        "align": { "type": "string", "enum": ["left", "center", "right"] },
        "border": { "type": "string", "enum": ["thin", "medium", "double"] },
        "border_color": { "type": "string", "description": "Hex RGB border color e.g. #222222" },
        "num_fmt": { "type": "string", "description": "Excel number format code e.g. #,##0 or 0.00%" },
        "key_col": { "type": "integer", "minimum": 0 },
        "ascending": { "type": "boolean" },
        "step": { "type": "number" }
    }) {
        Value::Object(m) => m,
        _ => unreachable!(),
    };
    if let Value::Object(extra) = json!({
        "kind": { "type": "string", "enum": ["cell_is", "expression", "data_bar", "color_scale", "list", "whole", "decimal"] },
        "operator": { "type": "string", "enum": ["gt", "lt", "ge", "le", "eq", "ne"] },
        "color": { "type": "string", "description": "Hex RGB color for data_bar e.g. #638EC6" },
        "min_color": { "type": "string" },
        "mid_color": { "type": "string" },
        "max_color": { "type": "string" },
        "style_name": { "type": "string", "description": "Excel table style e.g. TableStyleMedium2" },
        "banded_rows": { "type": "boolean" },
        "totals_row": { "type": "boolean" },
        "title": { "type": "string" },
        "chart_type": { "type": "string", "enum": ["column", "bar", "line", "pie"] },
        "categories_range": { "type": "string" },
        "values_range": { "type": "string" },
        "anchor_cell": { "type": "string" },
        "formula1": { "type": "string", "description": "Validation rule value or list e.g. \"A,B,C\" or 0" },
        "formula2": { "type": "string", "description": "Optional upper bound for whole/decimal validation" },
        "orientation": { "type": "string", "enum": ["portrait", "landscape"] },
        "fit_to_width": { "type": "integer", "minimum": 0 },
        "fit_to_height": { "type": "integer", "minimum": 0 },
        "paper_size": { "type": "integer", "minimum": 1 },
        "text": { "type": "string" },
        "author": { "type": "string" }
    }) {
        action_props.extend(extra);
    }
    json!({
        "type": "function",
        "function": {
            "name": "grid_ir",
            "description": "Execute declarative JSON Grid IR actions on the Rust arunika-grid engine and optionally export directly to an .xlsx file in the workspace. LLM sends only structured JSON IR; no Python scripts needed.",
            "parameters": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Grid instance ID" },
                    "name": { "type": "string", "description": "Optional sheet name when creating" },
                    "row_count": { "type": "integer", "minimum": 1 },
                    "col_count": { "type": "integer", "minimum": 1 },
                    "actions": {
                        "type": "array",
                        "description": "Ordered list of declarative Grid IR actions",
                        "items": {
                            "type": "object",
                            "properties": action_props,
                            "required": ["op"]
                        }
                    },
                    "input_path": { "type": "string", "description": "Optional workspace-relative .xlsx or .csv file path to load before applying actions" },
                    "read_range": { "type": "string", "description": "Optional A1 range to read back after applying IR" },
                    "output_path": { "type": "string", "description": "Optional workspace-relative .xlsx or .csv file path to write directly from the Rust grid engine" },
                    "overwrite": { "type": "boolean", "description": "Set true only to explicitly overwrite an existing .xlsx file; defaults to false (saves a <name>.arunika.xlsx copy instead)" }
                },
                "required": ["id"]
            }
        }
    })
}

fn execute_grid_ir_inner(workspace_dir: &str, arguments: &Value) -> Result<Value, String> {
    let id = arguments
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "[CHECK] `id` is required".to_string())?;

    let actions: Vec<GridIrAction> = match arguments.get("actions") {
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| format!("[CHECK] invalid `actions` IR payload: {e}"))?,
        None => Vec::new(),
    };

    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let mut warn_guard = warnings_store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(in_rel) = arguments
        .get("input_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let target = resolve_isolated_path(workspace_dir, in_rel)
            .map_err(|e| format!("[CHECK] invalid `input_path` `{in_rel}`: {e}"))?;
        let bytes = std::fs::read(&target)
            .map_err(|e| format!("[CHECK] failed reading `{in_rel}`: {e}"))?;
        let (loaded, import_warnings) = if in_rel.to_ascii_lowercase().ends_with(".csv") {
            let text = String::from_utf8_lossy(&bytes);
            let mut e = GridEngine::new(
                arguments
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Sheet1"),
                20,
                8,
            );
            e.model.from_csv(&text);
            (e, Vec::new())
        } else {
            import_xlsx_bytes_with_warnings(&bytes)?
        };
        guard.insert(id.to_string(), loaded);
        warn_guard.insert(id.to_string(), import_warnings);
    }
    let active_warnings = warn_guard.get(id).cloned().unwrap_or_default();

    let eng = guard.entry(id.to_string()).or_insert_with(|| {
        let name = arguments
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Sheet1");
        let rows = arguments
            .get("row_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(20) as u32;
        let cols = arguments
            .get("col_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(8) as u32;
        GridEngine::new(name, rows, cols)
    });

    let summary = apply_ir(eng, &actions)?;
    let read_back = if let Some(range_str) = arguments.get("read_range").and_then(|v| v.as_str()) {
        let range = RangeRef::parse(range_str)
            .ok_or_else(|| format!("[CHECK] invalid `read_range` `{range_str}`"))?;
        let mut rows = Vec::with_capacity(range.height() as usize);
        for r in range.start.row..=range.end.row {
            let mut row = Vec::with_capacity(range.width() as usize);
            for c in range.start.col..=range.end.col {
                row.push(eng.model.display_cell(CellRef::new(r, c)));
            }
            rows.push(row);
        }
        Some(rows)
    } else {
        None
    };

    let overwrite = arguments
        .get("overwrite")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut saved_as_copy = false;
    let mut requested_output_path: Option<String> = None;

    let written_path = if let Some(out_rel) = arguments
        .get("output_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mut target = resolve_isolated_path(workspace_dir, out_rel)
            .map_err(|e| format!("[CHECK] invalid `output_path` `{out_rel}`: {e}"))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if out_rel.to_ascii_lowercase().ends_with(".csv") {
            let csv_str = eng.model.to_csv();
            std::fs::write(&target, csv_str.as_bytes()).map_err(|e| e.to_string())?;
        } else {
            let sheets = eng.all_sheets();
            let has_vba = sheets.iter().any(|s| s.vba_project_bin.is_some());
            if has_vba
                && target
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
            {
                target.set_extension("xlsm");
            }
            if !overwrite && target.exists() {
                requested_output_path = Some(target.to_string_lossy().to_string());
                target = safe_copy_xlsx_path(&target);
                saved_as_copy = true;
            }
            let bytes = export_workbook_xlsx_bytes(&sheets)?;
            std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        }
        Some(target.to_string_lossy().to_string())
    } else {
        None
    };

    let verification = arunika_grid::verify_grid_model(&eng.model);
    let comp_start = std::time::Instant::now();
    let comp = arunika_grid::compress_sheet_for_llm(&eng.model, 12);
    let comp_elapsed = comp_start.elapsed();
    let (compressed_map, compressed_map_note): (Value, Value) = if comp_elapsed.as_secs_f64() > 2.0 {
        (
            Value::Null,
            Value::String(format!(
                "compressed_map skipped: exceeded 2s budget ({:?})",
                comp_elapsed
            )),
        )
    } else if comp.truncated {
        (
            Value::String(comp.to_compact_prompt()),
            Value::String("compressed_map dipangkas karena jumlah sel melebihi anggaran.".to_string()),
        )
    } else {
        (Value::String(comp.to_compact_prompt()), Value::Null)
    };

    Ok(json!({
        "ok": true,
        "id": id,
        "summary": summary,
        "read_range": read_back,
        "output_path": written_path,
        "requested_output_path": requested_output_path,
        "saved_as_copy": saved_as_copy,
        "warnings": active_warnings,
        "verification": verification,
        "compressed_map": compressed_map,
        "compressed_map_note": compressed_map_note,
    }))
}

pub fn execute_grid_ir(workspace_dir: &str, arguments: &Value) -> Value {
    match execute_grid_ir_inner(workspace_dir, arguments) {
        Ok(v) => v,
        Err(err) => json!({ "ok": false, "error": err }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_ir_executes_declarative_json_and_exports_xlsx() {
        let tmp = std::env::temp_dir().join(format!(
            "arunika_grid_ir_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let ws = tmp.to_string_lossy().to_string();

        let req = json!({
            "id": "ir-test-xlsx",
            "name": "Sales",
            "row_count": 5,
            "col_count": 3,
            "actions": [
                { "op": "set_range", "start": "A1", "values": [["Item", "Qty"], ["Tea", "3"]] },
                { "op": "set_cell", "cell": "C1", "value": "Total" },
                { "op": "set_style", "range": "A1:C1", "fill": "#CF6613", "font_color": "#FFFFFF", "bold": true, "align": "center" },
                { "op": "select", "range": "A1:C2" }
            ],
            "read_range": "A1:C2",
            "output_path": "laporan.xlsx"
        });
        let parsed = execute_grid_ir(&ws, &req);
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["summary"]["selection"], "A1:C2");
        assert_eq!(parsed["summary"]["non_empty_cells"], 5);
        assert_eq!(parsed["read_range"][1][1], "3");
        let out_file = tmp.join("laporan.xlsx");
        assert!(out_file.exists());
        assert!(std::fs::read(&out_file).unwrap().starts_with(b"PK"));

        let reimport = execute_grid_ir(
            &ws,
            &json!({
                "id": "ir-test-reimport",
                "input_path": "laporan.xlsx",
                "read_range": "A1:C2"
            }),
        );
        assert_eq!(reimport["ok"], true);
        assert_eq!(reimport["read_range"][1][0], "Tea");
        assert_eq!(reimport["read_range"][1][1], "3");

        let csv_out = execute_grid_ir(
            &ws,
            &json!({
                "id": "ir-test-xlsx",
                "output_path": "laporan.csv"
            }),
        );
        assert_eq!(csv_out["ok"], true);
        let csv_text = std::fs::read_to_string(tmp.join("laporan.csv")).unwrap();
        assert!(csv_text.contains("Item,Qty,Total"));
        assert!(csv_text.contains("Tea,3,"));

        let bad = json!({
            "id": "ir-test-xlsx",
            "actions": [{ "op": "set_cell", "cell": "BAD!", "value": "1" }]
        });
        let err = execute_grid_ir(&ws, &bad);
        assert_eq!(err["ok"], false);
        assert!(err["error"].as_str().unwrap_or("").starts_with("[CHECK]"));

        let chart_req = json!({
            "id": "sales-report",
            "name": "Dashboard",
            "row_count": 20,
            "col_count": 10,
            "actions": [
                {
                    "op": "set_range",
                    "start": "A1",
                    "values": [
                        ["Bulan", "Omzet"],
                        ["Jan", "12000000"],
                        ["Feb", "18500000"],
                        ["Mar", "24000000"]
                    ]
                },
                { "op": "set_style", "range": "B2:B4", "num_fmt": "#,##0" },
                {
                    "op": "add_chart",
                    "title": "Omzet Bulanan",
                    "chart_type": "column",
                    "categories_range": "A2:A4",
                    "values_range": "B2:B4",
                    "anchor_cell": "D1"
                }
            ],
            "read_range": "A1:B4",
            "output_path": "laporan_grafik.xlsx"
        });
        let chart_res = execute_grid_ir(&ws, &chart_req);
        println!("GRID_IR_CHART_RESULT={}", serde_json::to_string_pretty(&chart_res).unwrap());
        assert_eq!(chart_res["ok"], true);
        let chart_bytes = std::fs::read(tmp.join("laporan_grafik.xlsx")).unwrap();
        assert!(chart_bytes.starts_with(b"PK"));
        assert!(chart_bytes
            .windows(b"xl/charts/chart1.xml".len())
            .any(|w| w == b"xl/charts/chart1.xml"));
        assert!(chart_bytes
            .windows(b"xl/drawings/drawing1.xml".len())
            .any(|w| w == b"xl/drawings/drawing1.xml"));
        println!("XLSX_SIZE_BYTES={}", chart_bytes.len());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn grid_ir_blocks_silent_overwrite_and_surfaces_import_warnings() {
        let tmp = std::env::temp_dir().join(format!(
            "arunika_grid_safety_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let ws = tmp.to_string_lossy().to_string();

        let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../arunika-grid/tests/fixtures/generated/array_formula.xlsx");
        let orig_bytes = std::fs::read(&fixture_path).unwrap();
        std::fs::write(tmp.join("original.xlsx"), &orig_bytes).unwrap();

        let safe_save = execute_grid_ir(
            &ws,
            &json!({
                "id": "safety-edit",
                "input_path": "original.xlsx",
                "actions": [{ "op": "set_cell", "cell": "B2", "value": "999" }],
                "output_path": "original.xlsx"
            }),
        );
        assert_eq!(safe_save["ok"], true);
        assert_eq!(safe_save["saved_as_copy"], true);
        assert!(safe_save["warnings"].is_array());
        assert!(tmp.join("original.arunika.xlsx").exists());
        assert_eq!(std::fs::read(tmp.join("original.xlsx")).unwrap(), orig_bytes);

        let overwrite_save = execute_grid_ir(
            &ws,
            &json!({
                "id": "safety-edit",
                "output_path": "original.xlsx",
                "overwrite": true
            }),
        );
        assert_eq!(overwrite_save["ok"], true);
        assert_eq!(overwrite_save["saved_as_copy"], false);
        assert_eq!(overwrite_save["verification"]["verdict"], "Yes");
        assert!(overwrite_save["compressed_map"].as_str().is_some_and(|s| s.contains("Sheet:")));
        assert_ne!(std::fs::read(tmp.join("original.xlsx")).unwrap(), orig_bytes);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
