use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SlideAspect {
    #[default]
    Widescreen16x9,
    Standard4x3,
}

impl SlideAspect {
    pub fn dimensions_pt(self) -> (f32, f32) {
        match self {
            SlideAspect::Widescreen16x9 => (960.0, 540.0),
            SlideAspect::Standard4x3 => (720.0, 540.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    #[default]
    Rect,
    RoundRect,
    Ellipse,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SlideTransition {
    #[default]
    None,
    Fade,
    Push,
    Wipe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    #[default]
    Column,
    StackedColumn,
    PercentColumn,
    Bar,
    StackedBar,
    PercentBar,
    Line,
    LineMarkers,
    StackedLine,
    Area,
    StackedArea,
    Pie,
    Doughnut,
    Scatter,
    Bubble,
    Radar,
    FilledRadar,
    Stock,
    Surface,
    Histogram,
    Pareto,
    BoxWhisker,
    Waterfall,
    Funnel,
    Treemap,
    Sunburst,
    Combo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChartLegendPos {
    None,
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartTrendline {
    Linear,
    Exponential,
    Polynomial,
    MovingAverage,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct TextRun {
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
}

impl TextRun {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlideChart {
    pub kind: ChartKind,
    pub title: String,
    pub categories: Vec<String>,
    pub series: Vec<ChartSeries>,
    #[serde(default)]
    pub legend: ChartLegendPos,
    #[serde(default)]
    pub show_data_labels: bool,
    #[serde(default = "default_true")]
    pub show_gridlines: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trendline: Option<ChartTrendline>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SlideElement {
    TextBox {
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        paragraphs: Vec<Vec<TextRun>>,
        #[serde(default)]
        align: TextAlign,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_color: Option<String>,
        #[serde(default)]
        bullet: bool,
    },
    Shape {
        shape: ShapeKind,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_color: Option<String>,
        #[serde(default)]
        text: String,
    },
    Table {
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        rows: Vec<Vec<String>>,
        #[serde(default = "default_true")]
        has_header: bool,
    },
    Image {
        media_id: String,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        #[serde(default)]
        alt: String,
    },
    Chart {
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        chart: SlideChart,
    },
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeckTheme {
    pub bg_color: String,
    pub primary_color: String,
    pub accent_color: String,
    pub text_color: String,
    pub font_family: String,
}

impl Default for DeckTheme {
    fn default() -> Self {
        Self {
            bg_color: "#FFFFFF".to_string(),
            primary_color: "#0F172A".to_string(),
            accent_color: "#2563EB".to_string(),
            text_color: "#1E293B".to_string(),
            font_family: "Calibri".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Slide {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(default)]
    pub elements: Vec<SlideElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default)]
    pub transition: SlideTransition,
    #[serde(default)]
    pub hidden: bool,
}

impl Slide {
    pub fn plain_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.title.is_empty() {
            lines.push(self.title.clone());
        }
        if let Some(sub) = &self.subtitle {
            if !sub.is_empty() {
                lines.push(sub.clone());
            }
        }
        for el in &self.elements {
            match el {
                SlideElement::TextBox { paragraphs, .. } => {
                    for p in paragraphs {
                        let t: String = p.iter().map(|r| r.text.as_str()).collect();
                        if !t.is_empty() {
                            lines.push(t);
                        }
                    }
                }
                SlideElement::Shape { text, .. } => {
                    if !text.is_empty() {
                        lines.push(text.clone());
                    }
                }
                SlideElement::Table { rows, .. } => {
                    for r in rows {
                        lines.push(r.join(" | "));
                    }
                }
                SlideElement::Chart { chart, .. } => {
                    lines.push(chart.title.clone());
                }
                SlideElement::Image { alt, .. } => {
                    if !alt.is_empty() {
                        lines.push(alt.clone());
                    }
                }
            }
        }
        lines.join("\n")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeckDocument {
    pub title: String,
    pub author: String,
    pub aspect: SlideAspect,
    pub theme: DeckTheme,
    pub slides: Vec<Slide>,
    #[serde(default)]
    pub media: BTreeMap<String, Vec<u8>>,
}

impl DeckDocument {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            author: "Arunika".to_string(),
            aspect: SlideAspect::Widescreen16x9,
            theme: DeckTheme::default(),
            slides: Vec::new(),
            media: BTreeMap::new(),
        }
    }

    pub fn plain_text(&self) -> String {
        self.slides
            .iter()
            .enumerate()
            .map(|(i, s)| format!("--- Slide {} ---\n{}", i + 1, s.plain_text()))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub fn to_markdown(&self) -> String {
        let mut out = Vec::new();
        for (i, s) in self.slides.iter().enumerate() {
            let mut sec = Vec::new();
            let heading = if s.title.is_empty() {
                format!("## Slide {}", i + 1)
            } else {
                format!("## {}", s.title)
            };
            sec.push(heading);
            if let Some(sub) = &s.subtitle {
                if !sub.is_empty() {
                    sec.push(format!("*{sub}*"));
                }
            }
            for el in &s.elements {
                match el {
                    SlideElement::TextBox {
                        paragraphs, bullet, ..
                    } => {
                        for p in paragraphs {
                            let t: String = p.iter().map(|r| r.text.as_str()).collect();
                            if *bullet {
                                sec.push(format!("- {t}"));
                            } else {
                                sec.push(t);
                            }
                        }
                    }
                    SlideElement::Shape { text, .. } => {
                        if !text.is_empty() {
                            sec.push(format!("> {text}"));
                        }
                    }
                    SlideElement::Table { rows, .. } => {
                        for (ri, r) in rows.iter().enumerate() {
                            sec.push(format!("| {} |", r.join(" | ")));
                            if ri == 0 {
                                let sep = r.iter().map(|_| "---").collect::<Vec<_>>().join(" | ");
                                sec.push(format!("| {sep} |"));
                            }
                        }
                    }
                    SlideElement::Chart { chart, .. } => {
                        sec.push(format!("**[Chart: {}]**", chart.title));
                    }
                    SlideElement::Image { alt, media_id, .. } => {
                        sec.push(format!("![{alt}]({media_id})"));
                    }
                }
            }
            if let Some(notes) = &s.notes {
                if !notes.is_empty() {
                    sec.push(format!("Notes: {notes}"));
                }
            }
            out.push(sec.join("\n"));
        }
        out.join("\n\n---\n\n")
    }

    pub fn to_html(&self) -> String {
        let mut html = format!(
            "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{}</title></head><body>",
            escape_html(&self.title)
        );
        for (i, s) in self.slides.iter().enumerate() {
            html.push_str(&format!("<section data-slide=\"{}\">", i + 1));
            if !s.title.is_empty() {
                html.push_str(&format!("<h2>{}</h2>", escape_html(&s.title)));
            }
            if let Some(sub) = &s.subtitle {
                html.push_str(&format!("<p><em>{}</em></p>", escape_html(sub)));
            }
            for el in &s.elements {
                match el {
                    SlideElement::TextBox {
                        paragraphs, bullet, ..
                    } => {
                        if *bullet {
                            html.push_str("<ul>");
                            for p in paragraphs {
                                let t: String = p.iter().map(|r| r.text.as_str()).collect();
                                html.push_str(&format!("<li>{}</li>", escape_html(&t)));
                            }
                            html.push_str("</ul>");
                        } else {
                            for p in paragraphs {
                                let t: String = p.iter().map(|r| r.text.as_str()).collect();
                                html.push_str(&format!("<p>{}</p>", escape_html(&t)));
                            }
                        }
                    }
                    SlideElement::Table { rows, .. } => {
                        html.push_str("<table border=\"1\">");
                        for r in rows {
                            html.push_str("<tr>");
                            for c in r {
                                html.push_str(&format!("<td>{}</td>", escape_html(c)));
                            }
                            html.push_str("</tr>");
                        }
                        html.push_str("</table>");
                    }
                    SlideElement::Shape { text, .. } => {
                        if !text.is_empty() {
                            html.push_str(&format!("<div>{}</div>", escape_html(text)));
                        }
                    }
                    SlideElement::Chart { chart, .. } => {
                        html.push_str(&format!("<div>[Chart: {}]</div>", escape_html(&chart.title)));
                    }
                    SlideElement::Image { alt, .. } => {
                        html.push_str(&format!("<div>[Image: {}]</div>", escape_html(alt)));
                    }
                }
            }
            html.push_str("</section>");
        }
        html.push_str("</body></html>");
        html
    }

    pub fn find_replace(&mut self, find: &str, replace: &str, case_sensitive: bool) -> usize {
        if find.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for s in &mut self.slides {
            let (nt, ct) = replace_text(&s.title, find, replace, case_sensitive);
            if ct > 0 {
                s.title = nt;
                count += ct;
            }
            if let Some(sub) = &mut s.subtitle {
                let (ns, cs) = replace_text(sub, find, replace, case_sensitive);
                if cs > 0 {
                    *sub = ns;
                    count += cs;
                }
            }
            for el in &mut s.elements {
                match el {
                    SlideElement::TextBox { paragraphs, .. } => {
                        for p in paragraphs {
                            for r in p {
                                let (nr, cr) = replace_text(&r.text, find, replace, case_sensitive);
                                if cr > 0 {
                                    r.text = nr;
                                    count += cr;
                                }
                            }
                        }
                    }
                    SlideElement::Shape { text, .. } => {
                        let (nt, ct) = replace_text(text, find, replace, case_sensitive);
                        if ct > 0 {
                            *text = nt;
                            count += ct;
                        }
                    }
                    SlideElement::Table { rows, .. } => {
                        for row in rows {
                            for cell in row {
                                let (nc, cc) = replace_text(cell, find, replace, case_sensitive);
                                if cc > 0 {
                                    *cell = nc;
                                    count += cc;
                                }
                            }
                        }
                    }
                    SlideElement::Chart { chart, .. } => {
                        let (nc, cc) = replace_text(&chart.title, find, replace, case_sensitive);
                        if cc > 0 {
                            chart.title = nc;
                            count += cc;
                        }
                    }
                    SlideElement::Image { .. } => {}
                }
            }
        }
        count
    }
}

fn replace_text(input: &str, find: &str, replace: &str, case_sensitive: bool) -> (String, usize) {
    if case_sensitive {
        let count = input.matches(find).count();
        (input.replace(find, replace), count)
    } else {
        let lower_in = input.to_lowercase();
        let lower_find = find.to_lowercase();
        if lower_find.is_empty() {
            return (input.to_string(), 0);
        }
        let mut out = String::with_capacity(input.len());
        let mut pos = 0usize;
        let mut count = 0usize;
        while let Some(off) = lower_in[pos..].find(&lower_find) {
            let abs = pos + off;
            out.push_str(&input[pos..abs]);
            out.push_str(replace);
            pos = abs + find.len();
            count += 1;
        }
        out.push_str(&input[pos..]);
        (out, count)
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
