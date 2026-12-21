use crate::addr::{CellRef, RangeRef};
use crate::engine::GridEngine;
use crate::model::{
    CellComment, ChartType, DataValidation, DataValidationKind, GridChart, GridTable,
    PageOrientation, PageSetup,
};
use crate::style::{
    normalize_hex_rgb, BorderStyle, CellStyle, CondFormat, CondFormatRule, CondOperator, TextAlign,
};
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
        #[serde(default)]
        underline: Option<bool>,
        #[serde(default)]
        font_family: Option<String>,
        #[serde(default)]
        font_size: Option<u16>,
        #[serde(default)]
        wrap_text: Option<bool>,
        #[serde(default)]
        indent: Option<u8>,
        align: Option<TextAlign>,
        border: Option<BorderStyle>,
        border_color: Option<String>,
        num_fmt: Option<String>,
    },
    SetCondFormat {
        range: String,
        kind: String,
        operator: Option<CondOperator>,
        value: Option<String>,
        fill: Option<String>,
        font_color: Option<String>,
        bold: Option<bool>,
        color: Option<String>,
        min_color: Option<String>,
        mid_color: Option<String>,
        max_color: Option<String>,
    },
    MergeCells { range: String },
    UnmergeCells { range: String },
    SetAutofilter { range: Option<String> },
    AddTable {
        name: String,
        range: String,
        style_name: Option<String>,
        banded_rows: Option<bool>,
        totals_row: Option<bool>,
    },
    AddChart {
        title: String,
        chart_type: ChartType,
        categories_range: String,
        values_range: String,
        anchor_cell: Option<String>,
    },
    SetValidation {
        range: String,
        kind: DataValidationKind,
        formula1: String,
        formula2: Option<String>,
    },
    DefineName {
        name: String,
        range: String,
    },
    SetPageSetup {
        orientation: PageOrientation,
        fit_to_width: Option<u32>,
        fit_to_height: Option<u32>,
        paper_size: Option<u32>,
    },
    SetComment {
        cell: String,
        text: String,
        author: Option<String>,
    },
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
                underline,
                font_family,
                font_size,
                wrap_text,
                indent,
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
                        underline: underline.unwrap_or(false),
                        font_family: font_family.clone(),
                        font_size: *font_size,
                        wrap_text: wrap_text.unwrap_or(false),
                        indent: indent.unwrap_or(0),
                        align: *align,
                        border: *border,
                        border_color_hex,
                        num_fmt: num_fmt.clone(),
                        ..Default::default()
                    },
                );
            }
            GridIrAction::SetCondFormat {
                range,
                kind,
                operator,
                value,
                fill,
                font_color,
                bold,
                color,
                min_color,
                mid_color,
                max_color,
            } => {
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid range ref `{range}`"))?;
                let rule = match kind.trim().to_ascii_lowercase().as_str() {
                    "cell_is" => {
                        let op = operator.ok_or_else(|| {
                            format!("[CHECK] action[{idx}] `operator` required for cell_is")
                        })?;
                        let formula = value
                            .as_ref()
                            .map(|v| v.trim().to_string())
                            .filter(|v| !v.is_empty())
                            .ok_or_else(|| {
                                format!("[CHECK] action[{idx}] `value` required for cell_is")
                            })?;
                        let fill_hex = match fill {
                            Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                                format!("[CHECK] action[{idx}] invalid hex fill `{raw}`")
                            })?),
                            None => None,
                        };
                        let font_color_hex = match font_color {
                            Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                                format!("[CHECK] action[{idx}] invalid hex font_color `{raw}`")
                            })?),
                            None => None,
                        };
                        CondFormatRule::CellIs {
                            operator: op,
                            formula,
                            fill_hex,
                            font_color_hex,
                            bold: bold.unwrap_or(false),
                        }
                    }
                    "expression" => {
                        let formula = value
                            .as_deref()
                            .map(str::trim)
                            .map(|v| v.strip_prefix('=').unwrap_or(v).trim().to_string())
                            .filter(|v| !v.is_empty())
                            .ok_or_else(|| {
                                format!("[CHECK] action[{idx}] `value` formula required for expression")
                            })?;
                        let fill_hex = match fill {
                            Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                                format!("[CHECK] action[{idx}] invalid hex fill `{raw}`")
                            })?),
                            None => None,
                        };
                        let font_color_hex = match font_color {
                            Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                                format!("[CHECK] action[{idx}] invalid hex font_color `{raw}`")
                            })?),
                            None => None,
                        };
                        CondFormatRule::Expression {
                            formula,
                            fill_hex,
                            font_color_hex,
                            bold: bold.unwrap_or(false),
                        }
                    }
                    "data_bar" => {
                        let raw = color.as_deref().unwrap_or("#638EC6");
                        let color_hex = normalize_hex_rgb(raw).ok_or_else(|| {
                            format!("[CHECK] action[{idx}] invalid hex color `{raw}`")
                        })?;
                        CondFormatRule::DataBar { color_hex }
                    }
                    "color_scale" => {
                        let min_raw = min_color.as_deref().unwrap_or("#F8696B");
                        let max_raw = max_color.as_deref().unwrap_or("#63BE7B");
                        let min_hex = normalize_hex_rgb(min_raw).ok_or_else(|| {
                            format!("[CHECK] action[{idx}] invalid hex min_color `{min_raw}`")
                        })?;
                        let max_hex = normalize_hex_rgb(max_raw).ok_or_else(|| {
                            format!("[CHECK] action[{idx}] invalid hex max_color `{max_raw}`")
                        })?;
                        let mid_hex = match mid_color {
                            Some(raw) => Some(normalize_hex_rgb(raw).ok_or_else(|| {
                                format!("[CHECK] action[{idx}] invalid hex mid_color `{raw}`")
                            })?),
                            None => None,
                        };
                        CondFormatRule::ColorScale {
                            min_hex,
                            mid_hex,
                            max_hex,
                        }
                    }
                    other => {
                        return Err(format!(
                            "[CHECK] action[{idx}] unsupported cond_format kind `{other}` (use cell_is, expression, data_bar, color_scale)"
                        ));
                    }
                };
                engine.model.add_cond_format(CondFormat { range: r, rule });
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
            GridIrAction::SetAutofilter { range } => {
                let parsed = match range {
                    Some(r) => Some(RangeRef::parse(r).ok_or_else(|| {
                        format!("[CHECK] action[{idx}] invalid autofilter range `{r}`")
                    })?),
                    None => None,
                };
                engine.model.set_auto_filter(parsed);
            }
            GridIrAction::AddTable {
                name,
                range,
                style_name,
                banded_rows,
                totals_row,
            } => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] table name cannot be empty"));
                }
                let r = RangeRef::parse(range)
                    .ok_or_else(|| format!("[CHECK] action[{idx}] invalid table range `{range}`"))?;
                engine.model.add_table(GridTable {
                    name: trimmed.to_string(),
                    range: r,
                    style_name: style_name
                        .as_deref()
                        .unwrap_or("TableStyleMedium2")
                        .to_string(),
                    banded_rows: banded_rows.unwrap_or(true),
                    totals_row: totals_row.unwrap_or(false),
                });
            }
            GridIrAction::AddChart {
                title,
                chart_type,
                categories_range,
                values_range,
                anchor_cell,
            } => {
                let cat = RangeRef::parse(categories_range).ok_or_else(|| {
                    format!("[CHECK] action[{idx}] invalid categories_range `{categories_range}`")
                })?;
                let val = RangeRef::parse(values_range).ok_or_else(|| {
                    format!("[CHECK] action[{idx}] invalid values_range `{values_range}`")
                })?;
                let anchor = match anchor_cell {
                    Some(c) => CellRef::parse(c).ok_or_else(|| {
                        format!("[CHECK] action[{idx}] invalid anchor_cell `{c}`")
                    })?,
                    None => CellRef::new(0, 5),
                };
                engine.model.add_chart(GridChart {
                    title: title.trim().to_string(),
                    chart_type: *chart_type,
                    categories_range: cat,
                    values_range: val,
                    anchor_cell: anchor,
                });
            }
            GridIrAction::SetValidation {
                range,
                kind,
                formula1,
                formula2,
            } => {
                let r = RangeRef::parse(range).ok_or_else(|| {
                    format!("[CHECK] action[{idx}] invalid validation range `{range}`")
                })?;
                if formula1.trim().is_empty() {
                    return Err(format!(
                        "[CHECK] action[{idx}] `formula1` cannot be empty for set_validation"
                    ));
                }
                engine.model.add_validation(DataValidation {
                    range: r,
                    kind: *kind,
                    formula1: formula1.trim().to_string(),
                    formula2: formula2.as_ref().map(|s| s.trim().to_string()),
                });
            }
            GridIrAction::DefineName { name, range } => {
                let trimmed = name.trim();
                if trimmed.is_empty() || CellRef::parse(trimmed).is_some() {
                    return Err(format!(
                        "[CHECK] action[{idx}] invalid defined name `{name}`"
                    ));
                }
                let r = RangeRef::parse(range).ok_or_else(|| {
                    format!("[CHECK] action[{idx}] invalid range `{range}` for define_name")
                })?;
                engine.model.define_name(trimmed, r);
            }
            GridIrAction::SetPageSetup {
                orientation,
                fit_to_width,
                fit_to_height,
                paper_size,
            } => {
                engine.model.set_page_setup(PageSetup {
                    orientation: *orientation,
                    fit_to_width: *fit_to_width,
                    fit_to_height: *fit_to_height,
                    paper_size: *paper_size,
                });
            }
            GridIrAction::SetComment { cell, text, author } => {
                let c = CellRef::parse(cell).ok_or_else(|| {
                    format!("[CHECK] action[{idx}] invalid comment cell `{cell}`")
                })?;
                if text.trim().is_empty() {
                    return Err(format!(
                        "[CHECK] action[{idx}] comment text cannot be empty"
                    ));
                }
                engine.model.set_comment(
                    c,
                    CellComment {
                        author: author
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Arunika")
                            .to_string(),
                        text: text.trim().to_string(),
                    },
                );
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

        engine.recalc_workbook();

        Ok(GridIrSummary {
        name: engine.model.name.clone(),
        row_count: engine.model.row_count,
        col_count: engine.model.col_count,
        selection: engine.selection.a1(),
        non_empty_cells: engine.model.cells.len(),
        applied_actions: actions.len(),
    })
}
