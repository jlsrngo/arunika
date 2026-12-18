use crate::model::{
    eval_table_formula, transform_case, Block, CharProps, CitationSource, Comment,
    ContentControlKind, CustomStyle, DocumentProtection, Endnote, FieldKind, Footnote, ListKind,
    ParaProps, Paragraph, RevisionInfo, RevisionKind, Run, SectionProps, ShapeKind,
    SmartArtLayout, Table, TableCell, TableRow, TextCase, VMerge, WordChartKind,
    WordChartSeries, WordDocument,
};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct WordEngine {
    pub doc: WordDocument,
    undo_stack: Vec<WordDocument>,
    redo_stack: Vec<WordDocument>,
    next_comment_id: u32,
    next_footnote_id: u32,
    next_endnote_id: u32,
}

impl Default for WordEngine {
    fn default() -> Self {
        Self::new("Document 1")
    }
}

impl WordEngine {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            doc: WordDocument::new(title),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            next_comment_id: 1,
            next_footnote_id: 1,
            next_endnote_id: 1,
        }
    }

    pub fn from_doc(doc: WordDocument) -> Self {
        let next_comment_id = doc.comments.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        let next_footnote_id = doc.footnotes.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let next_endnote_id = doc.endnotes.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        Self {
            doc,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            next_comment_id,
            next_footnote_id,
            next_endnote_id,
        }
    }

    fn snapshot(&mut self) {
        if self.undo_stack.len() >= 100 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.doc.clone());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.doc.clone());
            self.doc = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.doc.clone());
            self.doc = next;
            true
        } else {
            false
        }
    }

    pub fn add_paragraph(&mut self, runs: Vec<Run>, props: ParaProps, bookmark: Option<String>) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::Para(Paragraph {
            props,
            runs,
            bookmark,
        }));
        self.doc.blocks.len() - 1
    }

    pub fn add_heading(&mut self, level: u8, text: impl Into<String>) -> usize {
        let style = match level {
            0 => "Title",
            1 => "Heading1",
            2 => "Heading2",
            3 => "Heading3",
            4 => "Heading4",
            5 => "Heading5",
            _ => "Heading6",
        };
        let props = ParaProps {
            style_id: Some(style.to_string()),
            keep_with_next: true,
            ..Default::default()
        };
        self.add_paragraph(vec![Run::plain(text)], props, None)
    }

    pub fn add_list_item(&mut self, kind: ListKind, level: u8, text: impl Into<String>) -> usize {
        let props = ParaProps {
            list_kind: Some(kind),
            list_level: level.min(8),
            ..Default::default()
        };
        self.add_paragraph(vec![Run::plain(text)], props, None)
    }

    pub fn add_page_break(&mut self) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::PageBreak);
        self.doc.blocks.len() - 1
    }

    pub fn set_paragraph(
        &mut self,
        index: usize,
        runs: Vec<Run>,
        props: Option<ParaProps>,
    ) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        if !matches!(self.doc.blocks[index], Block::Para(_)) {
            return Err(format!("[CHECK] block {index} is not a paragraph"));
        }
        self.snapshot();
        if let Block::Para(p) = &mut self.doc.blocks[index] {
            p.runs = runs;
            if let Some(pr) = props {
                p.props = pr;
            }
        }
        Ok(())
    }

    pub fn format_runs(&mut self, block_index: usize, props: CharProps) -> Result<(), String> {
        if block_index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {block_index} out of bounds"));
        }
        if !matches!(self.doc.blocks[block_index], Block::Para(_)) {
            return Err(format!("[CHECK] block {block_index} is not a paragraph"));
        }
        self.snapshot();
        if let Block::Para(p) = &mut self.doc.blocks[block_index] {
            for r in &mut p.runs {
                r.props = props.clone();
            }
        }
        Ok(())
    }

    pub fn remove_block(&mut self, index: usize) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        self.snapshot();
        self.doc.blocks.remove(index);
        Ok(())
    }

    pub fn add_table(&mut self, table: Table) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::Table(table));
        self.doc.blocks.len() - 1
    }

    pub fn set_table_cell(
        &mut self,
        block_index: usize,
        row: usize,
        col: usize,
        text: String,
        shading: Option<String>,
    ) -> Result<(), String> {
        if block_index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {block_index} out of bounds"));
        }
        let is_table = matches!(self.doc.blocks[block_index], Block::Table(_));
        if !is_table {
            return Err(format!("[CHECK] block {block_index} is not a table"));
        }
        self.snapshot();
        if let Block::Table(t) = &mut self.doc.blocks[block_index] {
            if row >= t.rows.len() {
                return Err(format!("[CHECK] table row {row} out of bounds"));
            }
            if col >= t.rows[row].cells.len() {
                return Err(format!("[CHECK] table col {col} out of bounds"));
            }
            let mut cell = TableCell::with_text(text);
            if shading.is_some() {
                cell.shading = shading;
            } else {
                cell.shading = t.rows[row].cells[col].shading.clone();
            }
            cell.span = t.rows[row].cells[col].span;
            cell.v_merge = t.rows[row].cells[col].v_merge;
            cell.width_pt = t.rows[row].cells[col].width_pt;
            t.rows[row].cells[col] = cell;
        }
        Ok(())
    }

    pub fn merge_table_cells(
        &mut self,
        block_index: usize,
        r1: usize,
        c1: usize,
        r2: usize,
        c2: usize,
    ) -> Result<(), String> {
        if block_index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {block_index} out of bounds"));
        }
        if !matches!(self.doc.blocks[block_index], Block::Table(_)) {
            return Err(format!("[CHECK] block {block_index} is not a table"));
        }
        let (r_min, r_max) = (r1.min(r2), r1.max(r2));
        let (c_min, c_max) = (c1.min(c2), c1.max(c2));
        self.snapshot();
        if let Block::Table(t) = &mut self.doc.blocks[block_index] {
            if r_max >= t.rows.len() {
                return Err(format!("[CHECK] table row {r_max} out of bounds"));
            }
            for r in r_min..=r_max {
                if c_max >= t.rows[r].cells.len() {
                    return Err(format!("[CHECK] table col {c_max} out of bounds"));
                }
            }
            let h_span = (c_max - c_min + 1) as u16;
            for r in r_min..=r_max {
                t.rows[r].cells[c_min].span = h_span;
                if r_max > r_min {
                    t.rows[r].cells[c_min].v_merge = Some(if r == r_min {
                        VMerge::Restart
                    } else {
                        VMerge::Continue
                    });
                }
                for _ in (c_min + 1)..=c_max {
                    t.rows[r].cells.remove(c_min + 1);
                }
            }
        }
        Ok(())
    }

    pub fn set_section(&mut self, section: SectionProps) {
        self.snapshot();
        self.doc.section = section;
    }

    pub fn add_comment(
        &mut self,
        block_index: usize,
        author: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<u32, String> {
        if block_index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {block_index} out of bounds"));
        }
        self.snapshot();
        let id = self.next_comment_id;
        self.next_comment_id += 1;
        self.doc.comments.push(Comment {
            id,
            block_index,
            author: author.into(),
            date: "2026-01-01T00:00:00Z".to_string(),
            text: text.into(),
            resolved: false,
        });
        Ok(id)
    }

    pub fn add_footnote(&mut self, block_index: usize, text: impl Into<String>) -> Result<u32, String> {
        if block_index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {block_index} out of bounds"));
        }
        self.snapshot();
        let id = self.next_footnote_id;
        self.next_footnote_id += 1;
        self.doc.footnotes.push(Footnote {
            id,
            block_index,
            text: text.into(),
        });
        Ok(id)
    }

    pub fn find_replace(&mut self, find: &str, replace: &str, case_sensitive: bool) -> usize {
        self.snapshot();
        self.doc.find_replace(find, replace, case_sensitive)
    }

    pub fn add_toc(&mut self, title: impl Into<String>) -> usize {
        self.add_toc_at(title, None)
    }

    pub fn add_toc_at(&mut self, title: impl Into<String>, index: Option<usize>) -> usize {
        self.snapshot();
        let toc = Block::Toc {
            title: title.into(),
        };
        match index {
            Some(i) if i <= self.doc.blocks.len() => {
                self.doc.blocks.insert(i, toc);
                i
            }
            _ => {
                self.doc.blocks.push(toc);
                self.doc.blocks.len() - 1
            }
        }
    }

    pub fn track_change(
        &mut self,
        block_index: usize,
        kind: RevisionKind,
        author: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<(), String> {
        if block_index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {block_index} out of bounds"));
        }
        if !matches!(self.doc.blocks[block_index], Block::Para(_)) {
            return Err(format!("[CHECK] block {block_index} is not a paragraph"));
        }
        self.snapshot();
        if let Block::Para(p) = &mut self.doc.blocks[block_index] {
            p.runs.push(Run {
                text: text.into(),
                props: CharProps::default(),
                hyperlink: None,
                revision: Some(RevisionInfo {
                    kind,
                    author: author.into(),
                    date: "2026-01-01T00:00:00Z".to_string(),
                }),
            });
        }
        Ok(())
    }

    pub fn accept_revisions(&mut self) -> usize {
        self.snapshot();
        let mut count = 0usize;
        for b in &mut self.doc.blocks {
            if let Block::Para(p) = b {
                let mut next_runs = Vec::with_capacity(p.runs.len());
                for mut r in p.runs.drain(..) {
                    if let Some(rev) = r.revision.take() {
                        count += 1;
                        if rev.kind == RevisionKind::Insert {
                            next_runs.push(r);
                        }
                    } else {
                        next_runs.push(r);
                    }
                }
                p.runs = next_runs;
            }
        }
        count
    }

    pub fn reject_revisions(&mut self) -> usize {
        self.snapshot();
        let mut count = 0usize;
        for b in &mut self.doc.blocks {
            if let Block::Para(p) = b {
                let mut next_runs = Vec::with_capacity(p.runs.len());
                for mut r in p.runs.drain(..) {
                    if let Some(rev) = r.revision.take() {
                        count += 1;
                        if rev.kind == RevisionKind::Delete {
                            next_runs.push(r);
                        }
                    } else {
                        next_runs.push(r);
                    }
                }
                p.runs = next_runs;
            }
        }
        count
    }

    pub fn add_image(
        &mut self,
        filename: impl Into<String>,
        bytes: Vec<u8>,
        width_pt: f32,
        height_pt: f32,
        alt: impl Into<String>,
    ) -> usize {
        self.snapshot();
        let media_id = filename.into();
        self.doc.media.insert(media_id.clone(), bytes);
        self.doc.blocks.push(Block::Image {
            media_id,
            width_pt: width_pt.max(12.0),
            height_pt: height_pt.max(12.0),
            alt: alt.into(),
        });
        self.doc.blocks.len() - 1
    }

    pub fn apply_mail_merge(&mut self, records: &[HashMap<String, String>]) {
        self.snapshot();
        self.doc = self.doc.mail_merge(records);
    }

    pub fn add_equation(&mut self, latex: impl Into<String>) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::Equation {
            latex: latex.into(),
        });
        self.doc.blocks.len() - 1
    }

    pub fn add_endnote(&mut self, block_index: usize, text: impl Into<String>) -> Result<u32, String> {
        if block_index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {block_index} out of bounds"));
        }
        self.snapshot();
        let id = self.next_endnote_id;
        self.next_endnote_id += 1;
        self.doc.endnotes.push(Endnote {
            id,
            block_index,
            text: text.into(),
        });
        Ok(id)
    }

    pub fn add_content_control(
        &mut self,
        tag: impl Into<String>,
        alias: impl Into<String>,
        control_kind: ContentControlKind,
        value: impl Into<String>,
        checked: bool,
        options: Vec<String>,
    ) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::ContentControl {
            tag: tag.into(),
            alias: alias.into(),
            control_kind,
            value: value.into(),
            checked,
            options,
        });
        self.doc.blocks.len() - 1
    }

    pub fn set_protection(&mut self, protection: DocumentProtection) {
        self.snapshot();
        self.doc.protection = protection;
    }

    pub fn set_paragraph_layout(
        &mut self,
        index: usize,
        bidi: Option<bool>,
        drop_cap: Option<bool>,
    ) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        self.snapshot();
        match &mut self.doc.blocks[index] {
            Block::Para(p) => {
                if let Some(b) = bidi {
                    p.props.bidi = b;
                }
                if let Some(d) = drop_cap {
                    p.props.drop_cap = d;
                }
                Ok(())
            }
            _ => Err(format!("[CHECK] block {index} is not a paragraph")),
        }
    }

    pub fn transform_paragraph_case(&mut self, index: usize, case: TextCase) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        self.snapshot();
        match &mut self.doc.blocks[index] {
            Block::Para(p) => {
                for r in &mut p.runs {
                    r.text = transform_case(&r.text, case);
                }
                Ok(())
            }
            _ => Err(format!("[CHECK] block {index} is not a paragraph")),
        }
    }

    pub fn eval_table_formula(
        &mut self,
        index: usize,
        row: usize,
        col: usize,
        formula: &str,
    ) -> Result<f64, String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        let val = match &self.doc.blocks[index] {
            Block::Table(t) => eval_table_formula(t, row, col, formula)?,
            _ => return Err(format!("[CHECK] block {index} is not a table")),
        };
        self.snapshot();
        if let Block::Table(t) = &mut self.doc.blocks[index] {
            if let Some(tr) = t.rows.get_mut(row) {
                if let Some(cell) = tr.cells.get_mut(col) {
                    let formatted = if (val - val.round()).abs() < 1e-9 {
                        format!("{}", val.round() as i64)
                    } else {
                        format!("{val:.2}")
                    };
                    cell.blocks = vec![Block::Para(Paragraph::with_text(formatted))];
                    return Ok(val);
                }
            }
        }
        Err(format!("[CHECK] cell ({row},{col}) out of bounds"))
    }

    pub fn sort_table(&mut self, index: usize, col: usize, ascending: bool) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        if !matches!(self.doc.blocks[index], Block::Table(_)) {
            return Err(format!("[CHECK] block {index} is not a table"));
        }
        self.snapshot();
        if let Block::Table(t) = &mut self.doc.blocks[index] {
            let start = usize::from(t.rows.first().is_some_and(|r| r.is_header));
            if start < t.rows.len() {
                t.rows[start..].sort_by(|a, b| {
                    let sa = a.cells.get(col).map(|c| c.text()).unwrap_or_default();
                    let sb = b.cells.get(col).map(|c| c.text()).unwrap_or_default();
                    let ord = match (sa.trim().parse::<f64>(), sb.trim().parse::<f64>()) {
                        (Ok(na), Ok(nb)) => na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal),
                        _ => sa.cmp(&sb),
                    };
                    if ascending { ord } else { ord.reverse() }
                });
            }
        }
        Ok(())
    }

    pub fn convert_text_to_table(
        &mut self,
        index: usize,
        delimiter: &str,
        has_header: bool,
    ) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        let text = match &self.doc.blocks[index] {
            Block::Para(p) => p.text(),
            _ => return Err(format!("[CHECK] block {index} is not a paragraph")),
        };
        let sep = if delimiter.is_empty() { "\t" } else { delimiter };
        let rows: Vec<TableRow> = text
            .lines()
            .enumerate()
            .map(|(ri, line)| TableRow {
                cells: line.split(sep).map(TableCell::with_text).collect(),
                is_header: has_header && ri == 0,
                cant_split: false,
            })
            .collect();
        self.snapshot();
        self.doc.blocks[index] = Block::Table(Table {
            col_widths_pt: Vec::new(),
            rows,
            style_name: None,
            banded_rows: true,
            border_color: None,
        });
        Ok(())
    }

    pub fn convert_table_to_text(&mut self, index: usize, delimiter: &str) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        let sep = if delimiter.is_empty() { "\t" } else { delimiter };
        let text = match &self.doc.blocks[index] {
            Block::Table(t) => t
                .rows
                .iter()
                .map(|r| {
                    r.cells
                        .iter()
                        .map(|c| c.text())
                        .collect::<Vec<_>>()
                        .join(sep)
                })
                .collect::<Vec<_>>()
                .join("\n"),
            _ => return Err(format!("[CHECK] block {index} is not a table")),
        };
        self.snapshot();
        self.doc.blocks[index] = Block::Para(Paragraph::with_text(text));
        Ok(())
    }

    pub fn add_shape(
        &mut self,
        shape_kind: ShapeKind,
        text: impl Into<String>,
        width_pt: f32,
        height_pt: f32,
        fill_color: Option<String>,
        border_color: Option<String>,
    ) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::Shape {
            shape_kind,
            text: text.into(),
            width_pt,
            height_pt,
            fill_color,
            border_color,
        });
        self.doc.blocks.len() - 1
    }

    pub fn add_citation(&mut self, source: CitationSource) {
        self.snapshot();
        self.doc.citations.push(source);
    }

    pub fn add_bibliography(&mut self, title: impl Into<String>, style: impl Into<String>) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::Bibliography {
            title: title.into(),
            style: style.into(),
        });
        self.doc.blocks.len() - 1
    }

    pub fn define_style(&mut self, style: CustomStyle) {
        self.snapshot();
        if let Some(existing) = self.doc.styles.iter_mut().find(|s| s.id == style.id) {
            *existing = style;
        } else {
            self.doc.styles.push(style);
        }
    }

    pub fn add_section_break(&mut self, section: SectionProps) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::SectionBreak(section));
        self.doc.blocks.len() - 1
    }

    pub fn set_table_cell_style(
        &mut self,
        index: usize,
        row: usize,
        col: usize,
        padding_pt: Option<f32>,
        border_color: Option<String>,
    ) -> Result<(), String> {
        if index >= self.doc.blocks.len() {
            return Err(format!("[CHECK] block index {index} out of bounds"));
        }
        self.snapshot();
        match &mut self.doc.blocks[index] {
            Block::Table(t) => {
                let tr = t
                    .rows
                    .get_mut(row)
                    .ok_or_else(|| format!("[CHECK] row {row} out of bounds"))?;
                let cell = tr
                    .cells
                    .get_mut(col)
                    .ok_or_else(|| format!("[CHECK] col {col} out of bounds"))?;
                if let Some(p) = padding_pt {
                    cell.padding_pt = Some(p);
                }
                if border_color.is_some() {
                    cell.border_color = border_color;
                }
                Ok(())
            }
            _ => Err(format!("[CHECK] block {index} is not a table")),
        }
    }

    pub fn add_field(
        &mut self,
        field_kind: FieldKind,
        target: impl Into<String>,
        label: impl Into<String>,
    ) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::Field {
            field_kind,
            target: target.into(),
            label: label.into(),
        });
        self.doc.blocks.len() - 1
    }

    pub fn add_chart(
        &mut self,
        title: impl Into<String>,
        chart_kind: WordChartKind,
        categories: Vec<String>,
        series: Vec<WordChartSeries>,
    ) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::Chart {
            title: title.into(),
            chart_kind,
            categories,
            series,
        });
        self.doc.blocks.len() - 1
    }

    pub fn add_smart_art(&mut self, layout: SmartArtLayout, items: Vec<String>) -> usize {
        self.snapshot();
        self.doc.blocks.push(Block::SmartArt { layout, items });
        self.doc.blocks.len() - 1
    }

    pub fn add_dictionary_word(&mut self, word: impl Into<String>) {
        let w = word.into().trim().to_string();
        if !w.is_empty() && !self.doc.custom_dictionary.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
            self.snapshot();
            self.doc.custom_dictionary.push(w);
        }
    }

    pub fn append_table_from_strings(&mut self, rows: Vec<Vec<String>>, has_header: bool) -> usize {
        let mut table_rows = Vec::with_capacity(rows.len());
        let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
        for (idx, r) in rows.into_iter().enumerate() {
            let mut cells: Vec<TableCell> = r.into_iter().map(TableCell::with_text).collect();
            while cells.len() < max_cols {
                cells.push(TableCell::default());
            }
            table_rows.push(TableRow {
                cells,
                is_header: has_header && idx == 0,
                cant_split: false,
            });
        }
        let col_w = (self.doc.section.page_width_pt
            - self.doc.section.margin_left_pt
            - self.doc.section.margin_right_pt)
            .max(100.0)
            / (max_cols as f32);
        self.add_table(Table {
            col_widths_pt: vec![col_w; max_cols],
            rows: table_rows,
            style_name: Some("TableGrid".to_string()),
            banded_rows: true,
            border_color: Some("#CBD5E1".to_string()),
        })
    }
}
