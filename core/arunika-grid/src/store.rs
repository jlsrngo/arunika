use crate::addr::{CellRef, RangeRef};
use crate::value::GridValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

const BAND: u32 = 64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Band {
    rows: BTreeMap<u32, BTreeMap<u32, GridValue>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CellStore {
    bands: BTreeMap<u32, Arc<Band>>,
    len: usize,
}

impl CellStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, c: CellRef) -> Option<&GridValue> {
        self.bands.get(&(c.row / BAND))?.rows.get(&c.row)?.get(&c.col)
    }

    pub fn set(&mut self, c: CellRef, val: GridValue) {
        if val.is_empty() {
            self.remove(c);
            return;
        }
        let band = Arc::make_mut(self.bands.entry(c.row / BAND).or_default());
        if band.rows.entry(c.row).or_default().insert(c.col, val).is_none() {
            self.len += 1;
        }
    }

    pub fn remove(&mut self, c: CellRef) -> Option<GridValue> {
        let band_key = c.row / BAND;
        let band = self.bands.get_mut(&band_key)?;
        if !band.rows.get(&c.row).is_some_and(|r| r.contains_key(&c.col)) {
            return None;
        }
        let band_mut = Arc::make_mut(band);
        let removed = band_mut.rows.get_mut(&c.row).and_then(|r| r.remove(&c.col));
        if removed.is_some() {
            self.len = self.len.saturating_sub(1);
            if band_mut.rows.get(&c.row).is_some_and(|r| r.is_empty()) {
                band_mut.rows.remove(&c.row);
            }
            if band_mut.rows.is_empty() {
                self.bands.remove(&band_key);
            }
        }
        removed
    }

    pub fn iter(&self) -> impl Iterator<Item = (CellRef, &GridValue)> {
        self.bands.values().flat_map(|band| {
            band.rows.iter().flat_map(|(r, cols)| {
                cols.iter().map(move |(c, val)| (CellRef::new(*r, *c), val))
            })
        })
    }

    pub fn iter_range(&self, range: RangeRef) -> Vec<(CellRef, GridValue)> {
        let mut out = Vec::new();
        let start_band = range.start.row / BAND;
        let end_band = range.end.row / BAND;
        for (_, band) in self.bands.range(start_band..=end_band) {
            for (r, cols) in band.rows.range(range.start.row..=range.end.row) {
                for (c, val) in cols.range(range.start.col..=range.end.col) {
                    out.push((CellRef::new(*r, *c), val.clone()));
                }
            }
        }
        out
    }

    pub fn shift_rows(&mut self, from_row: u32, delta: i64) {
        let mut next = CellStore::new();
        for (c, val) in self.iter() {
            if c.row < from_row {
                next.set(c, val.clone());
            } else {
                let target_row = c.row as i64 + delta;
                if target_row >= 0 {
                    let nc = CellRef::new(target_row as u32, c.col);
                    if nc.is_valid() {
                        next.set(nc, val.clone());
                    }
                }
            }
        }
        *self = next;
    }

    pub fn shift_cols(&mut self, from_col: u32, delta: i64) {
        let mut next = CellStore::new();
        for (c, val) in self.iter() {
            if c.col < from_col {
                next.set(c, val.clone());
            } else {
                let target_col = c.col as i64 + delta;
                if target_col >= 0 {
                    let nc = CellRef::new(c.row, target_col as u32);
                    if nc.is_valid() {
                        next.set(nc, val.clone());
                    }
                }
            }
        }
        *self = next;
    }
}
