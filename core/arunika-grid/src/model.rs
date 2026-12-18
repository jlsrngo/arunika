use crate::addr::{CellRef, RangeRef};
use crate::calc::eval_formula;
use crate::store::CellStore;
use crate::style::CellStyle;
use crate::value::GridValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridConfig {
    pub default_row_height: f32,
    pub default_col_width: f32,
    pub min_row_height: f32,
    pub min_col_width: f32,
}

impl Default for GridConfig {
    fn default() -> Self {
        Self {
            default_row_height: 28.0,
            default_col_width: 112.0,
            min_row_height: 20.0,
            min_col_width: 48.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridModel {
    pub name: String,
    pub row_count: u32,
    pub col_count: u32,
    pub cells: CellStore,
    #[serde(default)]
    pub formulas: BTreeMap<CellRef, String>,
    #[serde(default)]
    pub styles: BTreeMap<CellRef, CellStyle>,
    #[serde(default)]
    pub merges: Vec<RangeRef>,
    #[serde(default)]
    pub freeze_panes: Option<CellRef>,
    pub row_heights: BTreeMap<u32, f32>,
    pub col_widths: BTreeMap<u32, f32>,
    pub config: GridConfig,
}

impl GridModel {
    pub fn new(name: impl Into<String>, row_count: u32, col_count: u32) -> Self {
        Self {
            name: name.into(),
            row_count: row_count.max(1),
            col_count: col_count.max(1),
            cells: CellStore::new(),
            formulas: BTreeMap::new(),
            styles: BTreeMap::new(),
            merges: Vec::new(),
            freeze_panes: None,
            row_heights: BTreeMap::new(),
            col_widths: BTreeMap::new(),
            config: GridConfig::default(),
        }
    }

    pub fn configure(&mut self, config: GridConfig) {
        self.config = config;
    }

    pub fn get_cell(&self, addr: CellRef) -> GridValue {
        self.cells.get(addr).cloned().unwrap_or(GridValue::Empty)
    }

    pub fn set_cell(&mut self, addr: CellRef, value: GridValue) {
        if !addr.is_valid() {
            return;
        }
        if addr.row >= self.row_count {
            self.row_count = addr.row + 1;
        }
        if addr.col >= self.col_count {
            self.col_count = addr.col + 1;
        }
        if let GridValue::Text(ref raw) = value {
            if let Some(expr) = raw.trim().strip_prefix('=') {
                self.formulas.insert(addr, expr.trim().to_string());
                let evaluated = eval_formula(self, expr.trim());
                self.cells.set(addr, evaluated);
                return;
            }
        }
        self.formulas.remove(&addr);
        self.cells.set(addr, value);
    }

    pub fn recalculate(&mut self) {
        let keys: Vec<CellRef> = self.formulas.keys().copied().collect();
        for addr in keys {
            if let Some(expr) = self.formulas.get(&addr).cloned() {
                let evaluated = eval_formula(self, &expr);
                self.cells.set(addr, evaluated);
            }
        }
    }

    pub fn get_range(&self, range: RangeRef) -> Vec<Vec<GridValue>> {
        let mut out = Vec::with_capacity(range.height() as usize);
        for r in range.start.row..=range.end.row {
            let mut row = Vec::with_capacity(range.width() as usize);
            for c in range.start.col..=range.end.col {
                row.push(self.get_cell(CellRef::new(r, c)));
            }
            out.push(row);
        }
        out
    }

    pub fn set_range(&mut self, start: CellRef, values: &[Vec<GridValue>]) {
        for (dr, row) in values.iter().enumerate() {
            for (dc, val) in row.iter().enumerate() {
                if let Some(addr) = start.offset(dr as i64, dc as i64) {
                    self.set_cell(addr, val.clone());
                }
            }
        }
    }

    pub fn add_row(&mut self, at: Option<u32>) {
        let insert_at = at.unwrap_or(self.row_count).min(self.row_count);
        if insert_at < self.row_count {
            self.cells.shift_rows(insert_at, 1);
            let mut next_heights = BTreeMap::new();
            for (&r, &h) in &self.row_heights {
                if r < insert_at {
                    next_heights.insert(r, h);
                } else {
                    next_heights.insert(r + 1, h);
                }
            }
            self.row_heights = next_heights;
        }
        self.row_count += 1;
    }

    pub fn remove_row(&mut self, index: u32) -> bool {
        if self.row_count <= 1 || index >= self.row_count {
            return false;
        }
        for c in 0..self.col_count {
            self.cells.remove(CellRef::new(index, c));
        }
        if index + 1 < self.row_count {
            self.cells.shift_rows(index + 1, -1);
        }
        let mut next_heights = BTreeMap::new();
        for (&r, &h) in &self.row_heights {
            if r < index {
                next_heights.insert(r, h);
            } else if r > index {
                next_heights.insert(r - 1, h);
            }
        }
        self.row_heights = next_heights;
        self.row_count -= 1;
        true
    }

    pub fn add_column(&mut self, at: Option<u32>) {
        let insert_at = at.unwrap_or(self.col_count).min(self.col_count);
        if insert_at < self.col_count {
            self.cells.shift_cols(insert_at, 1);
            let mut next_widths = BTreeMap::new();
            for (&c, &w) in &self.col_widths {
                if c < insert_at {
                    next_widths.insert(c, w);
                } else {
                    next_widths.insert(c + 1, w);
                }
            }
            self.col_widths = next_widths;
        }
        self.col_count += 1;
    }

    pub fn remove_column(&mut self, index: u32) -> bool {
        if self.col_count <= 1 || index >= self.col_count {
            return false;
        }
        for r in 0..self.row_count {
            self.cells.remove(CellRef::new(r, index));
        }
        if index + 1 < self.col_count {
            self.cells.shift_cols(index + 1, -1);
        }
        let mut next_widths = BTreeMap::new();
        for (&c, &w) in &self.col_widths {
            if c < index {
                next_widths.insert(c, w);
            } else if c > index {
                next_widths.insert(c - 1, w);
            }
        }
        self.col_widths = next_widths;
        self.col_count -= 1;
        true
    }

    pub fn resize_row(&mut self, index: u32, height: f32) {
        if index < self.row_count {
            self.row_heights.insert(index, height.max(self.config.min_row_height));
        }
    }

    pub fn resize_column(&mut self, index: u32, width: f32) {
        if index < self.col_count {
            self.col_widths.insert(index, width.max(self.config.min_col_width));
        }
    }

    pub fn row_height(&self, index: u32) -> f32 {
        self.row_heights.get(&index).copied().unwrap_or(self.config.default_row_height)
    }

    pub fn col_width(&self, index: u32) -> f32 {
        self.col_widths.get(&index).copied().unwrap_or(self.config.default_col_width)
    }

    pub fn set_style(&mut self, range: RangeRef, style: CellStyle) {
        for r in range.start.row..=range.end.row {
            for c in range.start.col..=range.end.col {
                let addr = CellRef::new(r, c);
                if addr.is_valid() {
                    self.styles.insert(addr, style.clone());
                }
            }
        }
    }

    pub fn get_style(&self, addr: CellRef) -> Option<&CellStyle> {
        self.styles.get(&addr)
    }

    pub fn merge_cells(&mut self, range: RangeRef) {
        if !range.is_single() && !self.merges.contains(&range) {
            self.merges.push(range);
        }
    }

    pub fn unmerge_cells(&mut self, range: RangeRef) {
        self.merges.retain(|m| *m != range);
    }

    pub fn set_freeze_panes(&mut self, cell: Option<CellRef>) {
        self.freeze_panes = cell;
    }
}
