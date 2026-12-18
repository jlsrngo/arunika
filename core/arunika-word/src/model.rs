use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    #[default]
    Bullet,
    Numbered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PageOrientation {
    #[default]
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VMerge {
    Restart,
    Continue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CharProps {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct ParaProps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_id: Option<String>,
    #[serde(default)]
    pub align: Align,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_before_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_after_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent_left_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent_first_pt: Option<f32>,
    #[serde(default)]
    pub page_break_before: bool,
    #[serde(default)]
    pub keep_with_next: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_kind: Option<ListKind>,
    #[serde(default)]
    pub list_level: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shading: Option<String>,
    #[serde(default)]
    pub border_bottom: bool,
    #[serde(default)]
    pub bidi: bool,
    #[serde(default)]
    pub drop_cap: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionKind {
    Insert,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevisionInfo {
    pub kind: RevisionKind,
    pub author: String,
    pub date: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Run {
    pub text: String,
    #[serde(default)]
    pub props: CharProps,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<RevisionInfo>,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            props: CharProps::default(),
            hyperlink: None,
            revision: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Paragraph {
    #[serde(default)]
    pub props: ParaProps,
    pub runs: Vec<Run>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmark: Option<String>,
}

impl Paragraph {
    pub fn with_text(text: impl Into<String>) -> Self {
        Self {
            props: ParaProps::default(),
            runs: vec![Run::plain(text)],
            bookmark: None,
        }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for r in &self.runs {
            out.push_str(&r.text);
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableCell {
    pub blocks: Vec<Block>,
    #[serde(default = "default_span")]
    pub span: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_merge: Option<VMerge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
}

fn default_span() -> u16 {
    1
}

impl Default for TableCell {
    fn default() -> Self {
        Self {
            blocks: vec![Block::Para(Paragraph::with_text(""))],
            span: 1,
            v_merge: None,
            width_pt: None,
            shading: None,
            padding_pt: None,
            border_color: None,
        }
    }
}

impl TableCell {
    pub fn with_text(text: impl Into<String>) -> Self {
        Self {
            blocks: vec![Block::Para(Paragraph::with_text(text))],
            span: 1,
            v_merge: None,
            width_pt: None,
            shading: None,
            padding_pt: None,
            border_color: None,
        }
    }

    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .filter_map(|b| match b {
                Block::Para(p) => Some(p.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
    #[serde(default)]
    pub is_header: bool,
    #[serde(default)]
    pub cant_split: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Table {
    #[serde(default)]
    pub col_widths_pt: Vec<f32>,
    pub rows: Vec<TableRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_name: Option<String>,
    #[serde(default)]
    pub banded_rows: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContentControlKind {
    #[default]
    PlainText,
    RichText,
    CheckBox,
    DropDown,
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    #[default]
    Rect,
    RoundRect,
    Ellipse,
    Arrow,
    TextBox,
    WordArt,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CitationSource {
    pub id: String,
    pub author: String,
    pub title: String,
    pub year: String,
    #[serde(default)]
    pub publisher: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CustomStyle {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub based_on: Option<String>,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_after_pt: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Ref,
    PageRef,
    Caption,
    IndexEntry,
    IndexTable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WordChartKind {
    #[default]
    Bar,
    Line,
    Pie,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SmartArtLayout {
    #[default]
    Process,
    Hierarchy,
    Cycle,
    List,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Para(Paragraph),
    Table(Table),
    PageBreak,
    Toc { title: String },
    Image {
        media_id: String,
        width_pt: f32,
        height_pt: f32,
        #[serde(default)]
        alt: String,
    },
    Equation {
        latex: String,
    },
    ContentControl {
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
    Shape {
        #[serde(default)]
        shape_kind: ShapeKind,
        #[serde(default)]
        text: String,
        width_pt: f32,
        height_pt: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        border_color: Option<String>,
    },
    Bibliography {
        title: String,
        #[serde(default)]
        style: String,
    },
    SectionBreak(SectionProps),
    Field {
        field_kind: FieldKind,
        #[serde(default)]
        target: String,
        #[serde(default)]
        label: String,
    },
    Chart {
        title: String,
        #[serde(default)]
        chart_kind: WordChartKind,
        #[serde(default)]
        categories: Vec<String>,
        #[serde(default)]
        series: Vec<WordChartSeries>,
    },
    SmartArt {
        #[serde(default)]
        layout: SmartArtLayout,
        #[serde(default)]
        items: Vec<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SectionBreakType {
    #[default]
    NextPage,
    Continuous,
    EvenPage,
    OddPage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DocumentProtection {
    #[default]
    None,
    ReadOnly,
    Comments,
    TrackedChanges,
    Forms,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionProps {
    pub page_width_pt: f32,
    pub page_height_pt: f32,
    pub orientation: PageOrientation,
    pub margin_top_pt: f32,
    pub margin_bottom_pt: f32,
    pub margin_left_pt: f32,
    pub margin_right_pt: f32,
    pub columns: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_text: Option<String>,
    #[serde(default)]
    pub page_numbers: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<String>,
    #[serde(default)]
    pub line_numbering: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_border_color: Option<String>,
    #[serde(default)]
    pub break_type: SectionBreakType,
    #[serde(default)]
    pub different_first_page: bool,
    #[serde(default)]
    pub different_odd_even: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_header_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_footer_text: Option<String>,
}

impl Default for SectionProps {
    fn default() -> Self {
        Self {
            page_width_pt: 595.3,
            page_height_pt: 841.9,
            orientation: PageOrientation::Portrait,
            margin_top_pt: 72.0,
            margin_bottom_pt: 72.0,
            margin_left_pt: 72.0,
            margin_right_pt: 72.0,
            columns: 1,
            header_text: None,
            footer_text: None,
            page_numbers: false,
            watermark: None,
            line_numbering: false,
            page_border_color: None,
            break_type: SectionBreakType::NextPage,
            different_first_page: false,
            different_odd_even: false,
            first_header_text: None,
            first_footer_text: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: u32,
    pub block_index: usize,
    pub author: String,
    pub date: String,
    pub text: String,
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Footnote {
    pub id: u32,
    pub block_index: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Endnote {
    pub id: u32,
    pub block_index: usize,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCase {
    Upper,
    Lower,
    Title,
    Sentence,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocumentStats {
    pub word_count: usize,
    pub char_count: usize,
    pub char_count_no_spaces: usize,
    pub sentence_count: usize,
    pub paragraph_count: usize,
    pub table_count: usize,
    pub reading_time_minutes: f32,
    pub flesch_kincaid_grade: f32,
}

pub fn transform_case(text: &str, case: TextCase) -> String {
    match case {
        TextCase::Upper => text.to_uppercase(),
        TextCase::Lower => text.to_lowercase(),
        TextCase::Title => text
            .split_inclusive(char::is_whitespace)
            .map(|tok| {
                let mut chars = tok.chars();
                match chars.next() {
                    Some(first) => {
                        format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase())
                    }
                    None => String::new(),
                }
            })
            .collect(),
        TextCase::Sentence => {
            let mut out = String::with_capacity(text.len());
            let mut cap_next = true;
            for ch in text.chars() {
                if cap_next && ch.is_alphabetic() {
                    out.extend(ch.to_uppercase());
                    cap_next = false;
                } else {
                    out.extend(ch.to_lowercase());
                    if matches!(ch, '.' | '!' | '?') {
                        cap_next = true;
                    }
                }
            }
            out
        }
    }
}

pub fn eval_table_formula(
    table: &Table,
    row: usize,
    col: usize,
    formula: &str,
) -> Result<f64, String> {
    let f = formula.trim().trim_start_matches('=').trim().to_uppercase();
    let (fn_name, dir) = if let Some(inner) = f.strip_suffix(')').and_then(|s| s.split_once('(')) {
        (inner.0.trim(), inner.1.trim())
    } else {
        return Err(format!("[CHECK] invalid table formula: {formula}"));
    };
    let mut vals: Vec<f64> = Vec::new();
    match dir {
        "ABOVE" => {
            for r in 0..row.min(table.rows.len()) {
                if let Some(c) = table.rows[r].cells.get(col) {
                    if let Ok(v) = c.text().trim().replace(',', "").parse::<f64>() {
                        vals.push(v);
                    }
                }
            }
        }
        "LEFT" => {
            if let Some(tr) = table.rows.get(row) {
                for c in 0..col.min(tr.cells.len()) {
                    if let Ok(v) = tr.cells[c].text().trim().replace(',', "").parse::<f64>() {
                        vals.push(v);
                    }
                }
            }
        }
        _ => return Err(format!("[CHECK] unsupported formula range: {dir}")),
    }
    match fn_name {
        "SUM" => Ok(vals.iter().sum()),
        "AVERAGE" | "AVG" => {
            if vals.is_empty() {
                Ok(0.0)
            } else {
                Ok(vals.iter().sum::<f64>() / vals.len() as f64)
            }
        }
        "COUNT" => Ok(vals.len() as f64),
        "MIN" => Ok(vals.iter().copied().fold(f64::INFINITY, f64::min).min(if vals.is_empty() { 0.0 } else { f64::INFINITY })),
        "MAX" => Ok(if vals.is_empty() { 0.0 } else { vals.iter().copied().fold(f64::NEG_INFINITY, f64::max) }),
        _ => Err(format!("[CHECK] unsupported table formula function: {fn_name}")),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellingIssue {
    pub word: String,
    pub block_index: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordDocument {
    pub title: String,
    pub author: String,
    pub blocks: Vec<Block>,
    pub section: SectionProps,
    #[serde(default)]
    pub comments: Vec<Comment>,
    #[serde(default)]
    pub footnotes: Vec<Footnote>,
    #[serde(default)]
    pub endnotes: Vec<Endnote>,
    #[serde(default)]
    pub protection: DocumentProtection,
    #[serde(default)]
    pub citations: Vec<CitationSource>,
    #[serde(default)]
    pub styles: Vec<CustomStyle>,
    #[serde(default)]
    pub custom_dictionary: Vec<String>,
    #[serde(default)]
    pub media: BTreeMap<String, Vec<u8>>,
}

impl Default for WordDocument {
    fn default() -> Self {
        Self::new("Document 1")
    }
}

impl WordDocument {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            author: "Arunika".to_string(),
            blocks: Vec::new(),
            section: SectionProps::default(),
            comments: Vec::new(),
            footnotes: Vec::new(),
            endnotes: Vec::new(),
            protection: DocumentProtection::None,
            citations: Vec::new(),
            styles: Vec::new(),
            custom_dictionary: Vec::new(),
            media: BTreeMap::new(),
        }
    }

    pub fn check_spelling(&self, extra_dictionary: &[&str]) -> Vec<SpellingIssue> {
        const CORE_WORDS: &[&str] = &[
            "the", "and", "or", "a", "an", "to", "of", "in", "on", "at", "for", "with", "is",
            "are", "was", "were", "be", "been", "being", "by", "as", "it", "its", "this", "that",
            "these", "those", "from", "we", "you", "they", "he", "she", "not", "but", "if", "so",
            "report", "revenue", "summary", "executive", "document", "section", "table", "chart",
            "hello", "world", "test", "draft", "review", "publish",
        ];
        let mut issues = Vec::new();
        for (bi, b) in self.blocks.iter().enumerate() {
            if let Block::Para(p) = b {
                for raw in p.text().split_whitespace() {
                    let word: String = raw
                        .trim_matches(|c: char| !c.is_alphabetic())
                        .to_string();
                    if word.len() < 2 {
                        continue;
                    }
                    let lower = word.to_lowercase();
                    let known = CORE_WORDS.contains(&lower.as_str())
                        || self
                            .custom_dictionary
                            .iter()
                            .any(|w| w.eq_ignore_ascii_case(&lower))
                        || extra_dictionary
                            .iter()
                            .any(|w| w.eq_ignore_ascii_case(&lower));
                    if !known {
                        issues.push(SpellingIssue {
                            word,
                            block_index: bi,
                        });
                    }
                }
            }
        }
        issues
    }

    pub fn word_count(&self) -> usize {
        self.plain_text().split_whitespace().count()
    }

    pub fn collect_headings(&self) -> Vec<(u8, String)> {
        let mut out = Vec::new();
        for b in &self.blocks {
            if let Block::Para(p) = b {
                let lvl = match p.props.style_id.as_deref() {
                    Some("Title") | Some("Heading1") => Some(1),
                    Some("Heading2") => Some(2),
                    Some("Heading3") => Some(3),
                    _ => None,
                };
                if let Some(l) = lvl {
                    let txt = p.text();
                    if !txt.trim().is_empty() {
                        out.push((l, txt));
                    }
                }
            }
        }
        out
    }

    pub fn char_count(&self) -> usize {
        self.plain_text().chars().filter(|c| !c.is_whitespace()).count()
    }

    pub fn paragraph_count(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| matches!(b, Block::Para(_)))
            .count()
    }

    pub fn table_count(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| matches!(b, Block::Table(_)))
            .count()
    }

    pub fn plain_text(&self) -> String {
        let mut lines = Vec::new();
        for b in &self.blocks {
            match b {
                Block::Para(p) => lines.push(p.text()),
                Block::Table(t) => {
                    for row in &t.rows {
                        let cells: Vec<String> = row.cells.iter().map(|c| c.text()).collect();
                        lines.push(cells.join("\t"));
                    }
                }
                Block::PageBreak | Block::Toc { .. } | Block::Image { .. } | Block::SectionBreak(_) => {}
                Block::Field { label, target, .. } => {
                    if !label.is_empty() {
                        lines.push(label.clone());
                    } else if !target.is_empty() {
                        lines.push(target.clone());
                    }
                }
                Block::Chart { title, .. } => {
                    if !title.is_empty() {
                        lines.push(title.clone());
                    }
                }
                Block::SmartArt { items, .. } => {
                    if !items.is_empty() {
                        lines.push(items.join(" -> "));
                    }
                }
                Block::Equation { latex } => lines.push(latex.clone()),
                Block::ContentControl {
                    control_kind,
                    value,
                    checked,
                    ..
                } => {
                    if *control_kind == ContentControlKind::CheckBox {
                        lines.push(if *checked { "[x]".to_string() } else { "[ ]".to_string() });
                    } else if !value.is_empty() {
                        lines.push(value.clone());
                    }
                }
                Block::Shape { text, .. } => {
                    if !text.is_empty() {
                        lines.push(text.clone());
                    }
                }
                Block::Bibliography { title, .. } => {
                    lines.push(title.clone());
                    for c in &self.citations {
                        lines.push(format!("{} ({}). {}. {}", c.author, c.year, c.title, c.publisher));
                    }
                }
            }
        }
        lines.join("\n")
    }

    pub fn to_markdown(&self) -> String {
        let mut out = Vec::new();
        let mut num_counter = 0usize;
        for b in &self.blocks {
            match b {
                Block::Para(p) => {
                    let text = p.text();
                    if let Some(style) = p.props.style_id.as_deref() {
                        match style {
                            "Title" | "Heading1" => {
                                num_counter = 0;
                                out.push(format!("# {text}"));
                                continue;
                            }
                            "Heading2" => {
                                num_counter = 0;
                                out.push(format!("## {text}"));
                                continue;
                            }
                            "Heading3" => {
                                num_counter = 0;
                                out.push(format!("### {text}"));
                                continue;
                            }
                            "Heading4" => {
                                num_counter = 0;
                                out.push(format!("#### {text}"));
                                continue;
                            }
                            "Quote" => {
                                num_counter = 0;
                                out.push(format!("> {text}"));
                                continue;
                            }
                            _ => {}
                        }
                    }
                    if let Some(lk) = p.props.list_kind {
                        let indent = "  ".repeat(p.props.list_level as usize);
                        match lk {
                            ListKind::Bullet => {
                                num_counter = 0;
                                out.push(format!("{indent}- {text}"));
                            }
                            ListKind::Numbered => {
                                num_counter += 1;
                                out.push(format!("{indent}{num_counter}. {text}"));
                            }
                        }
                    } else {
                        num_counter = 0;
                        let mut rendered = String::new();
                        for r in &p.runs {
                            let mut seg = r.text.clone();
                            if r.props.bold && r.props.italic {
                                seg = format!("***{seg}***");
                            } else if r.props.bold {
                                seg = format!("**{seg}**");
                            } else if r.props.italic {
                                seg = format!("*{seg}*");
                            }
                            if let Some(url) = &r.hyperlink {
                                seg = format!("[{seg}]({url})");
                            }
                            rendered.push_str(&seg);
                        }
                        out.push(rendered);
                    }
                }
                Block::Table(t) => {
                    num_counter = 0;
                    if t.rows.is_empty() {
                        continue;
                    }
                    for (ri, row) in t.rows.iter().enumerate() {
                        let cells: Vec<String> = row
                            .cells
                            .iter()
                            .map(|c| c.text().replace('\n', " "))
                            .collect();
                        out.push(format!("| {} |", cells.join(" | ")));
                        if ri == 0 {
                            let sep: Vec<&str> = cells.iter().map(|_| "---").collect();
                            out.push(format!("| {} |", sep.join(" | ")));
                        }
                    }
                }
                Block::PageBreak => {
                    num_counter = 0;
                    out.push("---".to_string());
                }
                Block::Toc { title } => {
                    num_counter = 0;
                    out.push(format!("## {title}"));
                    for (lvl, txt) in self.collect_headings() {
                        let indent = "  ".repeat((lvl.saturating_sub(1)) as usize);
                        out.push(format!("{indent}- {txt}"));
                    }
                }
                Block::Image { alt, media_id, .. } => {
                    num_counter = 0;
                    out.push(format!("![{alt}]({media_id})"));
                }
                Block::Equation { latex } => {
                    num_counter = 0;
                    out.push(format!("$$\n{latex}\n$$"));
                }
                Block::ContentControl {
                    alias,
                    tag,
                    control_kind,
                    value,
                    checked,
                    ..
                } => {
                    num_counter = 0;
                    let label = if alias.is_empty() { tag } else { alias };
                    if *control_kind == ContentControlKind::CheckBox {
                        out.push(format!("- [{}] {label}", if *checked { "x" } else { " " }));
                    } else {
                        out.push(format!("**{label}:** {value}"));
                    }
                }
                Block::Shape { text, .. } => {
                    num_counter = 0;
                    out.push(format!("> {text}"));
                }
                Block::Bibliography { title, .. } => {
                    num_counter = 0;
                    out.push(format!("## {title}"));
                    for c in &self.citations {
                        out.push(format!("- {} ({}). *{}*. {}", c.author, c.year, c.title, c.publisher));
                    }
                }
                Block::SectionBreak(_) => {
                    num_counter = 0;
                    out.push("---".to_string());
                }
                Block::Field { label, target, .. } => {
                    num_counter = 0;
                    out.push(if label.is_empty() { target.clone() } else { label.clone() });
                }
                Block::Chart { title, categories, series, .. } => {
                    num_counter = 0;
                    out.push(format!("### {title} ({} categories, {} series)", categories.len(), series.len()));
                }
                Block::SmartArt { items, .. } => {
                    num_counter = 0;
                    out.push(items.join(" -> "));
                }
            }
        }
        out.join("\n\n")
    }

    pub fn to_html(&self) -> String {
        let mut html = String::from("<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>");
        html.push_str(&escape_html(&self.title));
        html.push_str("</title></head><body>");
        for b in &self.blocks {
            match b {
                Block::Para(p) => {
                    let tag = match p.props.style_id.as_deref() {
                        Some("Title") | Some("Heading1") => "h1",
                        Some("Heading2") => "h2",
                        Some("Heading3") => "h3",
                        Some("Heading4") => "h4",
                        Some("Quote") => "blockquote",
                        _ => "p",
                    };
                    html.push('<');
                    html.push_str(tag);
                    html.push('>');
                    for r in &p.runs {
                        let mut seg = escape_html(&r.text);
                        if r.props.bold {
                            seg = format!("<strong>{seg}</strong>");
                        }
                        if r.props.italic {
                            seg = format!("<em>{seg}</em>");
                        }
                        if r.props.underline {
                            seg = format!("<u>{seg}</u>");
                        }
                        if r.props.strike {
                            seg = format!("<s>{seg}</s>");
                        }
                        if let Some(url) = &r.hyperlink {
                            seg = format!("<a href=\"{}\">{seg}</a>", escape_html(url));
                        }
                        html.push_str(&seg);
                    }
                    html.push_str("</");
                    html.push_str(tag);
                    html.push('>');
                }
                Block::Table(t) => {
                    html.push_str("<table border=\"1\" cellspacing=\"0\" cellpadding=\"4\">");
                    for row in &t.rows {
                        html.push_str("<tr>");
                        let cell_tag = if row.is_header { "th" } else { "td" };
                        for cell in &row.cells {
                            let colspan = if cell.span > 1 {
                                format!(" colspan=\"{}\"", cell.span)
                            } else {
                                String::new()
                            };
                            html.push_str(&format!("<{cell_tag}{colspan}>"));
                            html.push_str(&escape_html(&cell.text()));
                            html.push_str(&format!("</{cell_tag}>"));
                        }
                        html.push_str("</tr>");
                    }
                    html.push_str("</table>");
                }
                Block::PageBreak => {
                    html.push_str("<hr style=\"page-break-after:always\"/>");
                }
                Block::Toc { title } => {
                    html.push_str(&format!("<h2>{}</h2>", escape_html(title)));
                }
                Block::Image { alt, .. } => {
                    html.push_str(&format!("<figure><figcaption>{}</figcaption></figure>", escape_html(alt)));
                }
                Block::Equation { latex } => {
                    html.push_str(&format!("<div class=\"math\">$${}$$</div>", escape_html(latex)));
                }
                Block::ContentControl {
                    alias,
                    tag,
                    control_kind,
                    value,
                    checked,
                    ..
                } => {
                    let label = if alias.is_empty() { tag } else { alias };
                    if *control_kind == ContentControlKind::CheckBox {
                        html.push_str(&format!(
                            "<div><input type=\"checkbox\" disabled {}/> {}</div>",
                            if *checked { "checked" } else { "" },
                            escape_html(label)
                        ));
                    } else {
                        html.push_str(&format!(
                            "<div data-sdt=\"{}\">{}</div>",
                            escape_html(tag),
                            escape_html(value)
                        ));
                    }
                }
                Block::Shape { text, fill_color, .. } => {
                    let bg = fill_color.as_deref().unwrap_or("#F8FAFC");
                    html.push_str(&format!(
                        "<div style=\"border:1px solid #94A3B8;padding:8px;background:{bg}\">{}</div>",
                        escape_html(text)
                    ));
                }
                Block::Bibliography { title, .. } => {
                    html.push_str(&format!("<h2>{}</h2><ul>", escape_html(title)));
                    for c in &self.citations {
                        html.push_str(&format!(
                            "<li>{} ({}). <em>{}</em>. {}</li>",
                            escape_html(&c.author),
                            escape_html(&c.year),
                            escape_html(&c.title),
                            escape_html(&c.publisher)
                        ));
                    }
                    html.push_str("</ul>");
                }
                Block::SectionBreak(_) => {
                    html.push_str("<hr class=\"section-break\"/>");
                }
                Block::Field { label, target, .. } => {
                    let txt = if label.is_empty() { target } else { label };
                    html.push_str(&format!("<p class=\"field\">{}</p>", escape_html(txt)));
                }
                Block::Chart { title, .. } => {
                    html.push_str(&format!("<figure><figcaption>{}</figcaption></figure>", escape_html(title)));
                }
                Block::SmartArt { items, .. } => {
                    html.push_str("<ul>");
                    for it in items {
                        html.push_str(&format!("<li>{}</li>", escape_html(it)));
                    }
                    html.push_str("</ul>");
                }
            }
        }
        html.push_str("</body></html>");
        html
    }

    pub fn to_rtf(&self) -> String {
        let mut rtf = String::from("{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Calibri;}}\\fs22\n");
        for block in &self.blocks {
            match block {
                Block::Para(p) => {
                    let prefix = match p.props.style_id.as_deref().unwrap_or("") {
                        "Title" => "\\pard\\qc\\b\\fs44 ",
                        "Heading1" => "\\pard\\b\\fs36 ",
                        "Heading2" => "\\pard\\b\\fs28 ",
                        "Heading3" | "Heading4" | "Heading5" | "Heading6" => "\\pard\\b\\fs24 ",
                        _ => match p.props.align {
                            Align::Center => "\\pard\\qc ",
                            Align::Right => "\\pard\\qr ",
                            Align::Justify => "\\pard\\qj ",
                            Align::Left => "\\pard\\ql ",
                        },
                    };
                    rtf.push_str(prefix);
                    if p.props.list_kind.is_some() {
                        rtf.push_str("\\bullet  ");
                    }
                    for r in &p.runs {
                        if r.props.bold {
                            rtf.push_str("{\\b ");
                        }
                        if r.props.italic {
                            rtf.push_str("{\\i ");
                        }
                        if r.props.underline {
                            rtf.push_str("{\\ul ");
                        }
                        rtf.push_str(&escape_rtf(&r.text));
                        if r.props.underline {
                            rtf.push('}');
                        }
                        if r.props.italic {
                            rtf.push('}');
                        }
                        if r.props.bold {
                            rtf.push('}');
                        }
                    }
                    rtf.push_str("\\par\n");
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        rtf.push_str("\\trowd\n");
                        for (ci, _) in row.cells.iter().enumerate() {
                            let x = (ci + 1) * 2400;
                            rtf.push_str(&format!("\\cellx{x}"));
                        }
                        rtf.push('\n');
                        for cell in &row.cells {
                            rtf.push_str("\\intbl ");
                            rtf.push_str(&escape_rtf(&cell.text()));
                            rtf.push_str("\\cell\n");
                        }
                        rtf.push_str("\\row\n");
                    }
                }
                Block::PageBreak => rtf.push_str("\\page\n"),
                Block::Toc { title } => {
                    rtf.push_str(&format!("\\pard\\b\\fs28 {}\\par\n", escape_rtf(title)));
                }
                Block::Image { alt, media_id, .. } => {
                    rtf.push_str(&format!(
                        "\\pard [Image: {} ({})]\\par\n",
                        escape_rtf(alt),
                        escape_rtf(media_id)
                    ));
                }
                Block::Equation { latex } => {
                    rtf.push_str(&format!("\\pard [Equation: {}]\\par\n", escape_rtf(latex)));
                }
                Block::ContentControl { value, checked, control_kind, .. } => {
                    let txt = if *control_kind == ContentControlKind::CheckBox {
                        if *checked { "[x]" } else { "[ ]" }
                    } else {
                        value.as_str()
                    };
                    rtf.push_str(&format!("\\pard {}\\par\n", escape_rtf(txt)));
                }
                Block::Shape { text, .. } => {
                    rtf.push_str(&format!("\\pard [Shape: {}]\\par\n", escape_rtf(text)));
                }
                Block::Bibliography { title, .. } => {
                    rtf.push_str(&format!("\\pard\\b {}\\b0\\par\n", escape_rtf(title)));
                    for c in &self.citations {
                        rtf.push_str(&format!(
                            "\\pard {} ({}). {}. {}\\par\n",
                            escape_rtf(&c.author),
                            escape_rtf(&c.year),
                            escape_rtf(&c.title),
                            escape_rtf(&c.publisher)
                        ));
                    }
                }
                Block::SectionBreak(_) => {
                    rtf.push_str("\\sect\n");
                }
                Block::Field { label, target, .. } => {
                    let txt = if label.is_empty() { target } else { label };
                    rtf.push_str(&format!("\\pard {}\\par\n", escape_rtf(txt)));
                }
                Block::Chart { title, .. } => {
                    rtf.push_str(&format!("\\pard [Chart: {}]\\par\n", escape_rtf(title)));
                }
                Block::SmartArt { items, .. } => {
                    rtf.push_str(&format!("\\pard [SmartArt: {}]\\par\n", escape_rtf(&items.join(" -> "))));
                }
            }
        }
        rtf.push('}');
        rtf
    }

    pub fn to_latex(&self) -> String {
        let mut tex = String::from("\\documentclass{article}\n\\usepackage[utf8]{inputenc}\n\\usepackage{hyperref}\n\\begin{document}\n");
        if !self.title.is_empty() {
            tex.push_str(&format!("\\title{{{}}}\n\\author{{{}}}\n\\maketitle\n", escape_latex(&self.title), escape_latex(&self.author)));
        }
        for block in &self.blocks {
            match block {
                Block::Para(p) => {
                    let mut body = String::new();
                    for r in &p.runs {
                        let mut seg = escape_latex(&r.text);
                        if r.props.bold {
                            seg = format!("\\textbf{{{seg}}}");
                        }
                        if r.props.italic {
                            seg = format!("\\textit{{{seg}}}");
                        }
                        if r.props.underline {
                            seg = format!("\\underline{{{seg}}}");
                        }
                        if let Some(url) = &r.hyperlink {
                            seg = format!("\\href{{{}}}{{{seg}}}", escape_latex(url));
                        }
                        body.push_str(&seg);
                    }
                    match p.props.style_id.as_deref() {
                        Some("Title") => tex.push_str(&format!("\\section*{{{body}}}\n\n")),
                        Some("Heading1") => tex.push_str(&format!("\\section{{{body}}}\n\n")),
                        Some("Heading2") => tex.push_str(&format!("\\subsection{{{body}}}\n\n")),
                        Some("Heading3") | Some("Heading4") | Some("Heading5") | Some("Heading6") => {
                            tex.push_str(&format!("\\subsubsection{{{body}}}\n\n"))
                        }
                        _ => {
                            if p.props.list_kind.is_some() {
                                tex.push_str(&format!("\\begin{{itemize}}\\item {body}\\end{{itemize}}\n"));
                            } else {
                                tex.push_str(&format!("{body}\n\n"));
                            }
                        }
                    }
                }
                Block::Table(t) => {
                    if let Some(first) = t.rows.first() {
                        let cols = "l|".repeat(first.cells.len().max(1));
                        tex.push_str(&format!("\\begin{{tabular}}{{|{cols}}}\n\\hline\n"));
                        for row in &t.rows {
                            let cells: Vec<String> = row.cells.iter().map(|c| escape_latex(&c.text())).collect();
                            tex.push_str(&format!("{} \\\\\n\\hline\n", cells.join(" & ")));
                        }
                        tex.push_str("\\end{tabular}\n\n");
                    }
                }
                Block::PageBreak => tex.push_str("\\newpage\n"),
                Block::Toc { .. } => tex.push_str("\\tableofcontents\n\n"),
                Block::Image { alt, media_id, .. } => {
                    tex.push_str(&format!("% Image: {} ({})\n", escape_latex(alt), escape_latex(media_id)));
                }
                Block::Equation { latex } => {
                    tex.push_str(&format!("\\[\n{latex}\n\\]\n\n"));
                }
                Block::ContentControl { value, .. } => {
                    tex.push_str(&format!("{}\n\n", escape_latex(value)));
                }
                Block::Shape { text, .. } => {
                    tex.push_str(&format!("\\fbox{{{}}}\n\n", escape_latex(text)));
                }
                Block::Bibliography { title, .. } => {
                    tex.push_str(&format!("\\section*{{{}}}\n\\begin{{itemize}}\n", escape_latex(title)));
                    for c in &self.citations {
                        tex.push_str(&format!(
                            "\\item {} ({}). \\textit{{{}}}. {}\n",
                            escape_latex(&c.author),
                            escape_latex(&c.year),
                            escape_latex(&c.title),
                            escape_latex(&c.publisher)
                        ));
                    }
                    tex.push_str("\\end{itemize}\n\n");
                }
                Block::SectionBreak(_) => {
                    tex.push_str("\\clearpage\n");
                }
                Block::Field { label, target, .. } => {
                    let txt = if label.is_empty() { target } else { label };
                    tex.push_str(&format!("{}\n\n", escape_latex(txt)));
                }
                Block::Chart { title, .. } => {
                    tex.push_str(&format!("% Chart: {}\n\n", escape_latex(title)));
                }
                Block::SmartArt { items, .. } => {
                    tex.push_str(&format!("{}\n\n", escape_latex(&items.join(" -> "))));
                }
            }
        }
        tex.push_str("\\end{document}\n");
        tex
    }

    pub fn find_replace(&mut self, find: &str, replace: &str, case_sensitive: bool) -> usize {
        if find.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for block in &mut self.blocks {
            count += replace_in_block(block, find, replace, case_sensitive);
        }
        count
    }

    pub fn mail_merge(&self, records: &[HashMap<String, String>]) -> WordDocument {
        let mut out = WordDocument::new(self.title.clone());
        out.author = self.author.clone();
        out.section = self.section.clone();
        out.media = self.media.clone();
        for (ri, rec) in records.iter().enumerate() {
            if ri > 0 {
                out.blocks.push(Block::PageBreak);
            }
            for b in &self.blocks {
                let mut cloned = b.clone();
                for (k, v) in rec {
                    let token_brace = format!("{{{{{k}}}}}");
                    let token_chev = format!("«{k}»");
                    replace_in_block(&mut cloned, &token_brace, v, true);
                    replace_in_block(&mut cloned, &token_chev, v, true);
                }
                out.blocks.push(cloned);
            }
        }
        out
    }

    pub fn compare_with(&self, revised: &WordDocument, author: &str) -> WordDocument {
        let mut out = WordDocument::new(format!("{} (Compare)", self.title));
        out.author = author.to_string();
        out.section = revised.section.clone();
        out.media = revised.media.clone();

        let max_len = self.blocks.len().max(revised.blocks.len());
        let date = "2026-01-01T00:00:00Z".to_string();
        for i in 0..max_len {
            match (self.blocks.get(i), revised.blocks.get(i)) {
                (Some(Block::Para(a)), Some(Block::Para(b))) => {
                    let ta = a.text();
                    let tb = b.text();
                    if ta == tb {
                        out.blocks.push(Block::Para(b.clone()));
                    } else {
                        let mut p = Paragraph {
                            props: b.props.clone(),
                            runs: Vec::new(),
                            bookmark: b.bookmark.clone(),
                        };
                        if !ta.is_empty() {
                            p.runs.push(Run {
                                text: ta,
                                props: CharProps::default(),
                                hyperlink: None,
                                revision: Some(RevisionInfo {
                                    kind: RevisionKind::Delete,
                                    author: author.to_string(),
                                    date: date.clone(),
                                }),
                            });
                        }
                        if !tb.is_empty() {
                            p.runs.push(Run {
                                text: tb,
                                props: CharProps::default(),
                                hyperlink: None,
                                revision: Some(RevisionInfo {
                                    kind: RevisionKind::Insert,
                                    author: author.to_string(),
                                    date: date.clone(),
                                }),
                            });
                        }
                        out.blocks.push(Block::Para(p));
                    }
                }
                (None, Some(b)) => {
                    if let Block::Para(bp) = b {
                        let mut p = bp.clone();
                        for r in &mut p.runs {
                            r.revision = Some(RevisionInfo {
                                kind: RevisionKind::Insert,
                                author: author.to_string(),
                                date: date.clone(),
                            });
                        }
                        out.blocks.push(Block::Para(p));
                    } else {
                        out.blocks.push(b.clone());
                    }
                }
                (Some(a), None) => {
                    if let Block::Para(ap) = a {
                        let mut p = ap.clone();
                        for r in &mut p.runs {
                            r.revision = Some(RevisionInfo {
                                kind: RevisionKind::Delete,
                                author: author.to_string(),
                                date: date.clone(),
                            });
                        }
                        out.blocks.push(Block::Para(p));
                    } else {
                        out.blocks.push(a.clone());
                    }
                }
                (_, Some(b)) => out.blocks.push(b.clone()),
                (None, None) => {}
            }
        }
        out
    }

    pub fn stats(&self) -> DocumentStats {
        let txt = self.plain_text();
        let word_count = txt.split_whitespace().count();
        let char_count = txt.chars().count();
        let char_count_no_spaces = txt.chars().filter(|c| !c.is_whitespace()).count();
        let sentence_count = txt
            .split(['.', '!', '?'])
            .filter(|s| !s.trim().is_empty())
            .count()
            .max(if word_count > 0 { 1 } else { 0 });
        let syllables: usize = txt
            .split_whitespace()
            .map(|w| {
                let mut count = 0usize;
                let mut prev_vowel = false;
                for ch in w.chars() {
                    let is_v = matches!(ch.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
                    if is_v && !prev_vowel {
                        count += 1;
                    }
                    prev_vowel = is_v;
                }
                count.max(1)
            })
            .sum();
        let flesch_kincaid_grade = if word_count == 0 {
            0.0
        } else {
            0.39 * (word_count as f32 / sentence_count.max(1) as f32)
                + 11.8 * (syllables as f32 / word_count as f32)
                - 15.59
        };
        DocumentStats {
            word_count,
            char_count,
            char_count_no_spaces,
            sentence_count,
            paragraph_count: self.paragraph_count(),
            table_count: self.table_count(),
            reading_time_minutes: (word_count as f32 / 200.0)
                .max(if word_count > 0 { 0.1 } else { 0.0 }),
            flesch_kincaid_grade,
        }
    }
}

fn replace_in_block(block: &mut Block, find: &str, replace: &str, case_sensitive: bool) -> usize {
    match block {
        Block::Para(p) => replace_in_para(p, find, replace, case_sensitive),
        Block::Table(t) => {
            let mut n = 0;
            for row in &mut t.rows {
                for cell in &mut row.cells {
                    for cb in &mut cell.blocks {
                        n += replace_in_block(cb, find, replace, case_sensitive);
                    }
                }
            }
            n
        }
        Block::PageBreak | Block::Toc { .. } | Block::Image { .. } => 0,
        Block::Equation { latex } => {
            if case_sensitive && latex.contains(find) {
                let c = latex.matches(find).count();
                *latex = latex.replace(find, replace);
                c
            } else {
                0
            }
        }
        Block::ContentControl { value, .. } => {
            if case_sensitive && value.contains(find) {
                let c = value.matches(find).count();
                *value = value.replace(find, replace);
                c
            } else {
                0
            }
        }
        Block::Shape { text, .. } => {
            if case_sensitive && text.contains(find) {
                let c = text.matches(find).count();
                *text = text.replace(find, replace);
                c
            } else {
                0
            }
        }
        Block::Bibliography { .. }
        | Block::SectionBreak(_)
        | Block::Field { .. }
        | Block::Chart { .. }
        | Block::SmartArt { .. } => 0,
    }
}

fn replace_in_para(p: &mut Paragraph, find: &str, replace: &str, case_sensitive: bool) -> usize {
    let mut n = 0;
    for r in &mut p.runs {
        if case_sensitive {
            let matches = r.text.matches(find).count();
            if matches > 0 {
                r.text = r.text.replace(find, replace);
                n += matches;
            }
        } else {
            let lower_text = r.text.to_lowercase();
            let lower_find = find.to_lowercase();
            if lower_find.is_empty() {
                continue;
            }
            let mut out = String::with_capacity(r.text.len());
            let mut idx = 0usize;
            while let Some(pos) = lower_text[idx..].find(&lower_find) {
                let abs = idx + pos;
                out.push_str(&r.text[idx..abs]);
                out.push_str(replace);
                idx = abs + lower_find.len();
                n += 1;
            }
            if n > 0 {
                out.push_str(&r.text[idx..]);
                r.text = out;
            }
        }
    }
    n
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_rtf(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            c if c.is_ascii() => out.push(c),
            c => out.push_str(&format!("\\u{}?", c as i32)),
        }
    }
    out
}

fn escape_latex(s: &str) -> String {
    s.replace('\\', "\\textbackslash{}")
        .replace('&', "\\&")
        .replace('%', "\\%")
        .replace('$', "\\$")
        .replace('#', "\\#")
        .replace('_', "\\_")
        .replace('{', "\\{")
        .replace('}', "\\}")
}
