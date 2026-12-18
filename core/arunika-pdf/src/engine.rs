use crate::model::{
    PdfAnnotation, PdfBookmark, PdfChartKind, PdfChartSeries, PdfDocument, PdfElement, PdfPage,
    PdfPageSize, PdfShapeKind,
};

#[derive(Clone, Debug)]
pub struct PdfEngine {
    pub doc: PdfDocument,
    undo_stack: Vec<PdfDocument>,
    redo_stack: Vec<PdfDocument>,
}

impl PdfEngine {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            doc: PdfDocument::new(title),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn from_document(doc: PdfDocument) -> Self {
        Self {
            doc,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    fn snapshot(&mut self) {
        self.undo_stack.push(self.doc.clone());
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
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

    pub fn add_page(&mut self, size: PdfPageSize) -> usize {
        self.snapshot();
        let (w, h) = size.dimensions_pt();
        self.doc.pages.push(PdfPage {
            width_pt: w,
            height_pt: h,
            ..Default::default()
        });
        self.doc.pages.len() - 1
    }

    pub fn remove_page(&mut self, page_index: usize) -> Result<(), String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        self.doc.pages.remove(page_index);
        Ok(())
    }

    pub fn rotate_page(&mut self, page_index: usize, rotation_deg: u16) -> Result<(), String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        if !matches!(rotation_deg, 0 | 90 | 180 | 270) {
            return Err(format!("[CHECK] rotation_deg must be 0, 90, 180, or 270 (got {rotation_deg})"));
        }
        self.snapshot();
        self.doc.pages[page_index].rotation_deg = rotation_deg;
        Ok(())
    }

    pub fn add_heading(
        &mut self,
        page_index: usize,
        level: u8,
        text: String,
        x_pt: f32,
        y_pt: f32,
        color: Option<String>,
    ) -> Result<usize, String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        let page = &mut self.doc.pages[page_index];
        page.elements.push(PdfElement::Heading {
            level: level.clamp(1, 6),
            text,
            x_pt,
            y_pt,
            color,
        });
        Ok(page.elements.len() - 1)
    }

    pub fn add_text(
        &mut self,
        page_index: usize,
        text: String,
        x_pt: f32,
        y_pt: f32,
        font_size_pt: f32,
        bold: bool,
        italic: bool,
        color: Option<String>,
        max_width_pt: Option<f32>,
    ) -> Result<usize, String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        let page = &mut self.doc.pages[page_index];
        page.elements.push(PdfElement::Text {
            text,
            x_pt,
            y_pt,
            font_size_pt: font_size_pt.max(6.0),
            bold,
            italic,
            color,
            max_width_pt,
        });
        Ok(page.elements.len() - 1)
    }

    pub fn add_table(
        &mut self,
        page_index: usize,
        x_pt: f32,
        y_pt: f32,
        col_widths_pt: Vec<f32>,
        rows: Vec<Vec<String>>,
        has_header: bool,
    ) -> Result<usize, String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        if rows.is_empty() {
            return Err("[CHECK] add_table requires non-empty rows".to_string());
        }
        self.snapshot();
        let page = &mut self.doc.pages[page_index];
        page.elements.push(PdfElement::Table {
            x_pt,
            y_pt,
            col_widths_pt,
            rows,
            has_header,
        });
        Ok(page.elements.len() - 1)
    }

    pub fn add_shape(
        &mut self,
        page_index: usize,
        shape: PdfShapeKind,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        fill_color: Option<String>,
        stroke_color: Option<String>,
        line_width_pt: f32,
    ) -> Result<usize, String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        let page = &mut self.doc.pages[page_index];
        page.elements.push(PdfElement::Shape {
            shape,
            x_pt,
            y_pt,
            w_pt: w_pt.max(1.0),
            h_pt: h_pt.max(1.0),
            fill_color,
            stroke_color,
            line_width_pt: line_width_pt.max(0.25),
        });
        Ok(page.elements.len() - 1)
    }

    pub fn add_chart(
        &mut self,
        page_index: usize,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        chart_kind: PdfChartKind,
        title: String,
        categories: Vec<String>,
        series: Vec<PdfChartSeries>,
    ) -> Result<usize, String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        if series.is_empty() {
            return Err("[CHECK] add_chart requires non-empty series".to_string());
        }
        self.snapshot();
        let page = &mut self.doc.pages[page_index];
        page.elements.push(PdfElement::Chart {
            x_pt,
            y_pt,
            w_pt: w_pt.max(120.0),
            h_pt: h_pt.max(90.0),
            chart_kind,
            title,
            categories,
            series,
        });
        Ok(page.elements.len() - 1)
    }

    pub fn add_annotation(
        &mut self,
        page_index: usize,
        x_pt: f32,
        y_pt: f32,
        text: String,
        author: String,
    ) -> Result<(), String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        self.doc.pages[page_index].annotations.push(PdfAnnotation {
            x_pt,
            y_pt,
            text,
            author,
        });
        Ok(())
    }

    pub fn set_watermark(&mut self, page_index: usize, watermark: Option<String>) -> Result<(), String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        self.doc.pages[page_index].watermark = watermark;
        Ok(())
    }

    pub fn set_header_footer(
        &mut self,
        page_index: usize,
        header: Option<String>,
        footer: Option<String>,
    ) -> Result<(), String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        let p = &mut self.doc.pages[page_index];
        if header.is_some() {
            p.header = header;
        }
        if footer.is_some() {
            p.footer = footer;
        }
        Ok(())
    }

    pub fn add_bookmark(&mut self, title: String, page_index: usize, level: u8) -> Result<(), String> {
        if page_index >= self.doc.pages.len() {
            return Err(format!("[CHECK] page index {page_index} out of bounds"));
        }
        self.snapshot();
        self.doc.bookmarks.push(PdfBookmark {
            title,
            page_index,
            level: level.clamp(1, 6),
        });
        Ok(())
    }

    pub fn merge_document(&mut self, other: PdfDocument) {
        self.snapshot();
        let base_pages = self.doc.pages.len();
        self.doc.pages.extend(other.pages);
        for mut b in other.bookmarks {
            b.page_index += base_pages;
            self.doc.bookmarks.push(b);
        }
    }

    pub fn find_replace(&mut self, find: &str, replace: &str, case_sensitive: bool) -> usize {
        self.snapshot();
        self.doc.find_replace(find, replace, case_sensitive)
    }
}
