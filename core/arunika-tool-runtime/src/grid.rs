use arunika_grid::{apply_ir, GridEngine, GridIrAction, RangeRef};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static TOOL_GRIDS: OnceLock<Mutex<HashMap<String, GridEngine>>> = OnceLock::new();

fn store() -> &'static Mutex<HashMap<String, GridEngine>> {
    TOOL_GRIDS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn grid_ir_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "grid_ir",
            "description": "Execute declarative JSON Grid IR actions on the Rust arunika-grid engine. LLM sends only structured JSON IR actions; the engine handles all cell storage, selection, sizing, and undo/redo.",
            "parameters": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Grid instance ID" },
                    "name": { "type": "string", "description": "Optional sheet name when creating" },
                    "row_count": { "type": "integer", "minimum": 1 },
                    "col_count": { "type": "integer", "minimum": 1 },
                    "actions": {
                        "type": "array",
                        "description": "Ordered list of declarative Grid IR actions (set_cell, set_range, add_row, remove_row, add_column, remove_column, resize_row, resize_column, select, undo, redo)",
                        "items": {
                            "type": "object",
                            "properties": {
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
                                        "select",
                                        "undo",
                                        "redo"
                                    ]
                                },
                                "cell": { "type": "string" },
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
                                "range": { "type": "string" }
                            },
                            "required": ["op"]
                        }
                    },
                    "read_range": { "type": "string", "description": "Optional A1 range to read back after applying IR" }
                },
                "required": ["id"]
            }
        }
    })
}

fn execute_grid_ir_inner(arguments: &Value) -> Result<Value, String> {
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
        let rows: Vec<Vec<String>> = eng
            .get_range(range)
            .into_iter()
            .map(|r| r.into_iter().map(|c| c.as_display_string()).collect())
            .collect();
        Some(rows)
    } else {
        None
    };

    Ok(json!({
        "ok": true,
        "id": id,
        "summary": summary,
        "read_range": read_back,
    }))
}

pub fn execute_grid_ir(arguments: &Value) -> Value {
    match execute_grid_ir_inner(arguments) {
        Ok(v) => v,
        Err(err) => json!({ "ok": false, "error": err }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_ir_executes_declarative_json_and_reads_range() {
        let req = json!({
            "id": "ir-test-1",
            "name": "Sales",
            "row_count": 5,
            "col_count": 3,
            "actions": [
                { "op": "set_range", "start": "A1", "values": [["Item", "Qty"], ["Tea", "3"]] },
                { "op": "set_cell", "cell": "C1", "value": "Total" },
                { "op": "select", "range": "A1:C2" }
            ],
            "read_range": "A1:C2"
        });
        let parsed = execute_grid_ir(&req);
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["summary"]["selection"], "A1:C2");
        assert_eq!(parsed["summary"]["non_empty_cells"], 5);
        assert_eq!(parsed["read_range"][1][1], "3");

        let bad = json!({
            "id": "ir-test-1",
            "actions": [{ "op": "set_cell", "cell": "BAD!", "value": "1" }]
        });
        let err = execute_grid_ir(&bad);
        assert_eq!(err["ok"], false);
        assert!(err["error"].as_str().unwrap_or("").starts_with("[CHECK]"));
    }
}
