use crate::addr::{CellRef, RangeRef};
use crate::model::{GridConfig, GridModel};
use crate::selection::Selection;
use crate::value::GridValue;
use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

const MAX_UNDO_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisibleWindow {
    pub start_row: u32,
    pub end_row: u32,
    pub start_col: u32,
    pub end_col: u32,
}

#[derive(Clone, Debug)]
enum UndoEntry {
    Full(Box<GridModel>),
    Cell {
        addr: CellRef,
        value: GridValue,
        formula: Option<String>,
        row_count: u32,
        col_count: u32,
    },
}

#[derive(Clone, Debug)]
pub struct GridEngine {
    pub model: GridModel,
    pub selection: Selection,
    pub active_sheet: usize,
    inactive_sheets: BTreeMap<usize, GridModel>,
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
}

impl GridEngine {
    pub fn new(name: impl Into<String>, row_count: u32, col_count: u32) -> Self {
        Self {
            model: GridModel::new(name, row_count, col_count),
            selection: Selection::default(),
            active_sheet: 0,
            inactive_sheets: BTreeMap::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn sheet_count(&self) -> usize {
        self.inactive_sheets.len() + 1
    }

    pub fn all_sheets(&self) -> Vec<&GridModel> {
        let count = self.sheet_count();
        let mut out = Vec::with_capacity(count);
        for idx in 0..count {
            if idx == self.active_sheet {
                out.push(&self.model);
            } else if let Some(s) = self.inactive_sheets.get(&idx) {
                out.push(s);
            }
        }
        out
    }

    pub fn add_sheet(&mut self, name: &str, row_count: u32, col_count: u32) -> usize {
        let new_idx = self.sheet_count();
        let prev = std::mem::replace(&mut self.model, GridModel::new(name, row_count, col_count));
        self.inactive_sheets.insert(self.active_sheet, prev);
        self.active_sheet = new_idx;
        self.selection = Selection::default();
        self.undo_stack.clear();
        self.redo_stack.clear();
        new_idx
    }

    pub fn switch_sheet(&mut self, name: &str) -> Result<usize, String> {
        if self.model.name.eq_ignore_ascii_case(name) {
            return Ok(self.active_sheet);
        }
        let target_idx = self
            .inactive_sheets
            .iter()
            .find(|(_, s)| s.name.eq_ignore_ascii_case(name))
            .map(|(&idx, _)| idx)
            .ok_or_else(|| format!("[CHECK] sheet `{name}` not found"))?;
        let next_model = self
            .inactive_sheets
            .remove(&target_idx)
            .ok_or_else(|| format!("[CHECK] sheet `{name}` missing"))?;
        let prev_model = std::mem::replace(&mut self.model, next_model);
        self.inactive_sheets.insert(self.active_sheet, prev_model);
        self.active_sheet = target_idx;
        self.selection = Selection::default();
        self.undo_stack.clear();
        self.redo_stack.clear();
        Ok(target_idx)
    }

    pub fn recalc_workbook(&mut self) {
        let mut updates = Vec::new();
        let mut active_cycles = Vec::new();
        {
            let sheets_refs: Vec<&GridModel> = self.all_sheets();
            let (order, cycles) = crate::calc::topo_sort_workbook(&sheets_refs);
            if order.is_empty() && cycles.is_empty() {
                return;
            }
            let active_idx = self.active_sheet;
            let mut cache: std::collections::HashMap<(String, CellRef), Result<GridValue, String>> =
                std::collections::HashMap::with_capacity(order.len() + cycles.len());
            for (si, addr) in cycles {
                let key = (sheets_refs[si].name.to_ascii_lowercase(), addr);
                cache.insert(key, Err("#CIRC!".to_string()));
                if si == active_idx {
                    active_cycles.push(addr);
                }
            }
            for (si, addr) in order {
                let target = sheets_refs[si];
                if let Some(expr) = target.formulas.get(&addr) {
                    let val = crate::calc::eval_formula_array_with_cache(
                        target,
                        &sheets_refs,
                        expr,
                        &mut cache,
                    );
                    let scalar_res = match &val {
                        Ok((vals, _, _)) => Ok(vals.first().cloned().unwrap_or(GridValue::Empty)),
                        Err(e) => Err(e.clone()),
                    };
                    cache.insert((target.name.to_ascii_lowercase(), addr), scalar_res);
                    if si == active_idx {
                        updates.push((addr, val));
                    }
                }
            }
        }
        for (addr, val) in updates {
            self.model.apply_eval_result(addr, val);
        }
        for addr in active_cycles {
            self.model.apply_eval_result(addr, Err("#CIRC!".to_string()));
        }
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_DEPTH {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(UndoEntry::Full(Box::new(self.model.clone())));
        self.redo_stack.clear();
    }

    fn push_undo_cell(&mut self, addr: CellRef) {
        if self.undo_stack.len() >= MAX_UNDO_DEPTH {
            self.undo_stack.remove(0);
        }
        let value = self.model.get_cell(addr);
        let formula = self.model.formulas.get(&addr).cloned();
        self.undo_stack.push(UndoEntry::Cell {
            addr,
            value,
            formula,
            row_count: self.model.row_count,
            col_count: self.model.col_count,
        });
        self.redo_stack.clear();
    }

    pub fn configure(&mut self, config: GridConfig) {
        self.push_undo();
        self.model.configure(config);
    }

    pub fn set_cell(&mut self, addr: CellRef, value: GridValue) {
        if addr.is_valid() {
            self.push_undo_cell(addr);
        }
        self.model.set_cell(addr, value);
    }

    pub fn get_cell(&self, addr: CellRef) -> GridValue {
        self.model.get_cell(addr)
    }

    pub fn set_range(&mut self, start: CellRef, values: &[Vec<GridValue>]) {
        self.push_undo();
        self.model.set_range(start, values);
    }

    pub fn get_range(&self, range: RangeRef) -> Vec<Vec<GridValue>> {
        self.model.get_range(range)
    }

    pub fn add_row(&mut self, at: Option<u32>) {
        self.push_undo();
        self.model.add_row(at);
    }

    pub fn remove_row(&mut self, index: u32) -> bool {
        if self.model.row_count <= 1 || index >= self.model.row_count {
            return false;
        }
        self.push_undo();
        self.model.remove_row(index)
    }

    pub fn add_column(&mut self, at: Option<u32>) {
        self.push_undo();
        self.model.add_column(at);
    }

    pub fn remove_column(&mut self, index: u32) -> bool {
        if self.model.col_count <= 1 || index >= self.model.col_count {
            return false;
        }
        self.push_undo();
        self.model.remove_column(index)
    }

    pub fn resize_row(&mut self, index: u32, height: f32) {
        self.push_undo();
        self.model.resize_row(index, height);
    }

    pub fn resize_column(&mut self, index: u32, width: f32) {
        self.push_undo();
        self.model.resize_column(index, width);
    }

    fn apply_undo_entry(&mut self, entry: UndoEntry) -> UndoEntry {
        match entry {
            UndoEntry::Full(prev_model) => {
                let cur = std::mem::replace(&mut self.model, *prev_model);
                UndoEntry::Full(Box::new(cur))
            }
            UndoEntry::Cell {
                addr,
                value,
                formula,
                row_count,
                col_count,
            } => {
                let cur = UndoEntry::Cell {
                    addr,
                    value: self.model.get_cell(addr),
                    formula: self.model.formulas.get(&addr).cloned(),
                    row_count: self.model.row_count,
                    col_count: self.model.col_count,
                };
                self.model.row_count = row_count;
                self.model.col_count = col_count;
                if let Some(expr) = formula {
                    self.model.set_cell(addr, GridValue::Text(format!("={expr}").into()));
                } else {
                    self.model.set_cell(addr, value);
                }
                cur
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let inv = self.apply_undo_entry(prev);
        self.redo_stack.push(inv);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let inv = self.apply_undo_entry(next);
        self.undo_stack.push(inv);
        true
    }

    pub fn select_cell(&mut self, addr: CellRef) {
        let r = addr.row.min(self.model.row_count.saturating_sub(1));
        let c = addr.col.min(self.model.col_count.saturating_sub(1));
        self.selection = Selection::at(CellRef::new(r, c));
    }

    pub fn select_range(&mut self, range: RangeRef) {
        let max_r = self.model.row_count.saturating_sub(1);
        let max_c = self.model.col_count.saturating_sub(1);
        let clamped = RangeRef::new(
            CellRef::new(range.start.row.min(max_r), range.start.col.min(max_c)),
            CellRef::new(range.end.row.min(max_r), range.end.col.min(max_c)),
        );
        self.selection = Selection::range(clamped);
    }

    pub fn visible_window(
        &self,
        scroll_top: f32,
        scroll_left: f32,
        viewport_height: f32,
        viewport_width: f32,
        overscan: u32,
    ) -> VisibleWindow {
        let mut y = 0.0f32;
        let mut start_row = 0u32;
        while start_row < self.model.row_count {
            let h = self.model.row_height(start_row);
            if y + h > scroll_top {
                break;
            }
            y += h;
            start_row += 1;
        }
        let mut end_row = start_row;
        let mut y_end = y;
        while end_row < self.model.row_count && y_end < scroll_top + viewport_height {
            y_end += self.model.row_height(end_row);
            end_row += 1;
        }

        let mut x = 0.0f32;
        let mut start_col = 0u32;
        while start_col < self.model.col_count {
            let w = self.model.col_width(start_col);
            if x + w > scroll_left {
                break;
            }
            x += w;
            start_col += 1;
        }
        let mut end_col = start_col;
        let mut x_end = x;
        while end_col < self.model.col_count && x_end < scroll_left + viewport_width {
            x_end += self.model.col_width(end_col);
            end_col += 1;
        }

        VisibleWindow {
            start_row: start_row.saturating_sub(overscan),
            end_row: end_row.saturating_add(overscan).min(self.model.row_count.saturating_sub(1)),
            start_col: start_col.saturating_sub(overscan),
            end_col: end_col.saturating_add(overscan).min(self.model.col_count.saturating_sub(1)),
        }
    }
}
