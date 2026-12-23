use crate::addr::{CellRef, RangeRef};
use crate::store::CellStore;
use crate::style::{CellStyle, CondFormat};
use crate::value::GridValue;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageOrientation {
    Portrait,
    Landscape,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSetup {
    pub orientation: PageOrientation,
    pub fit_to_width: Option<u32>,
    pub fit_to_height: Option<u32>,
    pub paper_size: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellComment {
    pub author: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataValidationKind {
    List,
    Whole,
    Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataValidation {
    pub range: RangeRef,
    pub kind: DataValidationKind,
    pub formula1: String,
    pub formula2: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartType {
    Column,
    Bar,
    Line,
    Pie,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridChart {
    pub title: String,
    pub chart_type: ChartType,
    pub categories_range: RangeRef,
    pub values_range: RangeRef,
    pub anchor_cell: CellRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawZipPart {
    pub path: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotPackage {
    pub workbook_pivot_caches_xml: Option<String>,
    pub workbook_rels: Vec<(String, String)>,
    pub sheet_rels: BTreeMap<usize, Vec<String>>,
    pub parts: Vec<RawZipPart>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddedImage {
    pub anchor_xml: String,
    pub media_ext: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridTable {
    pub name: String,
    pub range: RangeRef,
    pub style_name: String,
    pub banded_rows: bool,
    pub totals_row: bool,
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
    pub cond_formats: Vec<CondFormat>,
    #[serde(default)]
    pub merges: Vec<RangeRef>,
    #[serde(default)]
    pub auto_filter: Option<RangeRef>,
    #[serde(default)]
    pub tables: Vec<GridTable>,
    #[serde(default)]
    pub charts: Vec<GridChart>,
    #[serde(default)]
    pub embedded_images: Vec<EmbeddedImage>,
    #[serde(default)]
    pub validations: Vec<DataValidation>,
    #[serde(default)]
    pub named_ranges: BTreeMap<String, RangeRef>,
    #[serde(default)]
    pub page_setup: Option<PageSetup>,
    #[serde(default)]
    pub comments: BTreeMap<CellRef, CellComment>,
    #[serde(default)]
    pub freeze_panes: Option<CellRef>,
    pub row_heights: BTreeMap<u32, f32>,
    pub col_widths: BTreeMap<u32, f32>,
    #[serde(default)]
    pub hidden_rows: BTreeSet<u32>,
    #[serde(default)]
    pub hidden_cols: BTreeSet<u32>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub hyperlinks: BTreeMap<CellRef, String>,
    #[serde(default)]
    pub sheet_protection_xml: Option<String>,
    #[serde(default)]
    pub print_area: Option<String>,
    #[serde(default)]
    pub print_titles: Option<String>,
    #[serde(default)]
    pub rich_text: BTreeMap<CellRef, String>,
    #[serde(default)]
    pub array_formulas: BTreeMap<CellRef, RangeRef>,
    #[serde(default)]
    pub data_table_formulas: BTreeMap<CellRef, String>,
    #[serde(default)]
    pub theme_xml: Option<Arc<str>>,
    #[serde(default)]
    pub vba_project_bin: Option<Arc<[u8]>>,
    #[serde(default)]
    pub workbook_code_name: Option<String>,
    #[serde(default)]
    pub sheet_code_name: Option<String>,
    #[serde(default)]
    pub pivot_package: Option<Arc<PivotPackage>>,
    #[serde(default)]
    pub spill_sources: BTreeMap<CellRef, RangeRef>,
    #[serde(skip)]
    bulk_depth: u32,
    #[serde(skip)]
    dep_graph: DepGraph,
    pub config: GridConfig,
}

#[derive(Debug, Default)]
struct DepGraph {
    ready: bool,
    formula_count: usize,
    fwd_cells: std::collections::HashMap<CellRef, Vec<CellRef>>,
    fwd_ranges: BTreeMap<CellRef, Vec<RangeRef>>,
    rev_cells: std::collections::HashMap<CellRef, std::collections::HashSet<CellRef>>,
}

impl Clone for DepGraph {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for DepGraph {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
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
            cond_formats: Vec::new(),
            merges: Vec::new(),
            auto_filter: None,
            tables: Vec::new(),
            charts: Vec::new(),
            embedded_images: Vec::new(),
            validations: Vec::new(),
            named_ranges: BTreeMap::new(),
            page_setup: None,
            comments: BTreeMap::new(),
            freeze_panes: None,
            row_heights: BTreeMap::new(),
            col_widths: BTreeMap::new(),
            hidden_rows: BTreeSet::new(),
            hidden_cols: BTreeSet::new(),
            hidden: false,
            hyperlinks: BTreeMap::new(),
            sheet_protection_xml: None,
            print_area: None,
            print_titles: None,
            rich_text: BTreeMap::new(),
            array_formulas: BTreeMap::new(),
            data_table_formulas: BTreeMap::new(),
            theme_xml: None,
            vba_project_bin: None,
            workbook_code_name: None,
            sheet_code_name: None,
            pivot_package: None,
            spill_sources: BTreeMap::new(),
            bulk_depth: 0,
            dep_graph: DepGraph::default(),
            config: GridConfig::default(),
        }
    }

    pub fn configure(&mut self, config: GridConfig) {
        self.config = config;
    }

    pub fn get_cell(&self, addr: CellRef) -> GridValue {
        self.cells.get(addr).cloned().unwrap_or(GridValue::Empty)
    }

    pub fn display_cell(&self, addr: CellRef) -> String {
        let val = self.get_cell(addr);
        if let Some(code) = self.styles.get(&addr).and_then(|s| s.num_fmt.as_deref()) {
            crate::numfmt::format_value(&val, code)
        } else {
            val.as_display_string()
        }
    }

    pub fn clear_spill_from(&mut self, anchor: CellRef) {
        if let Some(old_range) = self.spill_sources.remove(&anchor) {
            for r in old_range.start.row..=old_range.end.row {
                for c in old_range.start.col..=old_range.end.col {
                    let target = CellRef::new(r, c);
                    if target != anchor && !self.formulas.contains_key(&target) {
                        self.cells.remove(target);
                    }
                }
            }
        }
    }

    pub fn apply_eval_result(
        &mut self,
        anchor: CellRef,
        res: Result<(Vec<GridValue>, usize, usize), String>,
    ) {
        self.clear_spill_from(anchor);
        match res {
            Err(err) => {
                self.cells.set(anchor, GridValue::Text(std::sync::Arc::from(err)));
            }
            Ok((mut vals, rows, cols)) => {
                if rows == 0 || cols == 0 || vals.is_empty() {
                    self.cells.set(anchor, GridValue::Empty);
                    return;
                }
                if rows == 1 && cols == 1 {
                    self.cells.set(anchor, vals.remove(0));
                    return;
                }
                let end_row = anchor.row as u64 + rows as u64 - 1;
                let end_col = anchor.col as u64 + cols as u64 - 1;
                if end_row >= crate::addr::MAX_ROWS as u64
                    || end_col >= crate::addr::MAX_COLS as u64
                {
                    self.cells
                        .set(anchor, GridValue::Text(std::sync::Arc::from("#REF!")));
                    return;
                }
                let spill_range = RangeRef::new(
                    anchor,
                    CellRef::new(end_row as u32, end_col as u32),
                );
                for r in spill_range.start.row..=spill_range.end.row {
                    for c in spill_range.start.col..=spill_range.end.col {
                        let target = CellRef::new(r, c);
                        if target == anchor {
                            continue;
                        }
                        if self.formulas.contains_key(&target)
                            || self.cells.get(target).is_some_and(|v| !v.is_empty())
                        {
                            self.cells
                                .set(anchor, GridValue::Text(std::sync::Arc::from("#SPILL!")));
                            return;
                        }
                    }
                }
                if end_row as u32 >= self.row_count {
                    self.row_count = end_row as u32 + 1;
                }
                if end_col as u32 >= self.col_count {
                    self.col_count = end_col as u32 + 1;
                }
                for r in 0..rows {
                    for c in 0..cols {
                        let target = CellRef::new(anchor.row + r as u32, anchor.col + c as u32);
                        let val = vals[r * cols + c].clone();
                        self.cells.set(target, val);
                    }
                }
                self.spill_sources.insert(anchor, spill_range);
            }
        }
    }

    pub fn begin_bulk(&mut self) {
        self.bulk_depth = self.bulk_depth.saturating_add(1);
    }

    pub fn end_bulk(&mut self) {
        if self.bulk_depth == 0 {
            return;
        }
        self.bulk_depth -= 1;
        if self.bulk_depth == 0 {
            self.recalculate();
        }
    }

    pub fn set_formula_deferred(&mut self, addr: CellRef, expr: &str) {
        if !addr.is_valid() {
            return;
        }
        if addr.row >= self.row_count {
            self.row_count = addr.row + 1;
        }
        if addr.col >= self.col_count {
            self.col_count = addr.col + 1;
        }
        self.formulas.insert(addr, expr.trim().to_string());
        self.dep_graph.ready = false;
    }

    fn ensure_dep_graph(&mut self) {
        if self.dep_graph.ready && self.dep_graph.formula_count == self.formulas.len() {
            return;
        }
        let mut graph = DepGraph {
            ready: true,
            formula_count: self.formulas.len(),
            ..DepGraph::default()
        };
        for (&node, expr) in &self.formulas {
            let (cells, ranges) = crate::calc::collect_local_formula_deps(expr, self);
            if !cells.is_empty() {
                for &dep in &cells {
                    graph.rev_cells.entry(dep).or_default().insert(node);
                }
                graph.fwd_cells.insert(node, cells);
            }
            if !ranges.is_empty() {
                graph.fwd_ranges.insert(node, ranges);
            }
        }
        self.dep_graph = graph;
    }

    fn update_dep_graph_node(&mut self, addr: CellRef, new_expr: Option<&str>) {
        if !self.dep_graph.ready {
            return;
        }
        if let Some(old_cells) = self.dep_graph.fwd_cells.remove(&addr) {
            for dep in old_cells {
                if let Some(set) = self.dep_graph.rev_cells.get_mut(&dep) {
                    set.remove(&addr);
                    if set.is_empty() {
                        self.dep_graph.rev_cells.remove(&dep);
                    }
                }
            }
        }
        self.dep_graph.fwd_ranges.remove(&addr);
        if let Some(expr) = new_expr {
            let (cells, ranges) = crate::calc::collect_local_formula_deps(expr, self);
            if !cells.is_empty() {
                for &dep in &cells {
                    self.dep_graph.rev_cells.entry(dep).or_default().insert(addr);
                }
                self.dep_graph.fwd_cells.insert(addr, cells);
            }
            if !ranges.is_empty() {
                self.dep_graph.fwd_ranges.insert(addr, ranges);
            }
        }
        self.dep_graph.formula_count = self.formulas.len();
    }

    fn direct_dependents(&self, cur: CellRef, out: &mut Vec<CellRef>) {
        if let Some(set) = self.dep_graph.rev_cells.get(&cur) {
            out.extend(set.iter().copied());
        }
        if !self.dep_graph.fwd_ranges.is_empty() {
            for (&owner, ranges) in &self.dep_graph.fwd_ranges {
                if ranges.iter().any(|r| r.contains(cur)) {
                    out.push(owner);
                }
            }
        }
    }

    pub fn recalculate_from(&mut self, root: CellRef) {
        if self.formulas.is_empty() {
            return;
        }
        self.ensure_dep_graph();

        let mut affected: std::collections::HashSet<CellRef> = std::collections::HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        if self.formulas.contains_key(&root) {
            affected.insert(root);
        }
        queue.push_back(root);
        let mut tmp_deps = Vec::new();
        while let Some(cur) = queue.pop_front() {
            tmp_deps.clear();
            self.direct_dependents(cur, &mut tmp_deps);
            for dep in tmp_deps.drain(..) {
                if self.formulas.contains_key(&dep) && affected.insert(dep) {
                    queue.push_back(dep);
                }
            }
        }

        if affected.is_empty() {
            return;
        }

        if affected.len() == 1 {
            let addr = *affected.iter().next().unwrap();
            let mut is_self_cycle = false;
            if let Some(cells) = self.dep_graph.fwd_cells.get(&addr) {
                is_self_cycle = cells.contains(&addr);
            }
            if !is_self_cycle {
                if let Some(ranges) = self.dep_graph.fwd_ranges.get(&addr) {
                    is_self_cycle = ranges.iter().any(|r| r.contains(addr));
                }
            }
            if is_self_cycle {
                self.clear_spill_from(addr);
                self.cells.set(addr, GridValue::Text(Arc::from("#CIRC!")));
                return;
            }
            if let Some(expr) = self.formulas.get(&addr).cloned() {
                let mut cache = std::collections::HashMap::new();
                let sheets = [self as &GridModel];
                let evaluated = crate::calc::eval_formula_array_from_stored(
                    self,
                    &sheets,
                    &expr,
                    &mut cache,
                );
                self.apply_eval_result(addr, evaluated);
            }
            return;
        }

        let mut indegree: std::collections::HashMap<CellRef, usize> =
            affected.iter().map(|&k| (k, 0)).collect();
        let mut sub_children: std::collections::HashMap<CellRef, Vec<CellRef>> =
            std::collections::HashMap::new();
        let mut unique_deps: std::collections::HashSet<CellRef> = std::collections::HashSet::new();
        for &node in &affected {
            unique_deps.clear();
            if let Some(cells) = self.dep_graph.fwd_cells.get(&node) {
                for &d in cells {
                    if affected.contains(&d) {
                        unique_deps.insert(d);
                    }
                }
            }
            if let Some(ranges) = self.dep_graph.fwd_ranges.get(&node) {
                for &cand in &affected {
                    if ranges.iter().any(|r| r.contains(cand)) {
                        unique_deps.insert(cand);
                    }
                }
            }
            indegree.insert(node, unique_deps.len());
            for &d in &unique_deps {
                sub_children.entry(d).or_default().push(node);
            }
        }

        let mut ready = std::collections::VecDeque::new();
        for (&node, &deg) in &indegree {
            if deg == 0 {
                ready.push_back(node);
            }
        }
        let mut order = Vec::with_capacity(affected.len());
        let mut done = std::collections::HashSet::with_capacity(affected.len());
        while let Some(node) = ready.pop_front() {
            done.insert(node);
            order.push(node);
            if let Some(children) = sub_children.get(&node) {
                for &child in children {
                    if let Some(deg) = indegree.get_mut(&child) {
                        *deg = deg.saturating_sub(1);
                        if *deg == 0 {
                            ready.push_back(child);
                        }
                    }
                }
            }
        }
        let cycles: Vec<CellRef> = affected
            .into_iter()
            .filter(|k| !done.contains(k))
            .collect();

        let sheet_key = self.name.to_ascii_lowercase();
        let mut cache: std::collections::HashMap<(String, CellRef), Result<GridValue, String>> =
            std::collections::HashMap::with_capacity(order.len() + cycles.len());
        for &addr in &cycles {
            cache.insert((sheet_key.clone(), addr), Err("#CIRC!".to_string()));
        }
        let mut updates = Vec::with_capacity(order.len());
        {
            let sheets = [self as &GridModel];
            for addr in &order {
                if let Some(expr) = self.formulas.get(addr) {
                    let evaluated = crate::calc::eval_formula_array_from_stored(
                        self,
                        &sheets,
                        expr,
                        &mut cache,
                    );
                    let scalar_res = match &evaluated {
                        Ok((vals, _, _)) => Ok(vals.first().cloned().unwrap_or(GridValue::Empty)),
                        Err(e) => Err(e.clone()),
                    };
                    cache.insert((sheet_key.clone(), *addr), scalar_res);
                    updates.push((*addr, evaluated));
                }
            }
        }
        for (addr, evaluated) in updates {
            self.apply_eval_result(addr, evaluated);
        }
        for addr in cycles {
            self.clear_spill_from(addr);
            self.cells.set(addr, GridValue::Text(Arc::from("#CIRC!")));
        }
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
                let expr_trimmed = expr.trim().to_string();
                self.formulas.insert(addr, expr_trimmed.clone());
                if self.bulk_depth > 0 {
                    self.dep_graph.ready = false;
                    return;
                }
                self.update_dep_graph_node(addr, Some(&expr_trimmed));
                self.recalculate_from(addr);
                return;
            }
        }
        self.clear_spill_from(addr);
        let had_formula = self.formulas.remove(&addr).is_some();
        self.rich_text.remove(&addr);
        self.array_formulas.remove(&addr);
        self.data_table_formulas.remove(&addr);
        self.cells.set(addr, value);
        if self.bulk_depth > 0 {
            if had_formula {
                self.dep_graph.ready = false;
            }
            return;
        }
        if had_formula {
            self.update_dep_graph_node(addr, None);
        }
        self.recalculate_from(addr);
    }

    pub fn recalculate(&mut self) {
        let (order, cycles) = crate::calc::topo_sort_formulas(self);
        let sheet_key = self.name.to_ascii_lowercase();
        let mut cache: std::collections::HashMap<(String, CellRef), Result<GridValue, String>> =
            std::collections::HashMap::with_capacity(order.len() + cycles.len());
        for &addr in &cycles {
            cache.insert((sheet_key.clone(), addr), Err("#CIRC!".to_string()));
        }
        type EvalUpdate = (CellRef, Result<(Vec<GridValue>, usize, usize), String>);
        let mut updates: Vec<EvalUpdate> = Vec::with_capacity(order.len());
        {
            let sheets = [self as &GridModel];
            for addr in &order {
                if let Some(expr) = self.formulas.get(addr) {
                    let evaluated = crate::calc::eval_formula_array_with_cache(
                        self,
                        &sheets,
                        expr,
                        &mut cache,
                    );
                    let scalar_res = match &evaluated {
                        Ok((vals, _, _)) => Ok(vals.first().cloned().unwrap_or(GridValue::Empty)),
                        Err(e) => Err(e.clone()),
                    };
                    cache.insert((sheet_key.clone(), *addr), scalar_res);
                    updates.push((*addr, evaluated));
                }
            }
        }
        for (addr, evaluated) in updates {
            self.apply_eval_result(addr, evaluated);
        }
        for addr in cycles {
            self.clear_spill_from(addr);
            self.cells
                .set(addr, GridValue::Text(Arc::from("#CIRC!")));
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
            let next_hidden: BTreeSet<u32> = self
                .hidden_rows
                .iter()
                .map(|&r| if r < insert_at { r } else { r + 1 })
                .collect();
            self.hidden_rows = next_hidden;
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
        let next_hidden: BTreeSet<u32> = self
            .hidden_rows
            .iter()
            .filter_map(|&r| {
                if r < index {
                    Some(r)
                } else if r > index {
                    Some(r - 1)
                } else {
                    None
                }
            })
            .collect();
        self.hidden_rows = next_hidden;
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
            let next_hidden_cols: BTreeSet<u32> = self
                .hidden_cols
                .iter()
                .map(|&c| if c < insert_at { c } else { c + 1 })
                .collect();
            self.hidden_cols = next_hidden_cols;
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
        let next_hidden_cols: BTreeSet<u32> = self
            .hidden_cols
            .iter()
            .filter_map(|&c| {
                if c < index {
                    Some(c)
                } else if c > index {
                    Some(c - 1)
                } else {
                    None
                }
            })
            .collect();
        self.hidden_cols = next_hidden_cols;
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

    pub fn add_cond_format(&mut self, cf: CondFormat) {
        self.cond_formats.push(cf);
    }

    pub fn set_auto_filter(&mut self, range: Option<RangeRef>) {
        self.auto_filter = range;
    }

    pub fn add_table(&mut self, table: GridTable) {
        self.tables.retain(|t| !t.name.eq_ignore_ascii_case(&table.name));
        self.tables.push(table);
    }

    pub fn add_chart(&mut self, chart: GridChart) {
        self.charts.push(chart);
    }

    pub fn add_validation(&mut self, dv: DataValidation) {
        self.validations.push(dv);
    }

    pub fn define_name(&mut self, name: &str, range: RangeRef) {
        self.named_ranges.insert(name.trim().to_string(), range);
    }

    pub fn set_page_setup(&mut self, setup: PageSetup) {
        self.page_setup = Some(setup);
    }

    pub fn set_comment(&mut self, cell: CellRef, comment: CellComment) {
        self.comments.insert(cell, comment);
    }

    pub fn sort_range(&mut self, range: RangeRef, key_col: u32, ascending: bool) {
        if key_col < range.start.col || key_col > range.end.col {
            return;
        }
        type SortCell = (GridValue, Option<String>, Option<CellStyle>);
        let mut rows: Vec<Vec<SortCell>> = Vec::with_capacity(range.height() as usize);
        for r in range.start.row..=range.end.row {
            let mut row_cells = Vec::with_capacity(range.width() as usize);
            for c in range.start.col..=range.end.col {
                let addr = CellRef::new(r, c);
                row_cells.push((
                    self.get_cell(addr),
                    self.formulas.get(&addr).cloned(),
                    self.styles.get(&addr).cloned(),
                ));
            }
            rows.push(row_cells);
        }

        let key_idx = (key_col - range.start.col) as usize;
        rows.sort_by(|a, b| {
            let va = &a[key_idx].0;
            let vb = &b[key_idx].0;
            let ord = match (va, vb) {
                (GridValue::Empty, GridValue::Empty) => std::cmp::Ordering::Equal,
                (GridValue::Empty, _) => std::cmp::Ordering::Greater,
                (_, GridValue::Empty) => std::cmp::Ordering::Less,
                (GridValue::Number(na), GridValue::Number(nb)) => {
                    na.partial_cmp(nb).unwrap_or(std::cmp::Ordering::Equal)
                }
                _ => va
                    .as_display_string()
                    .to_lowercase()
                    .cmp(&vb.as_display_string().to_lowercase()),
            };
            if ascending {
                ord
            } else {
                ord.reverse()
            }
        });

        for (dr, row_cells) in rows.into_iter().enumerate() {
            let r = range.start.row + dr as u32;
            for (dc, (val, formula, style)) in row_cells.into_iter().enumerate() {
                let c = range.start.col + dc as u32;
                let addr = CellRef::new(r, c);
                self.cells.set(addr, val);
                if let Some(f) = formula {
                    self.formulas.insert(addr, f);
                } else {
                    self.formulas.remove(&addr);
                }
                if let Some(st) = style {
                    self.styles.insert(addr, st);
                } else {
                    self.styles.remove(&addr);
                }
            }
        }
    }

    pub fn fill_series(&mut self, range: RangeRef, start: f64, step: f64) {
        let mut idx = 0usize;
        for r in range.start.row..=range.end.row {
            for c in range.start.col..=range.end.col {
                let addr = CellRef::new(r, c);
                self.set_cell(addr, GridValue::Number(start + step * idx as f64));
                idx += 1;
            }
        }
    }

    pub fn to_csv(&self) -> String {
        let mut max_r = 0u32;
        let mut max_c = 0u32;
        let mut has_any = false;
        for (c, v) in self.cells.iter() {
            if !v.is_empty() {
                has_any = true;
                max_r = max_r.max(c.row);
                max_c = max_c.max(c.col);
            }
        }
        if !has_any {
            return String::new();
        }
        let mut lines = Vec::with_capacity(max_r as usize + 1);
        for r in 0..=max_r {
            let mut fields = Vec::with_capacity(max_c as usize + 1);
            for c in 0..=max_c {
                let s = self.get_cell(CellRef::new(r, c)).as_display_string();
                if s.contains(',') || s.contains('"') || s.contains('\n') {
                    fields.push(format!("\"{}\"", s.replace('"', "\"\"")));
                } else {
                    fields.push(s);
                }
            }
            lines.push(fields.join(","));
        }
        lines.join("\n")
    }

    pub fn from_csv(&mut self, csv: &str) {
        for (r, line) in csv.lines().enumerate() {
            let r = r as u32;
            let mut c = 0u32;
            let mut field = String::new();
            let mut in_quotes = false;
            let mut chars = line.chars().peekable();
            while let Some(ch) = chars.next() {
                if in_quotes {
                    if ch == '"' {
                        if chars.peek() == Some(&'"') {
                            chars.next();
                            field.push('"');
                        } else {
                            in_quotes = false;
                        }
                    } else {
                        field.push(ch);
                    }
                } else if ch == '"' && field.is_empty() {
                    in_quotes = true;
                } else if ch == ',' {
                    if !field.is_empty() {
                        self.set_cell(CellRef::new(r, c), GridValue::from_input(&field));
                        field.clear();
                    }
                    c += 1;
                } else {
                    field.push(ch);
                }
            }
            if !field.is_empty() {
                self.set_cell(CellRef::new(r, c), GridValue::from_input(&field));
            }
        }
    }
}
