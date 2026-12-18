use arunika_grid::{CellRef, GridEngine, GridValue, RangeRef};
use axum::extract::Path;
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static GRIDS: OnceLock<Mutex<HashMap<String, GridEngine>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<String, GridEngine>> {
    GRIDS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Deserialize)]
pub struct CreateGridReq {
    pub id: String,
    pub name: Option<String>,
    pub row_count: Option<u32>,
    pub col_count: Option<u32>,
}

#[derive(Deserialize)]
pub struct SetCellReq {
    pub row: u32,
    pub col: u32,
    pub value: String,
}

#[derive(Deserialize)]
pub struct SetRangeReq {
    pub start_row: u32,
    pub start_col: u32,
    pub values: Vec<Vec<String>>,
}

#[derive(Deserialize)]
pub struct StructureOpReq {
    pub op: String,
    pub index: Option<u32>,
    pub size: Option<f32>,
}

#[derive(Serialize)]
pub struct GridCellSnapshot {
    pub row: u32,
    pub col: u32,
    pub value: String,
}

#[derive(Serialize)]
pub struct GridSnapshot {
    pub id: String,
    pub name: String,
    pub row_count: u32,
    pub col_count: u32,
    pub selection: String,
    pub cells: Vec<GridCellSnapshot>,
}

fn snapshot_engine(id: &str, eng: &GridEngine) -> GridSnapshot {
    let cells = eng
        .model
        .cells
        .iter()
        .map(|(c, v)| GridCellSnapshot {
            row: c.row,
            col: c.col,
            value: v.as_display_string(),
        })
        .collect();
    GridSnapshot {
        id: id.to_string(),
        name: eng.model.name.clone(),
        row_count: eng.model.row_count,
        col_count: eng.model.col_count,
        selection: eng.selection.a1(),
        cells,
    }
}

async fn handle_create(Json(req): Json<CreateGridReq>) -> (StatusCode, Json<GridSnapshot>) {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = GridEngine::new(
        req.name.unwrap_or_else(|| "Sheet1".to_string()),
        req.row_count.unwrap_or(20),
        req.col_count.unwrap_or(8),
    );
    let snap = snapshot_engine(&req.id, &eng);
    guard.insert(req.id, eng);
    (StatusCode::OK, Json(snap))
}

async fn handle_get(Path(id): Path<String>) -> Result<Json<GridSnapshot>, StatusCode> {
    let guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = guard.get(&id).ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(snapshot_engine(&id, eng)))
}

async fn handle_remove(Path(id): Path<String>) -> StatusCode {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    if guard.remove(&id).is_some() {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn handle_set_cell(
    Path(id): Path<String>,
    Json(req): Json<SetCellReq>,
) -> Result<Json<GridSnapshot>, StatusCode> {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = guard.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    eng.set_cell(CellRef::new(req.row, req.col), GridValue::from_input(&req.value));
    Ok(Json(snapshot_engine(&id, eng)))
}

async fn handle_set_range(
    Path(id): Path<String>,
    Json(req): Json<SetRangeReq>,
) -> Result<Json<GridSnapshot>, StatusCode> {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = guard.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    let vals: Vec<Vec<GridValue>> = req
        .values
        .iter()
        .map(|row| row.iter().map(|v| GridValue::from_input(v)).collect())
        .collect();
    eng.set_range(CellRef::new(req.start_row, req.start_col), &vals);
    Ok(Json(snapshot_engine(&id, eng)))
}

async fn handle_structure(
    Path(id): Path<String>,
    Json(req): Json<StructureOpReq>,
) -> Result<Json<GridSnapshot>, StatusCode> {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = guard.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    match req.op.as_str() {
        "add_row" => eng.add_row(req.index),
        "remove_row" => {
            if let Some(idx) = req.index {
                eng.remove_row(idx);
            }
        }
        "add_col" => eng.add_column(req.index),
        "remove_col" => {
            if let Some(idx) = req.index {
                eng.remove_column(idx);
            }
        }
        "resize_row" => {
            if let (Some(idx), Some(size)) = (req.index, req.size) {
                eng.resize_row(idx, size);
            }
        }
        "resize_col" => {
            if let (Some(idx), Some(size)) = (req.index, req.size) {
                eng.resize_column(idx, size);
            }
        }
        _ => return Err(StatusCode::BAD_REQUEST),
    }
    Ok(Json(snapshot_engine(&id, eng)))
}

async fn handle_undo(Path(id): Path<String>) -> Result<Json<GridSnapshot>, StatusCode> {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = guard.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    eng.undo();
    Ok(Json(snapshot_engine(&id, eng)))
}

async fn handle_redo(Path(id): Path<String>) -> Result<Json<GridSnapshot>, StatusCode> {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = guard.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    eng.redo();
    Ok(Json(snapshot_engine(&id, eng)))
}

pub fn router() -> Router {
    Router::new()
        .route("/api/grid/create", post(handle_create))
        .route("/api/grid/:id", get(handle_get).delete(handle_remove))
        .route("/api/grid/:id/cell", post(handle_set_cell))
        .route("/api/grid/:id/range", post(handle_set_range))
        .route("/api/grid/:id/structure", post(handle_structure))
        .route("/api/grid/:id/undo", post(handle_undo))
        .route("/api/grid/:id/redo", post(handle_redo))
        .route("/api/grid/:id/remove", delete(handle_remove))
}

pub fn read_range_strings(id: &str, range_a1: &str) -> Option<Vec<Vec<String>>> {
    let range = RangeRef::parse(range_a1)?;
    let guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    let eng = guard.get(id)?;
    Some(
        eng.get_range(range)
            .into_iter()
            .map(|row| row.into_iter().map(|v| v.as_display_string()).collect())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_registry_creates_updates_and_reads_range() {
        let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
        let mut eng = GridEngine::new("Test", 4, 3);
        eng.set_cell(CellRef::new(1, 1), GridValue::from_input("99"));
        guard.insert("test-grid-1".to_string(), eng);
        drop(guard);

        let vals = read_range_strings("test-grid-1", "B2:B2").unwrap();
        assert_eq!(vals, vec![vec!["99".to_string()]]);

        let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
        guard.remove("test-grid-1");
    }
}
