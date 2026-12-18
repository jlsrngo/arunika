use crate::engine::DeckEngine;
use crate::model::{
    AnimClass, AnimKind, AnimStart, ChartKind, ChartLegendPos, ChartSeries, ChartTrendline,
    DeckStats, DeckTheme, ShapeKind, SlideAspect, SlideChart, SlideLayout, SlideTransition,
    SmartArtKind, TextAlign, TextRun,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeckRunSpec {
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub font_size_pt: Option<f32>,
    #[serde(default)]
    pub font_family: Option<String>,
}

impl From<DeckRunSpec> for TextRun {
    fn from(r: DeckRunSpec) -> Self {
        Self {
            text: r.text,
            bold: r.bold,
            italic: r.italic,
            underline: r.underline,
            color: r.color,
            font_size_pt: r.font_size_pt,
            font_family: r.font_family,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartSeriesSpec {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DeckIrAction {
    AddSlide {
        title: String,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        background_color: Option<String>,
    },
    RemoveSlide {
        slide_index: usize,
    },
    DuplicateSlide {
        slide_index: usize,
    },
    ReorderSlide {
        from: usize,
        to: usize,
    },
    SetSlideTitle {
        slide_index: usize,
        title: String,
        #[serde(default)]
        subtitle: Option<String>,
    },
    AddTextbox {
        slide_index: usize,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        runs: Option<Vec<DeckRunSpec>>,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_w")]
        w_pt: f32,
        #[serde(default = "default_h")]
        h_pt: f32,
        #[serde(default)]
        align: Option<TextAlign>,
        #[serde(default)]
        fill_color: Option<String>,
        #[serde(default)]
        bullet: bool,
    },
    AddBullets {
        slide_index: usize,
        items: Vec<String>,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_w")]
        w_pt: f32,
        #[serde(default = "default_h")]
        h_pt: f32,
    },
    AddShape {
        slide_index: usize,
        #[serde(default)]
        shape: ShapeKind,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_shape_w")]
        w_pt: f32,
        #[serde(default = "default_shape_h")]
        h_pt: f32,
        #[serde(default)]
        fill_color: Option<String>,
        #[serde(default)]
        line_color: Option<String>,
        #[serde(default)]
        text: String,
    },
    AddTable {
        slide_index: usize,
        rows: Vec<Vec<String>>,
        #[serde(default = "default_true")]
        has_header: bool,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_w")]
        w_pt: f32,
        #[serde(default = "default_table_h")]
        h_pt: f32,
    },
    AddImage {
        slide_index: usize,
        media_id: String,
        bytes: Vec<u8>,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_shape_w")]
        w_pt: f32,
        #[serde(default = "default_shape_h")]
        h_pt: f32,
        #[serde(default)]
        alt: String,
    },
    AddChart {
        slide_index: usize,
        #[serde(default)]
        kind: ChartKind,
        title: String,
        categories: Vec<String>,
        series: Vec<ChartSeriesSpec>,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_w")]
        w_pt: f32,
        #[serde(default = "default_h")]
        h_pt: f32,
        #[serde(default)]
        legend: ChartLegendPos,
        #[serde(default)]
        show_data_labels: bool,
        #[serde(default = "default_true")]
        show_gridlines: bool,
        #[serde(default)]
        x_axis_title: Option<String>,
        #[serde(default)]
        y_axis_title: Option<String>,
        #[serde(default)]
        trendline: Option<ChartTrendline>,
    },
    SetNotes {
        slide_index: usize,
        notes: String,
    },
    SetTransition {
        slide_index: usize,
        transition: SlideTransition,
        #[serde(default)]
        duration_ms: Option<u32>,
        #[serde(default)]
        advance_on_click: Option<bool>,
        #[serde(default)]
        advance_after_ms: Option<u32>,
    },
    AddSmartArt {
        slide_index: usize,
        #[serde(default)]
        smart_kind: SmartArtKind,
        items: Vec<String>,
        #[serde(default = "default_x")]
        x_pt: f32,
        #[serde(default = "default_y")]
        y_pt: f32,
        #[serde(default = "default_w")]
        w_pt: f32,
        #[serde(default = "default_h")]
        h_pt: f32,
    },
    AddAnimation {
        slide_index: usize,
        element_index: usize,
        #[serde(default)]
        kind: AnimKind,
        #[serde(default)]
        class: AnimClass,
        #[serde(default)]
        start: AnimStart,
        #[serde(default)]
        delay_ms: u32,
        #[serde(default = "default_anim_dur")]
        duration_ms: u32,
    },
    SetSection {
        slide_index: usize,
        #[serde(default)]
        section: Option<String>,
    },
    SetLayout {
        slide_index: usize,
        layout: SlideLayout,
    },
    SetBackground {
        slide_index: usize,
        #[serde(default)]
        background_color: Option<String>,
    },
    SetTheme {
        #[serde(default)]
        bg_color: Option<String>,
        #[serde(default)]
        primary_color: Option<String>,
        #[serde(default)]
        accent_color: Option<String>,
        #[serde(default)]
        text_color: Option<String>,
        #[serde(default)]
        font_family: Option<String>,
        #[serde(default)]
        aspect: Option<SlideAspect>,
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

fn default_x() -> f32 {
    48.0
}
fn default_y() -> f32 {
    110.0
}
fn default_w() -> f32 {
    864.0
}
fn default_h() -> f32 {
    360.0
}
fn default_shape_w() -> f32 {
    240.0
}
fn default_shape_h() -> f32 {
    120.0
}
fn default_table_h() -> f32 {
    240.0
}
fn default_true() -> bool {
    true
}
fn default_anim_dur() -> u32 {
    500
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeckIrSummary {
    pub title: String,
    pub slide_count: usize,
    pub element_count: usize,
    pub applied_actions: usize,
    pub stats: DeckStats,
}

pub fn apply_deck_ir(
    engine: &mut DeckEngine,
    actions: &[DeckIrAction],
) -> Result<DeckIrSummary, String> {
    for (idx, action) in actions.iter().enumerate() {
        match action {
            DeckIrAction::AddSlide {
                title,
                subtitle,
                background_color,
            } => {
                engine.add_slide(title, subtitle.clone(), background_color.clone());
            }
            DeckIrAction::RemoveSlide { slide_index } => {
                engine.remove_slide(*slide_index)?;
            }
            DeckIrAction::DuplicateSlide { slide_index } => {
                engine.duplicate_slide(*slide_index)?;
            }
            DeckIrAction::ReorderSlide { from, to } => {
                engine.reorder_slide(*from, *to)?;
            }
            DeckIrAction::SetSlideTitle {
                slide_index,
                title,
                subtitle,
            } => {
                engine.set_slide_title(*slide_index, title, subtitle.clone())?;
            }
            DeckIrAction::AddTextbox {
                slide_index,
                text,
                runs,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                align,
                fill_color,
                bullet,
            } => {
                let para = if let Some(rs) = runs {
                    if rs.is_empty() {
                        return Err(format!("[CHECK] action[{idx}] runs cannot be empty"));
                    }
                    vec![rs.iter().cloned().map(TextRun::from).collect()]
                } else if let Some(t) = text {
                    vec![vec![TextRun::plain(t)]]
                } else {
                    return Err(format!(
                        "[CHECK] action[{idx}] add_textbox requires `text` or `runs`"
                    ));
                };
                engine.add_textbox(
                    *slide_index,
                    *x_pt,
                    *y_pt,
                    *w_pt,
                    *h_pt,
                    para,
                    align.unwrap_or(TextAlign::Left),
                    fill_color.clone(),
                    *bullet,
                )?;
            }
            DeckIrAction::AddBullets {
                slide_index,
                items,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
            } => {
                if items.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] add_bullets requires non-empty `items`"));
                }
                engine.add_bullets(*slide_index, items.clone(), *x_pt, *y_pt, *w_pt, *h_pt)?;
            }
            DeckIrAction::AddShape {
                slide_index,
                shape,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                fill_color,
                line_color,
                text,
            } => {
                engine.add_shape(
                    *slide_index,
                    *shape,
                    *x_pt,
                    *y_pt,
                    *w_pt,
                    *h_pt,
                    fill_color.clone(),
                    line_color.clone(),
                    text.clone(),
                )?;
            }
            DeckIrAction::AddTable {
                slide_index,
                rows,
                has_header,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
            } => {
                engine.add_table(
                    *slide_index,
                    *x_pt,
                    *y_pt,
                    *w_pt,
                    *h_pt,
                    rows.clone(),
                    *has_header,
                )?;
            }
            DeckIrAction::AddImage {
                slide_index,
                media_id,
                bytes,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                alt,
            } => {
                engine.add_image(
                    *slide_index,
                    media_id,
                    bytes.clone(),
                    *x_pt,
                    *y_pt,
                    *w_pt,
                    *h_pt,
                    alt,
                )?;
            }
            DeckIrAction::AddChart {
                slide_index,
                kind,
                title,
                categories,
                series,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                legend,
                show_data_labels,
                show_gridlines,
                x_axis_title,
                y_axis_title,
                trendline,
            } => {
                let s = series
                    .iter()
                    .map(|sr| ChartSeries {
                        name: sr.name.clone(),
                        values: sr.values.clone(),
                    })
                    .collect();
                engine.add_chart_spec(
                    *slide_index,
                    *x_pt,
                    *y_pt,
                    *w_pt,
                    *h_pt,
                    SlideChart {
                        kind: *kind,
                        title: title.clone(),
                        categories: categories.clone(),
                        series: s,
                        legend: *legend,
                        show_data_labels: *show_data_labels,
                        show_gridlines: *show_gridlines,
                        x_axis_title: x_axis_title.clone(),
                        y_axis_title: y_axis_title.clone(),
                        trendline: *trendline,
                    },
                )?;
            }
            DeckIrAction::SetNotes { slide_index, notes } => {
                engine.set_notes(*slide_index, notes)?;
            }
            DeckIrAction::SetTransition {
                slide_index,
                transition,
                duration_ms,
                advance_on_click,
                advance_after_ms,
            } => {
                if duration_ms.is_some() || advance_on_click.is_some() || advance_after_ms.is_some() {
                    engine.set_transition_options(
                        *slide_index,
                        *transition,
                        duration_ms.unwrap_or(700),
                        advance_on_click.unwrap_or(true),
                        *advance_after_ms,
                    )?;
                } else {
                    engine.set_transition(*slide_index, *transition)?;
                }
            }
            DeckIrAction::AddSmartArt {
                slide_index,
                smart_kind,
                items,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
            } => {
                engine.add_smartart(*slide_index, *smart_kind, items.clone(), *x_pt, *y_pt, *w_pt, *h_pt)?;
            }
            DeckIrAction::AddAnimation {
                slide_index,
                element_index,
                kind,
                class,
                start,
                delay_ms,
                duration_ms,
            } => {
                engine.add_animation(
                    *slide_index,
                    *element_index,
                    *kind,
                    *class,
                    *start,
                    *delay_ms,
                    *duration_ms,
                )?;
            }
            DeckIrAction::SetSection { slide_index, section } => {
                engine.set_section(*slide_index, section.clone())?;
            }
            DeckIrAction::SetLayout { slide_index, layout } => {
                engine.set_layout(*slide_index, *layout)?;
            }
            DeckIrAction::SetBackground {
                slide_index,
                background_color,
            } => {
                engine.set_background(*slide_index, background_color.clone())?;
            }
            DeckIrAction::SetTheme {
                bg_color,
                primary_color,
                accent_color,
                text_color,
                font_family,
                aspect,
            } => {
                let mut theme: DeckTheme = engine.doc.theme.clone();
                if let Some(v) = bg_color {
                    theme.bg_color = v.clone();
                }
                if let Some(v) = primary_color {
                    theme.primary_color = v.clone();
                }
                if let Some(v) = accent_color {
                    theme.accent_color = v.clone();
                }
                if let Some(v) = text_color {
                    theme.text_color = v.clone();
                }
                if let Some(v) = font_family {
                    theme.font_family = v.clone();
                }
                engine.set_theme(theme, *aspect);
            }
            DeckIrAction::FindReplace {
                find,
                replace,
                case_sensitive,
            } => {
                if find.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] find_replace requires non-empty `find`"));
                }
                engine.find_replace(find, replace, *case_sensitive);
            }
            DeckIrAction::Undo => {
                engine.undo();
            }
            DeckIrAction::Redo => {
                engine.redo();
            }
        }
    }

    let element_count: usize = engine.doc.slides.iter().map(|s| s.elements.len()).sum();
    Ok(DeckIrSummary {
        title: engine.doc.title.clone(),
        slide_count: engine.doc.slides.len(),
        element_count,
        applied_actions: actions.len(),
        stats: engine.doc.stats(),
    })
}
