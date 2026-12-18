use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PdfPageSize {
    #[default]
    A4,
    Letter,
    Widescreen16x9,
}

impl PdfPageSize {
    pub fn dimensions_pt(self) -> (f32, f32) {
        match self {
            PdfPageSize::A4 => (595.28, 841.89),
            PdfPageSize::Letter => (612.0, 792.0),
            PdfPageSize::Widescreen16x9 => (960.0, 540.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PdfShapeKind {
    #[default]
    Rect,
    Line,
    Circle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PdfChartKind {
    #[default]
    Bar,
    Line,
    Pie,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PdfElement {
    Heading {
        level: u8,
        text: String,
        x_pt: f32,
        y_pt: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    Text {
        text: String,
        x_pt: f32,
        y_pt: f32,
        #[serde(default = "default_font_size")]
        font_size_pt: f32,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_width_pt: Option<f32>,
    },
    Table {
        x_pt: f32,
        y_pt: f32,
        #[serde(default)]
        col_widths_pt: Vec<f32>,
        rows: Vec<Vec<String>>,
        #[serde(default = "default_true")]
        has_header: bool,
    },
    Shape {
        shape: PdfShapeKind,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_color: Option<String>,
        #[serde(default = "default_line_width")]
        line_width_pt: f32,
    },
    Chart {
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        chart_kind: PdfChartKind,
        title: String,
        categories: Vec<String>,
        series: Vec<PdfChartSeries>,
    },
}

fn default_font_size() -> f32 {
    11.0
}

fn default_line_width() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfAnnotation {
    pub x_pt: f32,
    pub y_pt: f32,
    pub text: String,
    #[serde(default)]
    pub author: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfBookmark {
    pub title: String,
    pub page_index: usize,
    #[serde(default = "default_level")]
    pub level: u8,
}

fn default_level() -> u8 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfPage {
    pub width_pt: f32,
    pub height_pt: f32,
    #[serde(default)]
    pub rotation_deg: u16,
    #[serde(default)]
    pub elements: Vec<PdfElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<PdfAnnotation>,
}

impl Default for PdfPage {
    fn default() -> Self {
        let (w, h) = PdfPageSize::A4.dimensions_pt();
        Self {
            width_pt: w,
            height_pt: h,
            rotation_deg: 0,
            elements: Vec::new(),
            header: None,
            footer: None,
            watermark: None,
            annotations: Vec::new(),
        }
    }
}

impl PdfPage {
    pub fn plain_text(&self) -> String {
        let mut lines = Vec::new();
        for el in &self.elements {
            match el {
                PdfElement::Heading { text, .. } | PdfElement::Text { text, .. } => {
                    if !text.is_empty() {
                        lines.push(text.clone());
                    }
                }
                PdfElement::Table { rows, .. } => {
                    for r in rows {
                        lines.push(r.join(" | "));
                    }
                }
                PdfElement::Chart { title, .. } => {
                    lines.push(title.clone());
                }
                PdfElement::Shape { .. } => {}
            }
        }
        lines.join("\n")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PdfStats {
    pub page_count: usize,
    pub word_count: usize,
    pub element_count: usize,
    pub table_count: usize,
    pub chart_count: usize,
    pub bookmark_count: usize,
    pub annotation_count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfDocument {
    pub title: String,
    pub author: String,
    #[serde(default)]
    pub subject: String,
    pub pages: Vec<PdfPage>,
    #[serde(default)]
    pub bookmarks: Vec<PdfBookmark>,
}

impl PdfDocument {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            author: "Arunika".to_string(),
            subject: String::new(),
            pages: Vec::new(),
            bookmarks: Vec::new(),
        }
    }

    pub fn plain_text(&self) -> String {
        self.pages
            .iter()
            .enumerate()
            .map(|(i, p)| format!("--- Page {} ---\n{}", i + 1, p.plain_text()))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub fn to_markdown(&self) -> String {
        let mut out = Vec::new();
        for (i, p) in self.pages.iter().enumerate() {
            let mut sec = vec![format!("## Page {}", i + 1)];
            for el in &p.elements {
                match el {
                    PdfElement::Heading { level, text, .. } => {
                        let hashes = "#".repeat((*level as usize).clamp(1, 6));
                        sec.push(format!("{hashes} {text}"));
                    }
                    PdfElement::Text { text, .. } => sec.push(text.clone()),
                    PdfElement::Table { rows, .. } => {
                        for (ri, r) in rows.iter().enumerate() {
                            sec.push(format!("| {} |", r.join(" | ")));
                            if ri == 0 {
                                let sep = r.iter().map(|_| "---").collect::<Vec<_>>().join(" | ");
                                sec.push(format!("| {sep} |"));
                            }
                        }
                    }
                    PdfElement::Chart { title, .. } => {
                        sec.push(format!("**[Chart: {title}]**"));
                    }
                    PdfElement::Shape { .. } => {}
                }
            }
            out.push(sec.join("\n"));
        }
        out.join("\n\n---\n\n")
    }

    pub fn find_replace(&mut self, find: &str, replace: &str, case_sensitive: bool) -> usize {
        if find.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for p in &mut self.pages {
            for el in &mut p.elements {
                match el {
                    PdfElement::Heading { text, .. } | PdfElement::Text { text, .. } => {
                        let (nt, ct) = replace_text(text, find, replace, case_sensitive);
                        if ct > 0 {
                            *text = nt;
                            count += ct;
                        }
                    }
                    PdfElement::Table { rows, .. } => {
                        for r in rows {
                            for c in r {
                                let (nc, cc) = replace_text(c, find, replace, case_sensitive);
                                if cc > 0 {
                                    *c = nc;
                                    count += cc;
                                }
                            }
                        }
                    }
                    PdfElement::Chart { title, .. } => {
                        let (nt, ct) = replace_text(title, find, replace, case_sensitive);
                        if ct > 0 {
                            *title = nt;
                            count += ct;
                        }
                    }
                    PdfElement::Shape { .. } => {}
                }
            }
        }
        count
    }

    pub fn stats(&self) -> PdfStats {
        let word_count = self.plain_text().split_whitespace().count();
        let mut element_count = 0usize;
        let mut table_count = 0usize;
        let mut chart_count = 0usize;
        let mut annotation_count = 0usize;
        for p in &self.pages {
            element_count += p.elements.len();
            annotation_count += p.annotations.len();
            for el in &p.elements {
                match el {
                    PdfElement::Table { .. } => table_count += 1,
                    PdfElement::Chart { .. } => chart_count += 1,
                    _ => {}
                }
            }
        }
        PdfStats {
            page_count: self.pages.len(),
            word_count,
            element_count,
            table_count,
            chart_count,
            bookmark_count: self.bookmarks.len(),
            annotation_count,
        }
    }
}

fn replace_text(input: &str, find: &str, replace: &str, case_sensitive: bool) -> (String, usize) {
    if case_sensitive {
        let count = input.matches(find).count();
        if count == 0 {
            (input.to_string(), 0)
        } else {
            (input.replace(find, replace), count)
        }
    } else {
        let lower_in = input.to_lowercase();
        let lower_find = find.to_lowercase();
        if lower_find.is_empty() {
            return (input.to_string(), 0);
        }
        let mut out = String::with_capacity(input.len());
        let mut last = 0usize;
        let mut count = 0usize;
        for (idx, _) in lower_in.match_indices(&lower_find) {
            if idx < last {
                continue;
            }
            out.push_str(&input[last..idx]);
            out.push_str(replace);
            last = idx + find.len();
            count += 1;
        }
        out.push_str(&input[last..]);
        (out, count)
    }
}
