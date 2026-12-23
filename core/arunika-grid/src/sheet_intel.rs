use crate::addr::{col_to_letters, CellRef};
use crate::model::GridModel;
use crate::value::GridValue;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellSemanticType {
    Empty,
    Integer,
    Float,
    Currency,
    Percentage,
    Date,
    Bool,
    Formula,
    Text,
}

impl CellSemanticType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Integer => "Integer",
            Self::Float => "Float",
            Self::Currency => "Currency",
            Self::Percentage => "Percentage",
            Self::Date => "Date",
            Self::Bool => "Bool",
            Self::Formula => "Formula",
            Self::Text => "Text",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatRangeSummary {
    pub range: String,
    pub semantic_type: CellSemanticType,
    pub count: usize,
}

pub const MAX_COMPRESS_CELLS: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompressedSheet {
    pub sheet_name: String,
    pub total_rows: u32,
    pub total_cols: u32,
    pub anchor_rows: Vec<u32>,
    pub omitted_row_ranges: Vec<(u32, u32)>,
    pub header_samples: Vec<(String, String)>,
    pub format_ranges: Vec<FormatRangeSummary>,
    pub inverted_index: Vec<(String, Vec<String>)>,
    pub formula_cells: Vec<(String, String)>,
    #[serde(default)]
    pub truncated: bool,
}

fn classify_cell(model: &GridModel, addr: CellRef, val: &GridValue) -> CellSemanticType {
    if model.formulas.contains_key(&addr) {
        return CellSemanticType::Formula;
    }
    if let Some(style) = model.get_style(addr) {
        if let Some(ref nf) = style.num_fmt {
            let low = nf.to_ascii_lowercase();
            if low.contains('%') {
                return CellSemanticType::Percentage;
            }
            if low.contains("rp") || low.contains('$') || low.contains("idr") {
                return CellSemanticType::Currency;
            }
            if low.contains("yy") || low.contains("dd") || low.contains("mm") {
                return CellSemanticType::Date;
            }
        }
    }
    match val {
        GridValue::Empty => CellSemanticType::Empty,
        GridValue::Bool(_) => CellSemanticType::Bool,
        GridValue::Number(n) => {
            if n.fract().abs() < 1e-12 {
                CellSemanticType::Integer
            } else {
                CellSemanticType::Float
            }
        }
        GridValue::Text(s) => {
            let t = s.trim();
            if t.ends_with('%') && t.trim_end_matches('%').trim().parse::<f64>().is_ok() {
                CellSemanticType::Percentage
            } else if t.starts_with("Rp") || t.starts_with('$') {
                CellSemanticType::Currency
            } else if t.len() == 10
                && t.as_bytes()[4] == b'-'
                && t.as_bytes()[7] == b'-'
            {
                CellSemanticType::Date
            } else {
                CellSemanticType::Text
            }
        }
    }
}

pub fn compress_sheet_for_llm(model: &GridModel, max_sample_rows: usize) -> CompressedSheet {
    let mut non_empty_rows: BTreeSet<u32> = BTreeSet::new();
    let mut non_empty_cols: BTreeSet<u32> = BTreeSet::new();
    let mut by_col: BTreeMap<u32, Vec<(u32, CellSemanticType)>> = BTreeMap::new();
    let mut text_locs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut row_sigs: BTreeMap<u32, Vec<(u32, CellSemanticType)>> = BTreeMap::new();
    let mut stored_count: usize = 0;
    let mut max_r: u32 = 0;
    let mut max_c: u32 = 0;
    let mut truncated = false;
    let total_est = model.cells.len().saturating_add(model.formulas.len());
    let over_budget = total_est > MAX_COMPRESS_CELLS;

    if over_budget {
        truncated = true;
        let sample_limit = max_sample_rows.max(8) * 16;
        for (addr, val) in model.cells.iter() {
            if stored_count >= sample_limit && addr.row != 0 {
                break;
            }
            if val.is_empty() && !model.formulas.contains_key(&addr) {
                continue;
            }
            stored_count += 1;
            max_r = max_r.max(addr.row);
            max_c = max_c.max(addr.col);
            non_empty_rows.insert(addr.row);
            non_empty_cols.insert(addr.col);
            let st = classify_cell(model, addr, val);
            by_col.entry(addr.col).or_default().push((addr.row, st));
            if row_sigs.len() < max_sample_rows.max(8) * 2 || row_sigs.contains_key(&addr.row) {
                row_sigs.entry(addr.row).or_default().push((addr.col, st));
            }
        }
        for &addr in model.formulas.keys().take(40) {
            max_r = max_r.max(addr.row);
            max_c = max_c.max(addr.col);
            non_empty_rows.insert(addr.row);
            non_empty_cols.insert(addr.col);
        }
    } else {
        for (addr, val) in model.cells.iter() {
            if val.is_empty() && !model.formulas.contains_key(&addr) {
                continue;
            }
            stored_count += 1;
            max_r = max_r.max(addr.row);
            max_c = max_c.max(addr.col);
            non_empty_rows.insert(addr.row);
            non_empty_cols.insert(addr.col);
            let st = classify_cell(model, addr, val);
            by_col.entry(addr.col).or_default().push((addr.row, st));
            row_sigs.entry(addr.row).or_default().push((addr.col, st));
            if let GridValue::Text(ref t) = val {
                let key = t.trim();
                if !key.is_empty() && key.len() <= 48 {
                    text_locs.entry(key.to_string()).or_default().push(addr.a1());
                }
            }
        }
        for &addr in model.formulas.keys() {
            if model.cells.get(addr).is_some() {
                continue;
            }
            stored_count += 1;
            max_r = max_r.max(addr.row);
            max_c = max_c.max(addr.col);
            non_empty_rows.insert(addr.row);
            non_empty_cols.insert(addr.col);
            by_col.entry(addr.col).or_default().push((addr.row, CellSemanticType::Formula));
            row_sigs.entry(addr.row).or_default().push((addr.col, CellSemanticType::Formula));
        }
    }

    if stored_count == 0 {
        return CompressedSheet {
            sheet_name: model.name.clone(),
            total_rows: model.row_count,
            total_cols: model.col_count,
            anchor_rows: Vec::new(),
            omitted_row_ranges: Vec::new(),
            header_samples: Vec::new(),
            format_ranges: Vec::new(),
            inverted_index: Vec::new(),
            formula_cells: Vec::new(),
            truncated,
        };
    }

    for items in by_col.values_mut() {
        items.sort_by_key(|&(r, _)| r);
    }

    let mut anchor_set: BTreeSet<u32> = BTreeSet::new();
    if let Some(&first_r) = non_empty_rows.first() {
        anchor_set.insert(first_r);
    }
    if let Some(&last_r) = non_empty_rows.last() {
        anchor_set.insert(last_r);
    }
    for &addr in model.formulas.keys() {
        if anchor_set.len() < max_sample_rows.max(4) {
            anchor_set.insert(addr.row);
        } else {
            break;
        }
    }

    let mut prev_sig: Vec<(u32, CellSemanticType)> = Vec::new();
    for (&r, sig) in &row_sigs {
        if *sig != prev_sig && anchor_set.len() < max_sample_rows.max(6) {
            anchor_set.insert(r);
        }
        prev_sig = sig.clone();
    }

    let anchor_rows: Vec<u32> = anchor_set.into_iter().collect();
    let mut omitted_row_ranges = Vec::new();
    for pair in anchor_rows.windows(2) {
        if pair[1] > pair[0] + 1 {
            omitted_row_ranges.push((pair[0] + 2, pair[1]));
        }
    }

    let mut header_samples = Vec::new();
    if let Some(&hr) = anchor_rows.first() {
        for &c in &non_empty_cols {
            let addr = CellRef::new(hr, c);
            let txt = model.get_cell(addr).as_display_string();
            if !txt.is_empty() {
                header_samples.push((addr.a1(), txt));
            }
        }
    }

    let mut format_ranges = Vec::new();
    for (c, items) in by_col {
        let col_l = col_to_letters(c);
        let mut i = 0;
        while i < items.len() {
            let start_r = items[i].0;
            let ty = items[i].1;
            let mut end_r = start_r;
            let mut count = 1;
            while i + 1 < items.len() && items[i + 1].1 == ty && items[i + 1].0 == end_r + 1 {
                i += 1;
                end_r = items[i].0;
                count += 1;
            }
            if count >= 2 || ty != CellSemanticType::Empty {
                let range = if start_r == end_r {
                    format!("{}{}", col_l, start_r + 1)
                } else {
                    format!("{}{}:{}{}", col_l, start_r + 1, col_l, end_r + 1)
                };
                format_ranges.push(FormatRangeSummary {
                    range,
                    semantic_type: ty,
                    count,
                });
            }
            i += 1;
        }
    }

    let mut inverted_index: Vec<(String, Vec<String>)> = text_locs
        .into_iter()
        .filter(|(_, locs)| locs.len() >= 2)
        .collect();
    inverted_index.sort_by_key(|(_, locs)| std::cmp::Reverse(locs.len()));
    inverted_index.truncate(20);

    let formula_cells: Vec<(String, String)> = model
        .formulas
        .iter()
        .take(40)
        .map(|(addr, expr)| (addr.a1(), expr.clone()))
        .collect();

    CompressedSheet {
        sheet_name: model.name.clone(),
        total_rows: max_r.saturating_add(1),
        total_cols: max_c.saturating_add(1),
        anchor_rows,
        omitted_row_ranges,
        header_samples,
        format_ranges,
        inverted_index,
        formula_cells,
        truncated,
    }
}

impl CompressedSheet {
    pub fn to_compact_prompt(&self) -> String {
        let mut out = format!(
            "Sheet: {} ({}x{}, anchors={} rows)\n",
            self.sheet_name,
            self.total_rows,
            self.total_cols,
            self.anchor_rows.len()
        );
        if !self.header_samples.is_empty() {
            let hdr: Vec<String> = self
                .header_samples
                .iter()
                .map(|(a, v)| format!("{}={}", a, v))
                .collect();
            out.push_str(&format!("Headers: {}\n", hdr.join(", ")));
        }
        if !self.omitted_row_ranges.is_empty() {
            let om: Vec<String> = self
                .omitted_row_ranges
                .iter()
                .map(|(s, e)| format!("R{}-R{}", s, e))
                .collect();
            out.push_str(&format!("Homogeneous omitted: {}\n", om.join(", ")));
        }
        if !self.format_ranges.is_empty() {
            let fr: Vec<String> = self
                .format_ranges
                .iter()
                .take(30)
                .map(|f| format!("{}:{}", f.range, f.semantic_type.as_str()))
                .collect();
            out.push_str(&format!("Formats: {}\n", fr.join(", ")));
        }
        if !self.inverted_index.is_empty() {
            let ii: Vec<String> = self
                .inverted_index
                .iter()
                .take(10)
                .map(|(val, locs)| format!("\"{}\"({}x)", val, locs.len()))
                .collect();
            out.push_str(&format!("Repeated: {}\n", ii.join(", ")));
        }
        if !self.formula_cells.is_empty() {
            let fm: Vec<String> = self
                .formula_cells
                .iter()
                .take(15)
                .map(|(a, e)| format!("{}={}", a, e))
                .collect();
            out.push_str(&format!("Formulas: {}\n", fm.join("; ")));
        }
        if self.truncated {
            out.push_str("Catatan: peta dipangkas karena jumlah sel melebihi anggaran.\n");
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Yes,
    No,
    Maybe,
    Iff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationIssue {
    pub locator: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridVerificationReport {
    pub verdict: Verdict,
    pub sheet: String,
    pub issues: Vec<VerificationIssue>,
    pub checked_formulas: usize,
}

pub fn verify_grid_model(model: &GridModel) -> GridVerificationReport {
    let error_tokens = ["#REF!", "#DIV/0!", "#VALUE!", "#NAME?", "#N/A", "#CIRC!"];
    let mut issues = Vec::new();
    let mut has_external_ref = false;

    for (addr, val) in model.cells.iter() {
        if let GridValue::Text(ref t) = val {
            if let Some(tok) = error_tokens.iter().find(|&&e| t.starts_with(e)) {
                issues.push(VerificationIssue {
                    locator: format!("{}!{}", model.name, addr.a1()),
                    code: tok.to_string(),
                    message: format!("Cell contains formula error {}", t),
                });
            }
        }
    }

    for (addr, expr) in &model.formulas {
        if expr.contains('!') {
            has_external_ref = true;
        }
        if model.get_cell(*addr).is_empty() {
            issues.push(VerificationIssue {
                locator: format!("{}!{}", model.name, addr.a1()),
                code: "UNEVALUATED".to_string(),
                message: "Formula cell has empty cached value.".to_string(),
            });
        }
    }

    let verdict = if issues.iter().any(|i| i.code.starts_with('#')) {
        Verdict::No
    } else if !issues.is_empty() {
        Verdict::Maybe
    } else if has_external_ref {
        Verdict::Iff
    } else {
        Verdict::Yes
    };

    GridVerificationReport {
        verdict,
        sheet: model.name.clone(),
        issues,
        checked_formulas: model.formulas.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_compressor_collapses_homogeneous_ledger_and_tracks_formats() {
        let mut m = GridModel::new("Ledger", 220, 6);
        m.set_cell(CellRef::new(0, 0), GridValue::Text("Tanggal".into()));
        m.set_cell(CellRef::new(0, 1), GridValue::Text("Status".into()));
        m.set_cell(CellRef::new(0, 2), GridValue::Text("Nominal".into()));
        for r in 1..201u32 {
            m.set_cell(CellRef::new(r, 0), GridValue::Text("2026-12-01".into()));
            m.set_cell(
                CellRef::new(r, 1),
                GridValue::Text(if r % 2 == 0 { "Lunas" } else { "Pending" }.into()),
            );
            m.set_cell(CellRef::new(r, 2), GridValue::Number(100_000.0 + r as f64));
        }
        m.formulas.insert(CellRef::new(201, 2), "SUM(C2:C201)".to_string());
        m.recalculate();

        let comp = compress_sheet_for_llm(&m, 10);
        let prompt = comp.to_compact_prompt();
        assert!(!comp.omitted_row_ranges.is_empty());
        assert!(comp.format_ranges.iter().any(|f| f.semantic_type == CellSemanticType::Date));
        assert!(comp.format_ranges.iter().any(|f| f.semantic_type == CellSemanticType::Integer));
        assert!(comp.inverted_index.iter().any(|(k, locs)| k == "Lunas" && locs.len() == 100));
        assert!(prompt.len() < 800, "prompt should be highly compressed: {prompt}");
    }

    #[test]
    fn grid_verifier_returns_four_value_verdicts() {
        let mut ok_m = GridModel::new("Clean", 10, 5);
        ok_m.set_cell(CellRef::new(0, 0), GridValue::Number(10.0));
        ok_m.formulas.insert(CellRef::new(0, 1), "A1*2".to_string());
        ok_m.recalculate();
        assert_eq!(verify_grid_model(&ok_m).verdict, Verdict::Yes);

        let mut err_m = GridModel::new("Bad", 10, 5);
        err_m.set_cell(CellRef::new(0, 0), GridValue::Number(10.0));
        err_m.set_cell(CellRef::new(0, 1), GridValue::Number(0.0));
        err_m.formulas.insert(CellRef::new(0, 2), "A1/B1".to_string());
        err_m.recalculate();
        let rep = verify_grid_model(&err_m);
        assert_eq!(rep.verdict, Verdict::No);
        assert!(rep.issues.iter().any(|i| i.code == "#DIV/0!" && i.locator == "Bad!C1"));

        let mut ext_m = GridModel::new("Ext", 10, 5);
        ext_m.set_cell(CellRef::new(0, 0), GridValue::Number(5.0));
        ext_m.formulas.insert(CellRef::new(0, 0), "Other!A1+1".to_string());
        assert_eq!(verify_grid_model(&ext_m).verdict, Verdict::Iff);

        let mut uneval_m = GridModel::new("Uneval", 10, 5);
        uneval_m.formulas.insert(CellRef::new(0, 0), "1+1".to_string());
        assert_eq!(verify_grid_model(&uneval_m).verdict, Verdict::Maybe);
    }
}
