use crate::addr::{CellRef, RangeRef};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub active: CellRef,
    pub anchor: CellRef,
    pub ranges: Vec<RangeRef>,
}

impl Default for Selection {
    fn default() -> Self {
        Selection::at(CellRef::default())
    }
}

impl Selection {
    pub fn at(c: CellRef) -> Self {
        Selection {
            active: c,
            anchor: c,
            ranges: vec![RangeRef::cell(c)],
        }
    }

    pub fn range(r: RangeRef) -> Self {
        Selection {
            active: r.start,
            anchor: r.start,
            ranges: vec![r],
        }
    }

    pub fn current(&self) -> RangeRef {
        self.ranges.last().copied().unwrap_or(RangeRef::cell(self.active))
    }

    pub fn bounds(&self) -> RangeRef {
        let mut it = self.ranges.iter();
        let first = it.next().copied().unwrap_or(RangeRef::cell(self.active));
        it.fold(first, |a, b| a.union(*b))
    }

    pub fn contains(&self, c: CellRef) -> bool {
        self.ranges.iter().any(|r| r.contains(c))
    }

    pub fn is_single_cell(&self) -> bool {
        self.ranges.len() == 1 && self.current().is_single()
    }

    pub fn extend_to(&mut self, to: CellRef) {
        let r = RangeRef::new(self.anchor, to);
        self.active = to;
        if let Some(last) = self.ranges.last_mut() {
            *last = r;
        } else {
            self.ranges.push(r);
        }
    }

    pub fn move_by(&mut self, dr: i64, dc: i64, max_rows: u32, max_cols: u32, extend: bool) {
        let r = (self.active.row as i64 + dr).clamp(0, max_rows.saturating_sub(1) as i64) as u32;
        let c = (self.active.col as i64 + dc).clamp(0, max_cols.saturating_sub(1) as i64) as u32;
        let next = CellRef::new(r, c);
        if extend {
            self.extend_to(next);
        } else {
            *self = Selection::at(next);
        }
    }

    pub fn select_row(row: u32, col_count: u32) -> Self {
        let start = CellRef::new(row, 0);
        let end = CellRef::new(row, col_count.saturating_sub(1));
        Selection {
            active: start,
            anchor: start,
            ranges: vec![RangeRef::new(start, end)],
        }
    }

    pub fn select_col(col: u32, row_count: u32) -> Self {
        let start = CellRef::new(0, col);
        let end = CellRef::new(row_count.saturating_sub(1), col);
        Selection {
            active: start,
            anchor: start,
            ranges: vec![RangeRef::new(start, end)],
        }
    }

    pub fn a1(&self) -> String {
        self.ranges.iter().map(|r| r.a1()).collect::<Vec<_>>().join(",")
    }
}
