use crate::addr::{CellRef, RangeRef};
use crate::engine::GridEngine;
use crate::style::{normalize_hex_rgb, BorderStyle, CellStyle, TextAlign};
use crate::value::GridValue;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GridIrAction {
    SetCell { cell: String, value: String },
    SetRange { start: String, values: Vec<Vec<String>> },
    AddRow { at: Option<u32> },
    RemoveRow { index: u32 },
    AddColumn { at: Option<u32> },
    RemoveColumn { index: u32 },
    ResizeRow { index: u32, height: f32 },
    ResizeColumn { index: u32, width: f32 },
    SetStyle {
        range: String,
        fill: Option<String>,
        font_color: Option<String>,
        bold: Option<bool>,
        italic: Option<bool>,
        align: Option<TextAlign>,
        border: Option<BorderStyle>,
        border_color: Option<String>,
        num_fmt: Option<String>,
    },
    MergeCells { range: String },
    UnmergeCells { range: String },
    FreezePanes { cell: Option<String> },
    AddSheet {
        name: String,
        row_count: Option<u32>,
        col_count: Option<u32>,
    },
    SwitchSheet { name: String },
    SortRange {
        range: String,
        key_col: u32,
        ascending: Option<bool>,
    },
    FillSeries {
        range: String,
        start: f64,
        step: Option<f64>,
    },
    Select { range: String },
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridIrSummary {
    pub name: String,
    pub row_count: u32,
    pub col_count: u32,
    pub selection: String,
    pub non_empty_cells: usize,
    pub applied_actions: usize,
}

pub fn apply_ir(engine: &mut GridEngine, actions: &[GridIrAction]) -> Result<GridIrSummary, String> {
    for (idx, action) in actions.iter().enumerate() {
        match action {
            GridIrAction::SetCell { cell, value } => {
                let addr = CellRef::parse(cell)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid cell ref `{cell}`"))?;
                engine.set_cell(addr, GridValue::from_input(value));
            }
            GridIrAction::SetRange { start, values } => {
                let addr = CellRef::parse(start)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid start ref `{start}`"))?;
                let parsed: Vec<Vec<GridValue>> = values
                    .iter()
                    .map(|row| row.iter().map(|v| GridValue::from_input(v)).collect())
                    .collect();
                engine.set_range(addr, &parsed);
            }
            GridIrAction::AddRow { at } => {
                engine.add_row(*at);
            }
            GridIrAction::RemoveRow { index } => {
                if !engine.remove_row(*index) {
                    return Err(format!(
                        "[CHECK] action[{idx}] cannot remove row {index} (row_count={})",
                        engine.model.row_count
                    ));
                }
            }
            GridIrAction::AddColumn { at } => {
                engine.add_column(*at);
            }
            GridIrAction::RemoveColumn { index } => {
                if !engine.remove_column(*index) {
                    return Err(format!(
                        "[CHECK] action[{idx}] cannot remove column {index} (col_count={})",
                        engine.model.col_count
                    ));
                }
            }
            GridIrAction::ResizeRow { index, height } => {
                if *index >= engine.model.row_count || !height.is_finite() || *height <= 0.0 {
                    return Err(format!(
                        "[CHECK] action[{idx}] invalid resize_row index={index} height={height}"
                    ));
                }
                engine.resize_row(*index, *height);
            }
            GridIrAction::ResizeColumn { index, width } => {
                if *index >= engine.model.col_count || !width.is_finite() || *width <= 0.0 {
                    return Err(format!(
                        "[CHECK] action[{idx}] invalid resize_column index={index} width={width}"
                    ));
                }
                engine.resize_column(*index, *width);
            }
            GridIrAction::SetStyle {
                range,
                fill,
                font_color,
                bold,
                italic,
                align,
                border,
                border_color,
                num_fmt,
            } => {
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid range ref `{range}`"))?;
                let fill_hex = match fill {
                    Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                        format!("[CHECK] action[{idx}] invalid hex fill `{raw}` (use #RRGGBB)")
                    })?),
                    None => None,
                };
                let font_color_hex = match font_color {
                    Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                        format!(
                            "[CHECK] action[{idx}] invalid hex font_color `{raw}` (use #RRGGBB)"
                        )
                    })?),
                    None => None,
                };
                let border_color_hex = match border_color {
                    Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                        format!(
                            "[CHECK] action[{idx}] invalid hex border_color `{raw}` (use #RRGGBB)"
                        )
                    })?),
                    None => None,
                };
                engine.model.set_style(
                    r,
                    CellStyle {
                        fill_hex,
                        font_color_hex,
                        bold: bold.unwrap_or(false),
                        italic: italic.unwrap_or(false),
                        align: *align,
                        border: *border,
                        border_color_hex,
                        num_fmt: num_fmt.clone(),
                    },
                );
            }
            GridIrAction::MergeCells { range } => {
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid merge range `{range}`"))?;
                engine.model.merge_cells(r);
            }
            GridIrAction::UnmergeCells { range } => {
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid unmerge range `{range}`"))?;
                engine.model.unmerge_cells(r);
            }
            GridIrAction::FreezePanes { cell } => {
                let parsed = match cell {
                    Some(c) => Some(CellRef::parse(c).ok_or_else(|| {
                        format!("[CHECK] action[{idx}] invalid freeze_panes cell `{c}`")
                    })?),
                    None => None,
                };
                engine.model.set_freeze_panes(parsed);
            }
            GridIrAction::AddSheet {
                name,
                row_count,
                col_count,
            } => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] sheet name cannot be empty"));
                }
                engine.add_sheet(
                    trimmed,
                    row_count.unwrap_or(engine.model.row_count),
                    col_count.unwrap_or(engine.model.col_count),
                );
            }
            GridIrAction::SwitchSheet { name } => {
                engine.switch_sheet(name.trim())?;
            }
            GridIrAction::SortRange {
                range,
                key_col,
                ascending,
            } => {
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid sort range `{range}`"))?;
                if *key_col < r.start.col || *key_col > r.end.col {
                    return Err(format!(
                        "[CHECK] action[{idx}] key_col {key_col} outside range `{range}`"
                    ));
                }
                engine.model.sort_range(r, *key_col, ascending.unwrap_or(true));
            }
            GridIrAction::FillSeries { range, start, step } => {
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid fill range `{range}`"))?;
                engine.model.fill_series(r, *start, step.unwrap_or(1.0));
            }
            GridIrAction::Select { range } => {
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid range ref `{range}`"))?;
                engine.select_range(r);
            }
            GridIrAction::Undo => {
                engine.undo();
            }
            GridIrAction::Redo => {
                engine.redo();
            }
        }
    }

        engine.model.recalculate();

        Ok(GridIrSummary {
        name: engine.model.name.clone(),
        row_count: engine.model.row_count,
        col_count: engine.model.col_count,
        selection: engine.selection.a1(),
        non_empty_cells: engine.model.cells.len(),
        applied_actions: actions.len(),
    })
}
