use crate::engine::PdfEngine;
use crate::model::{PdfChartKind, PdfChartSeries, PdfPageSize, PdfShapeKind, PdfStats};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfChartSeriesSpec {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PdfIrAction {
    AddPage {
        #[serde(default)]
        size: PdfPageSize,
    },
    RemovePage {
        page_index: usize,
    },
    RotatePage {
        page_index: usize,
        rotation_deg: u16,
    },
    AddHeading {
        page_index: usize,
        #[serde(default = "default_level")]
        level: u8,
        text: String,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default)]
        color: Option<String>,
    },
    AddText {
        page_index: usize,
        text: String,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_font_size")]
        font_size_pt: f32,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        max_width_pt: Option<f32>,
    },
    AddTable {
        page_index: usize,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default)]
        col_widths_pt: Vec<f32>,
        rows: Vec<Vec<String>>,
        #[serde(default = "default_true")]
        has_header: bool,
    },
    AddShape {
        page_index: usize,
        #[serde(default)]
        shape: PdfShapeKind,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_w")]
        w_pt: f32,
        #[serde(default = "default_h")]
        h_pt: f32,
        #[serde(default)]
        fill_color: Option<String>,
        #[serde(default)]
        stroke_color: Option<String>,
        #[serde(default = "default_lw")]
        line_width_pt: f32,
    },
    AddChart {
        page_index: usize,
        #[serde(default)]
        chart_kind: PdfChartKind,
        title: String,
        #[serde(default)]
        categories: Vec<String>,
        series: Vec<PdfChartSeriesSpec>,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_chart_w")]
        w_pt: f32,
        #[serde(default = "default_chart_h")]
        h_pt: f32,
    },
    AddAnnotation {
        page_index: usize,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        text: String,
        #[serde(default = "default_author")]
        author: String,
    },
    SetWatermark {
        page_index: usize,
        #[serde(default)]
        watermark: Option<String>,
    },
    SetHeaderFooter {
        page_index: usize,
        #[serde(default)]
        header: Option<String>,
        #[serde(default)]
        footer: Option<String>,
    },
    AddBookmark {
        title: String,
        page_index: usize,
        #[serde(default = "default_level")]
        level: u8,
    },
    FindReplace {
        find: String,
        replace: String,
        #[serde(default)]
        case_sensitive: bool,
    },
    Undo,
    Redo,
}

fn default_level() -> u8 {
    1
}
fn default_x() -> f32 {
    54.0
}
fn default_y() -> f32 {
    56.0
}
fn default_font_size() -> f32 {
    11.0
}
fn default_w() -> f32 {
    180.0
}
fn default_h() -> f32 {
    80.0
}
fn default_lw() -> f32 {
    1.0
}
fn default_chart_w() -> f32 {
    420.0
}
fn default_chart_h() -> f32 {
    200.0
}
fn default_true() -> bool {
    true
}
fn default_author() -> String {
    "Arunika".to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfIrSummary {
    pub title: String,
    pub page_count: usize,
    pub applied_actions: usize,
    pub stats: PdfStats,
}

pub fn apply_pdf_ir(engine: &mut PdfEngine, actions: &[PdfIrAction]) -> Result<PdfIrSummary, String> {
    for (idx, action) in actions.iter().enumerate() {
        match action {
            PdfIrAction::AddPage { size } => {
                engine.add_page(*size);
            }
            PdfIrAction::RemovePage { page_index } => {
                engine.remove_page(*page_index)?;
            }
            PdfIrAction::RotatePage {
                page_index,
                rotation_deg,
            } => {
                engine.rotate_page(*page_index, *rotation_deg)?;
            }
            PdfIrAction::AddHeading {
                page_index,
                level,
                text,
                x_pt,
                y_pt,
                color,
            } => {
                engine.add_heading(*page_index, *level, text.clone(), *x_pt, *y_pt, color.clone())?;
            }
            PdfIrAction::AddText {
                page_index,
                text,
                x_pt,
                y_pt,
                font_size_pt,
                bold,
                italic,
                color,
                max_width_pt,
            } => {
                engine.add_text(
                    *page_index,
                    text.clone(),
                    *x_pt,
                    *y_pt,
                    *font_size_pt,
                    *bold,
                    *italic,
                    color.clone(),
                    *max_width_pt,
                )?;
            }
            PdfIrAction::AddTable {
                page_index,
                x_pt,
                y_pt,
                col_widths_pt,
                rows,
                has_header,
            } => {
                engine.add_table(
                    *page_index,
                    *x_pt,
                    *y_pt,
                    col_widths_pt.clone(),
                    rows.clone(),
                    *has_header,
                )?;
            }
            PdfIrAction::AddShape {
                page_index,
                shape,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                fill_color,
                stroke_color,
                line_width_pt,
            } => {
                engine.add_shape(
                    *page_index,
                    *shape,
                    *x_pt,
                    *y_pt,
                    *w_pt,
                    *h_pt,
                    fill_color.clone(),
                    stroke_color.clone(),
                    *line_width_pt,
                )?;
            }
            PdfIrAction::AddChart {
                page_index,
                chart_kind,
                title,
                categories,
                series,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
            } => {
                let s = series
                    .iter()
                    .map(|sr| PdfChartSeries {
                        name: sr.name.clone(),
                        values: sr.values.clone(),
                    })
                    .collect();
                engine.add_chart(
                    *page_index,
                    *x_pt,
                    *y_pt,
                    *w_pt,
                    *h_pt,
                    *chart_kind,
                    title.clone(),
                    categories.clone(),
                    s,
                )?;
            }
            PdfIrAction::AddAnnotation {
                page_index,
                x_pt,
                y_pt,
                text,
                author,
            } => {
                engine.add_annotation(*page_index, *x_pt, *y_pt, text.clone(), author.clone())?;
            }
            PdfIrAction::SetWatermark {
                page_index,
                watermark,
            } => {
                engine.set_watermark(*page_index, watermark.clone())?;
            }
            PdfIrAction::SetHeaderFooter {
                page_index,
                header,
                footer,
            } => {
                engine.set_header_footer(*page_index, header.clone(), footer.clone())?;
            }
            PdfIrAction::AddBookmark {
                title,
                page_index,
                level,
            } => {
                engine.add_bookmark(title.clone(), *page_index, *level)?;
            }
            PdfIrAction::FindReplace {
                find,
                replace,
                case_sensitive,
            } => {
                engine.find_replace(find, replace, *case_sensitive);
            }
            PdfIrAction::Undo => {
                if !engine.undo() {
                    return Err(format!("[CHECK] action {idx}: nothing to undo"));
                }
            }
            PdfIrAction::Redo => {
                if !engine.redo() {
                    return Err(format!("[CHECK] action {idx}: nothing to redo"));
                }
            }
        }
    }

    Ok(PdfIrSummary {
        title: engine.doc.title.clone(),
        page_count: engine.doc.pages.len(),
        applied_actions: actions.len(),
        stats: engine.doc.stats(),
    })
}
