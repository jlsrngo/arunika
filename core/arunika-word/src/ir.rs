use crate::engine::WordEngine;
use crate::model::{
    Align, Block, CharProps, CitationSource, ContentControlKind, CustomStyle, DocumentProtection,
    FieldKind, ListKind, PageOrientation, ParaProps, RevisionKind, Run, SectionBreakType,
    SectionProps, ShapeKind, SmartArtLayout, TextCase, WordChartKind, WordChartSeries,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunSpec {
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strike: bool,
    #[serde(default)]
    pub superscript: bool,
    #[serde(default)]
    pub subscript: bool,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_size_pt: Option<f32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub highlight: Option<String>,
    #[serde(default)]
    pub hyperlink: Option<String>,
}

impl From<RunSpec> for Run {
    fn from(r: RunSpec) -> Self {
        Self {
            text: r.text,
            props: CharProps {
                bold: r.bold,
                italic: r.italic,
                underline: r.underline,
                strike: r.strike,
                superscript: r.superscript,
                subscript: r.subscript,
                font_family: r.font_family,
                font_size_pt: r.font_size_pt,
                color: r.color,
                highlight: r.highlight,
            },
            hyperlink: r.hyperlink,
            revision: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum WordIrAction {
    AddParagraph {
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        runs: Option<Vec<RunSpec>>,
        #[serde(default)]
        style_id: Option<String>,
        #[serde(default)]
        align: Option<Align>,
        #[serde(default)]
        space_before_pt: Option<f32>,
        #[serde(default)]
        space_after_pt: Option<f32>,
        #[serde(default)]
        line_spacing: Option<f32>,
        #[serde(default)]
        indent_left_pt: Option<f32>,
        #[serde(default)]
        indent_first_pt: Option<f32>,
        #[serde(default)]
        page_break_before: bool,
        #[serde(default)]
        keep_with_next: bool,
        #[serde(default)]
        shading: Option<String>,
        #[serde(default)]
        border_bottom: bool,
        #[serde(default)]
        bookmark: Option<String>,
    },
    SetParagraph {
        index: usize,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        runs: Option<Vec<RunSpec>>,
        #[serde(default)]
        align: Option<Align>,
        #[serde(default)]
        style_id: Option<String>,
    },
    FormatRuns {
        index: usize,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        underline: bool,
        #[serde(default)]
        strike: bool,
        #[serde(default)]
        font_family: Option<String>,
        #[serde(default)]
        font_size_pt: Option<f32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        highlight: Option<String>,
    },
    RemoveBlock {
        index: usize,
    },
    AddHeading {
        level: u8,
        text: String,
    },
    AddList {
        kind: ListKind,
        items: Vec<String>,
        #[serde(default)]
        level: u8,
    },
    AddTable {
        rows: Vec<Vec<String>>,
        #[serde(default = "default_true")]
        has_header: bool,
    },
    SetTableCell {
        index: usize,
        row: usize,
        col: usize,
        text: String,
        #[serde(default)]
        shading: Option<String>,
    },
    MergeTableCells {
        index: usize,
        r1: usize,
        c1: usize,
        r2: usize,
        c2: usize,
    },
    AddPageBreak,
    SetSection {
        #[serde(default)]
        orientation: Option<PageOrientation>,
        #[serde(default)]
        page_width_pt: Option<f32>,
        #[serde(default)]
        page_height_pt: Option<f32>,
        #[serde(default)]
        margin_top_pt: Option<f32>,
        #[serde(default)]
        margin_bottom_pt: Option<f32>,
        #[serde(default)]
        margin_left_pt: Option<f32>,
        #[serde(default)]
        margin_right_pt: Option<f32>,
        #[serde(default)]
        columns: Option<u16>,
        #[serde(default)]
        header_text: Option<String>,
        #[serde(default)]
        footer_text: Option<String>,
        #[serde(default)]
        page_numbers: Option<bool>,
        #[serde(default)]
        watermark: Option<String>,
        #[serde(default)]
        line_numbering: Option<bool>,
        #[serde(default)]
        page_border_color: Option<String>,
        #[serde(default)]
        break_type: Option<SectionBreakType>,
    },
    AddComment {
        index: usize,
        author: String,
        text: String,
    },
    AddFootnote {
        index: usize,
        text: String,
    },
    FindReplace {
        find: String,
        replace: String,
        #[serde(default)]
        case_sensitive: bool,
    },
    AddToc {
        #[serde(default = "default_toc_title")]
        title: String,
        #[serde(default)]
        index: Option<usize>,
    },
    TrackChange {
        index: usize,
        kind: RevisionKind,
        author: String,
        text: String,
    },
    AcceptRevisions,
    RejectRevisions,
    AddImage {
        media_id: String,
        bytes: Vec<u8>,
        width_pt: f32,
        height_pt: f32,
        #[serde(default)]
        alt: String,
    },
    MailMerge {
        records: Vec<HashMap<String, String>>,
    },
    AddEquation {
        latex: String,
    },
    AddEndnote {
        block_index: usize,
        text: String,
    },
    AddContentControl {
        tag: String,
        #[serde(default)]
        alias: String,
        #[serde(default)]
        control_kind: ContentControlKind,
        #[serde(default)]
        value: String,
        #[serde(default)]
        checked: bool,
        #[serde(default)]
        options: Vec<String>,
    },
    SetProtection {
        protection: DocumentProtection,
    },
    SetParagraphLayout {
        index: usize,
        #[serde(default)]
        bidi: Option<bool>,
        #[serde(default)]
        drop_cap: Option<bool>,
    },
    TransformCase {
        index: usize,
        case: TextCase,
    },
    EvalTableFormula {
        index: usize,
        row: usize,
        col: usize,
        formula: String,
    },
    SortTable {
        index: usize,
        col: usize,
        #[serde(default = "default_true")]
        ascending: bool,
    },
    ConvertTextToTable {
        index: usize,
        #[serde(default)]
        delimiter: String,
        #[serde(default)]
        has_header: bool,
    },
    ConvertTableToText {
        index: usize,
        #[serde(default)]
        delimiter: String,
    },
    AddShape {
        #[serde(default)]
        shape_kind: ShapeKind,
        #[serde(default)]
        text: String,
        #[serde(default = "default_shape_w")]
        width_pt: f32,
        #[serde(default = "default_shape_h")]
        height_pt: f32,
        #[serde(default)]
        fill_color: Option<String>,
        #[serde(default)]
        border_color: Option<String>,
    },
    AddCitation {
        id: String,
        author: String,
        title: String,
        year: String,
        #[serde(default)]
        publisher: String,
    },
    AddBibliography {
        #[serde(default = "default_bib_title")]
        title: String,
        #[serde(default = "default_bib_style")]
        style: String,
    },
    DefineStyle {
        id: String,
        name: String,
        #[serde(default)]
        based_on: Option<String>,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        font_size_pt: Option<f32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        space_after_pt: Option<f32>,
    },
    AddSectionBreak {
        #[serde(default)]
        orientation: Option<PageOrientation>,
        #[serde(default)]
        columns: Option<u16>,
        #[serde(default)]
        break_type: Option<SectionBreakType>,
        #[serde(default)]
        different_first_page: Option<bool>,
        #[serde(default)]
        different_odd_even: Option<bool>,
    },
    SetTableCellStyle {
        index: usize,
        row: usize,
        col: usize,
        #[serde(default)]
        padding_pt: Option<f32>,
        #[serde(default)]
        border_color: Option<String>,
    },
    AddField {
        #[serde(default)]
        field_kind: FieldKind,
        #[serde(default)]
        target: String,
        #[serde(default)]
        label: String,
    },
    AddChart {
        title: String,
        #[serde(default)]
        chart_kind: WordChartKind,
        #[serde(default)]
        categories: Vec<String>,
        #[serde(default)]
        series: Vec<WordChartSeries>,
    },
    AddSmartArt {
        #[serde(default)]
        layout: SmartArtLayout,
        #[serde(default)]
        items: Vec<String>,
    },
    AddDictionaryWord {
        word: String,
    },
    Undo,
    Redo,
}

fn default_toc_title() -> String {
    "Table of Contents".to_string()
}

fn default_true() -> bool {
    true
}

fn default_shape_w() -> f32 {
    180.0
}

fn default_shape_h() -> f32 {
    72.0
}

fn default_bib_title() -> String {
    "References".to_string()
}

fn default_bib_style() -> String {
    "APA".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WordIrRequest {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub actions: Vec<WordIrAction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WordIrSummary {
    pub title: String,
    pub block_count: usize,
    pub paragraph_count: usize,
    pub table_count: usize,
    pub word_count: usize,
    pub char_count: usize,
    pub comment_count: usize,
    pub footnote_count: usize,
    pub applied_actions: usize,
}

pub fn apply_word_ir(engine: &mut WordEngine, actions: &[WordIrAction]) -> Result<WordIrSummary, String> {
    let mut applied = 0usize;
    for (idx, act) in actions.iter().enumerate() {
        match act {
            WordIrAction::AddParagraph {
                text,
                runs,
                style_id,
                align,
                space_before_pt,
                space_after_pt,
                line_spacing,
                indent_left_pt,
                indent_first_pt,
                page_break_before,
                keep_with_next,
                shading,
                border_bottom,
                bookmark,
            } => {
                let run_vec = if let Some(rs) = runs {
                    rs.iter().cloned().map(Run::from).collect()
                } else if let Some(t) = text {
                    vec![Run::plain(t)]
                } else {
                    return Err(format!("[CHECK] action[{idx}] add_paragraph requires `text` or `runs`"));
                };
                let props = ParaProps {
                    style_id: style_id.clone(),
                    align: align.unwrap_or_default(),
                    space_before_pt: *space_before_pt,
                    space_after_pt: *space_after_pt,
                    line_spacing: *line_spacing,
                    indent_left_pt: *indent_left_pt,
                    indent_first_pt: *indent_first_pt,
                    page_break_before: *page_break_before,
                    keep_with_next: *keep_with_next,
                    list_kind: None,
                    list_level: 0,
                    shading: shading.clone(),
                    border_bottom: *border_bottom,
                    ..ParaProps::default()
                };
                engine.add_paragraph(run_vec, props, bookmark.clone());
            }
            WordIrAction::SetParagraph {
                index,
                text,
                runs,
                align,
                style_id,
            } => {
                let run_vec = if let Some(rs) = runs {
                    rs.iter().cloned().map(Run::from).collect()
                } else if let Some(t) = text {
                    vec![Run::plain(t)]
                } else {
                    return Err(format!("[CHECK] action[{idx}] set_paragraph requires `text` or `runs`"));
                };
                let existing_props = match engine.doc.blocks.get(*index) {
                    Some(Block::Para(p)) => p.props.clone(),
                    _ => ParaProps::default(),
                };
                let mut next_props = existing_props;
                if let Some(a) = align {
                    next_props.align = *a;
                }
                if style_id.is_some() {
                    next_props.style_id = style_id.clone();
                }
                engine.set_paragraph(*index, run_vec, Some(next_props))?;
            }
            WordIrAction::FormatRuns {
                index,
                bold,
                italic,
                underline,
                strike,
                font_family,
                font_size_pt,
                color,
                highlight,
            } => {
                engine.format_runs(
                    *index,
                    CharProps {
                        bold: *bold,
                        italic: *italic,
                        underline: *underline,
                        strike: *strike,
                        superscript: false,
                        subscript: false,
                        font_family: font_family.clone(),
                        font_size_pt: *font_size_pt,
                        color: color.clone(),
                        highlight: highlight.clone(),
                    },
                )?;
            }
            WordIrAction::RemoveBlock { index } => {
                engine.remove_block(*index)?;
            }
            WordIrAction::AddHeading { level, text } => {
                if *level > 6 {
                    return Err(format!("[CHECK] action[{idx}] heading level must be 0..=6"));
                }
                engine.add_heading(*level, text);
            }
            WordIrAction::AddList { kind, items, level } => {
                if items.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] add_list requires non-empty `items`"));
                }
                for item in items {
                    engine.add_list_item(*kind, *level, item);
                }
            }
            WordIrAction::AddTable { rows, has_header } => {
                if rows.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] add_table requires non-empty `rows`"));
                }
                engine.append_table_from_strings(rows.clone(), *has_header);
            }
            WordIrAction::SetTableCell {
                index,
                row,
                col,
                text,
                shading,
            } => {
                engine.set_table_cell(*index, *row, *col, text.clone(), shading.clone())?;
            }
            WordIrAction::MergeTableCells {
                index,
                r1,
                c1,
                r2,
                c2,
            } => {
                engine.merge_table_cells(*index, *r1, *c1, *r2, *c2)?;
            }
            WordIrAction::AddPageBreak => {
                engine.add_page_break();
            }
            WordIrAction::SetSection {
                orientation,
                page_width_pt,
                page_height_pt,
                margin_top_pt,
                margin_bottom_pt,
                margin_left_pt,
                margin_right_pt,
                columns,
                header_text,
                footer_text,
                page_numbers,
                watermark,
                line_numbering,
                page_border_color,
                break_type,
            } => {
                let mut sec: SectionProps = engine.doc.section.clone();
                if let Some(o) = orientation {
                    sec.orientation = *o;
                }
                if let Some(w) = page_width_pt {
                    sec.page_width_pt = *w;
                }
                if let Some(h) = page_height_pt {
                    sec.page_height_pt = *h;
                }
                if let Some(m) = margin_top_pt {
                    sec.margin_top_pt = *m;
                }
                if let Some(m) = margin_bottom_pt {
                    sec.margin_bottom_pt = *m;
                }
                if let Some(m) = margin_left_pt {
                    sec.margin_left_pt = *m;
                }
                if let Some(m) = margin_right_pt {
                    sec.margin_right_pt = *m;
                }
                if let Some(c) = columns {
                    sec.columns = (*c).max(1);
                }
                if header_text.is_some() {
                    sec.header_text = header_text.clone();
                }
                if footer_text.is_some() {
                    sec.footer_text = footer_text.clone();
                }
                if let Some(pn) = page_numbers {
                    sec.page_numbers = *pn;
                }
                if watermark.is_some() {
                    sec.watermark = watermark.clone();
                }
                if let Some(ln) = line_numbering {
                    sec.line_numbering = *ln;
                }
                if page_border_color.is_some() {
                    sec.page_border_color = page_border_color.clone();
                }
                if let Some(bt) = break_type {
                    sec.break_type = *bt;
                }
                engine.set_section(sec);
            }
            WordIrAction::AddComment {
                index,
                author,
                text,
            } => {
                engine.add_comment(*index, author, text)?;
            }
            WordIrAction::AddFootnote { index, text } => {
                engine.add_footnote(*index, text)?;
            }
            WordIrAction::FindReplace {
                find,
                replace,
                case_sensitive,
            } => {
                if find.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] find_replace requires non-empty `find`"));
                }
                engine.find_replace(find, replace, *case_sensitive);
            }
            WordIrAction::AddToc { title, index } => {
                engine.add_toc_at(title, *index);
            }
            WordIrAction::TrackChange {
                index,
                kind,
                author,
                text,
            } => {
                engine.track_change(*index, *kind, author, text)?;
            }
            WordIrAction::AcceptRevisions => {
                engine.accept_revisions();
            }
            WordIrAction::RejectRevisions => {
                engine.reject_revisions();
            }
            WordIrAction::AddImage {
                media_id,
                bytes,
                width_pt,
                height_pt,
                alt,
            } => {
                if bytes.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] add_image requires non-empty `bytes`"));
                }
                engine.add_image(media_id, bytes.clone(), *width_pt, *height_pt, alt);
            }
            WordIrAction::MailMerge { records } => {
                if records.is_empty() {
                    return Err(format!("[CHECK] action[{idx}] mail_merge requires non-empty `records`"));
                }
                engine.apply_mail_merge(records);
            }
            WordIrAction::AddEquation { latex } => {
                if latex.trim().is_empty() {
                    return Err(format!("[CHECK] action[{idx}] add_equation requires non-empty `latex`"));
                }
                engine.add_equation(latex);
            }
            WordIrAction::AddEndnote { block_index, text } => {
                engine.add_endnote(*block_index, text)?;
            }
            WordIrAction::AddContentControl {
                tag,
                alias,
                control_kind,
                value,
                checked,
                options,
            } => {
                if tag.trim().is_empty() {
                    return Err(format!("[CHECK] action[{idx}] add_content_control requires non-empty `tag`"));
                }
                engine.add_content_control(
                    tag,
                    alias,
                    *control_kind,
                    value,
                    *checked,
                    options.clone(),
                );
            }
            WordIrAction::SetProtection { protection } => {
                engine.set_protection(*protection);
            }
            WordIrAction::SetParagraphLayout {
                index,
                bidi,
                drop_cap,
            } => {
                engine.set_paragraph_layout(*index, *bidi, *drop_cap)?;
            }
            WordIrAction::TransformCase { index, case } => {
                engine.transform_paragraph_case(*index, *case)?;
            }
            WordIrAction::EvalTableFormula {
                index,
                row,
                col,
                formula,
            } => {
                engine.eval_table_formula(*index, *row, *col, formula)?;
            }
            WordIrAction::SortTable {
                index,
                col,
                ascending,
            } => {
                engine.sort_table(*index, *col, *ascending)?;
            }
            WordIrAction::ConvertTextToTable {
                index,
                delimiter,
                has_header,
            } => {
                engine.convert_text_to_table(*index, delimiter, *has_header)?;
            }
            WordIrAction::ConvertTableToText { index, delimiter } => {
                engine.convert_table_to_text(*index, delimiter)?;
            }
            WordIrAction::AddShape {
                shape_kind,
                text,
                width_pt,
                height_pt,
                fill_color,
                border_color,
            } => {
                engine.add_shape(
                    *shape_kind,
                    text,
                    *width_pt,
                    *height_pt,
                    fill_color.clone(),
                    border_color.clone(),
                );
            }
            WordIrAction::AddCitation {
                id,
                author,
                title,
                year,
                publisher,
            } => {
                if id.trim().is_empty() {
                    return Err(format!("[CHECK] action[{idx}] add_citation requires non-empty `id`"));
                }
                engine.add_citation(CitationSource {
                    id: id.clone(),
                    author: author.clone(),
                    title: title.clone(),
                    year: year.clone(),
                    publisher: publisher.clone(),
                });
            }
            WordIrAction::AddBibliography { title, style } => {
                engine.add_bibliography(title, style);
            }
            WordIrAction::DefineStyle {
                id,
                name,
                based_on,
                bold,
                italic,
                font_size_pt,
                color,
                space_after_pt,
            } => {
                if id.trim().is_empty() {
                    return Err(format!("[CHECK] action[{idx}] define_style requires non-empty `id`"));
                }
                engine.define_style(CustomStyle {
                    id: id.clone(),
                    name: name.clone(),
                    based_on: based_on.clone(),
                    bold: *bold,
                    italic: *italic,
                    font_size_pt: *font_size_pt,
                    color: color.clone(),
                    space_after_pt: *space_after_pt,
                });
            }
            WordIrAction::AddSectionBreak {
                orientation,
                columns,
                break_type,
                different_first_page,
                different_odd_even,
            } => {
                let mut sec = engine.doc.section.clone();
                if let Some(o) = orientation {
                    sec.orientation = *o;
                }
                if let Some(c) = columns {
                    sec.columns = (*c).max(1);
                }
                if let Some(bt) = break_type {
                    sec.break_type = *bt;
                }
                if let Some(dfp) = different_first_page {
                    sec.different_first_page = *dfp;
                }
                if let Some(doe) = different_odd_even {
                    sec.different_odd_even = *doe;
                }
                engine.add_section_break(sec);
            }
            WordIrAction::SetTableCellStyle {
                index,
                row,
                col,
                padding_pt,
                border_color,
            } => {
                engine.set_table_cell_style(*index, *row, *col, *padding_pt, border_color.clone())?;
            }
            WordIrAction::AddField {
                field_kind,
                target,
                label,
            } => {
                engine.add_field(*field_kind, target, label);
            }
            WordIrAction::AddChart {
                title,
                chart_kind,
                categories,
                series,
            } => {
                engine.add_chart(title, *chart_kind, categories.clone(), series.clone());
            }
            WordIrAction::AddSmartArt { layout, items } => {
                engine.add_smart_art(*layout, items.clone());
            }
            WordIrAction::AddDictionaryWord { word } => {
                engine.add_dictionary_word(word);
            }
            WordIrAction::Undo => {
                engine.undo();
            }
            WordIrAction::Redo => {
                engine.redo();
            }
        }
        applied += 1;
    }

    Ok(WordIrSummary {
        title: engine.doc.title.clone(),
        block_count: engine.doc.blocks.len(),
        paragraph_count: engine.doc.paragraph_count(),
        table_count: engine.doc.table_count(),
        word_count: engine.doc.word_count(),
        char_count: engine.doc.char_count(),
        comment_count: engine.doc.comments.len(),
        footnote_count: engine.doc.footnotes.len(),
        applied_actions: applied,
    })
}
