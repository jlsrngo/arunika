pub mod grid;

use arunika_contracts::paths::contains_path;
use axum::{
    body::Body,
    extract::State,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use base64::Engine as _;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type WorkspaceRootResolver = Arc<dyn Fn() -> Option<String> + Send + Sync>;

#[derive(Clone)]
struct DocRoutesState {
    workspace_root: WorkspaceRootResolver,
}

pub fn router(workspace_root: WorkspaceRootResolver) -> Router {
    let state = DocRoutesState { workspace_root };
    let doc_router = Router::new()
        .route("/api/desktop/parse-excel", post(handle_parse_excel))
        .route("/api/desktop/parse-word", post(handle_parse_word))
        .route("/api/desktop/parse-deck", post(handle_parse_deck))
        .route("/api/desktop/export-deck-pdf", post(handle_export_deck_pdf))
        .route("/api/desktop/parse-ppt", post(handle_parse_ppt))
        .route("/api/desktop/parse-pdf", post(handle_parse_pdf))
        .with_state(state);

    Router::new().merge(doc_router).merge(grid::router())
}

fn check_allowed_path(
    workspace_root: &WorkspaceRootResolver,
    target: &Path,
) -> Result<PathBuf, String> {
    if let Some(root) = (workspace_root)() {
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

fn requested_path(body: &Value) -> &str {
    body.get("filePath")
        .or_else(|| body.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
}

async fn handle_parse_ppt(
    State(state): State<DocRoutesState>,
    Json(body): Json<Value>,
) -> Response {
    let path = match check_allowed_path(&state.workspace_root, Path::new(requested_path(&body))) {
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

async fn handle_parse_pdf(
    State(state): State<DocRoutesState>,
    Json(body): Json<Value>,
) -> Response {
    let path = match check_allowed_path(&state.workspace_root, Path::new(requested_path(&body))) {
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

async fn handle_parse_word(
    State(state): State<DocRoutesState>,
    Json(body): Json<Value>,
) -> Response {
    let path = match check_allowed_path(&state.workspace_root, Path::new(requested_path(&body))) {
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
                                (
                                    k.clone(),
                                    json!(base64::engine::general_purpose::STANDARD.encode(v)),
                                )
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

async fn handle_parse_deck(
    State(state): State<DocRoutesState>,
    Json(body): Json<Value>,
) -> Response {
    let path = match check_allowed_path(&state.workspace_root, Path::new(requested_path(&body))) {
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
                        (
                            k.clone(),
                            json!(base64::engine::general_purpose::STANDARD.encode(v)),
                        )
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

async fn handle_export_deck_pdf(
    State(state): State<DocRoutesState>,
    Json(body): Json<Value>,
) -> Response {
    let path = match check_allowed_path(&state.workspace_root, Path::new(requested_path(&body))) {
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
    if let Some(range) = body
        .get("slidesRange")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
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
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/pdf".to_string()),
                    (
                        header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"{safe_name}.pdf\""),
                    ),
                ],
                Body::from(pdf_bytes),
            )
                .into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    }
}

pub fn serialize_grid_model_sheet(sheet: &arunika_grid::GridModel) -> Value {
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

    let row_heights: Vec<f32> = (0..row_count).map(|r| sheet.row_height(r as u32)).collect();
    let col_widths: Vec<f32> = (0..col_count).map(|c| sheet.col_width(c as u32)).collect();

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

async fn handle_parse_excel(
    State(state): State<DocRoutesState>,
    Json(body): Json<Value>,
) -> Response {
    let path = match check_allowed_path(&state.workspace_root, Path::new(requested_path(&body))) {
        Ok(p) => p,
        Err(e) => return Json(json!({ "error": e })).into_response(),
    };
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "xlsx" || ext == "xlsm" {
        if let Ok(eng) = std::fs::read(&path).and_then(|bytes| {
            arunika_grid::import_xlsx_bytes(&bytes)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        }) {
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
                    let row_count =
                        sh.get("rowCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let col_count =
                        sh.get("colCount").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let mut grid =
                        vec![vec![String::new(); col_count.max(1)]; row_count.min(500)];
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_routes_path_guard_and_grid_serializer_work() {
        let root = std::env::temp_dir().to_string_lossy().to_string();
        let resolver: WorkspaceRootResolver = Arc::new(move || Some(root.clone()));
        let inside = check_allowed_path(&resolver, Path::new("report.xlsx"));
        assert!(inside.is_ok());

        let outside_path = if cfg!(windows) {
            Path::new("C:\\Windows\\System32\\cmd.exe")
        } else {
            Path::new("/etc/passwd")
        };
        let outside = check_allowed_path(&resolver, outside_path);
        assert!(outside.is_err());

        let mut model = arunika_grid::GridModel::new("Sheet1", 2, 2);
        model.set_cell(
            arunika_grid::CellRef::new(0, 0),
            arunika_grid::GridValue::from_input("Revenue"),
        );
        let rich = serialize_grid_model_sheet(&model);
        assert_eq!(rich["name"], "Sheet1");
        assert_eq!(rich["rows"][0][0], "Revenue");
    }
}
