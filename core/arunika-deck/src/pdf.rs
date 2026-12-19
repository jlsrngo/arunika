use crate::model::{
    ChartKind, ChartLegendPos, DeckDocument, MediaKind, ShapeKind, SlideChart, SlideElement,
    SlideLayout, SmartArtKind, TextAlign,
};
use kurbo::Rect;
use std::sync::OnceLock;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone)]
struct PdfFontSet {
    regular: krilla::text::Font,
    bold: krilla::text::Font,
    italic: krilla::text::Font,
    bold_italic: krilla::text::Font,
}

impl PdfFontSet {
    fn from_single(font: krilla::text::Font) -> Self {
        Self {
            regular: font.clone(),
            bold: font.clone(),
            italic: font.clone(),
            bold_italic: font,
        }
    }

    fn pick(&self, bold: bool, italic: bool) -> &krilla::text::Font {
        match (bold, italic) {
            (true, true) => &self.bold_italic,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            (false, false) => &self.regular,
        }
    }
}

static CACHED_FONT_SET: OnceLock<std::result::Result<PdfFontSet, String>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageLayout {
    Slides,
    Notes,
    Handouts { per_page: u8 },
}

impl Default for PageLayout {
    fn default() -> Self {
        Self::Slides
    }
}

#[derive(Clone, Debug)]
pub struct PdfOptions {
    pub layout: PageLayout,
    pub slides: Option<Vec<usize>>,
    pub include_hidden: bool,
    pub title: Option<String>,
    pub paper: (f64, f64),
    pub font_bytes: Option<Vec<u8>>,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            layout: PageLayout::Slides,
            slides: None,
            include_hidden: false,
            title: None,
            paper: (612.0, 792.0),
            font_bytes: None,
        }
    }
}

pub const PAPERS: [(&str, &str, (f64, f64)); 4] = [
    ("letter", "Letter (8.5 × 11 in)", (612.0, 792.0)),
    ("a4", "A4 (210 × 297 mm)", (595.28, 841.89)),
    ("legal", "Legal (8.5 × 14 in)", (612.0, 1008.0)),
    ("a3", "A3 (297 × 420 mm)", (841.89, 1190.55)),
];

pub fn paper_size(id: &str, landscape: bool) -> Option<(f64, f64)> {
    let (_, _, (w, h)) = PAPERS.iter().find(|p| p.0.eq_ignore_ascii_case(id.trim()))?;
    Some(if landscape { (*h, *w) } else { (*w, *h) })
}

pub fn parse_page_layout(layout: &str, handouts_per_page: Option<u8>) -> Option<PageLayout> {
    let norm = layout.trim().to_ascii_lowercase().replace('-', "_");
    match norm.as_str() {
        "slides" => Some(PageLayout::Slides),
        "notes" => Some(PageLayout::Notes),
        "handouts" => Some(PageLayout::Handouts {
            per_page: handouts_per_page.unwrap_or(3).clamp(1, 9),
        }),
        "handouts_1" | "handouts1" => Some(PageLayout::Handouts { per_page: 1 }),
        "handouts_2" | "handouts2" => Some(PageLayout::Handouts { per_page: 2 }),
        "handouts_3" | "handouts3" => Some(PageLayout::Handouts { per_page: 3 }),
        "handouts_4" | "handouts4" => Some(PageLayout::Handouts { per_page: 4 }),
        "handouts_6" | "handouts6" => Some(PageLayout::Handouts { per_page: 6 }),
        "handouts_9" | "handouts9" => Some(PageLayout::Handouts { per_page: 9 }),
        _ => None,
    }
}

pub fn parse_slides_range(spec: &str, total: usize) -> Result<Vec<usize>> {
    if total == 0 {
        return Err("deck has no slides".to_string());
    }
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("slides_range must not be empty".to_string());
    }
    let mut out = Vec::new();
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((a_str, b_str)) = token.split_once('-') {
            let start = a_str
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("invalid slide range start `{}`", a_str.trim()))?;
            let end = b_str
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("invalid slide range end `{}`", b_str.trim()))?;
            if start == 0 || end == 0 || start > end || end > total {
                return Err(format!(
                    "slide range `{token}` is out of bounds (1..={total})"
                ));
            }
            for one_based in start..=end {
                let idx = one_based - 1;
                if !out.contains(&idx) {
                    out.push(idx);
                }
            }
        } else {
            let one_based = token
                .parse::<usize>()
                .map_err(|_| format!("invalid slide number `{token}`"))?;
            if one_based == 0 || one_based > total {
                return Err(format!(
                    "slide number `{one_based}` is out of bounds (1..={total})"
                ));
            }
            let idx = one_based - 1;
            if !out.contains(&idx) {
                out.push(idx);
            }
        }
    }
    if out.is_empty() {
        return Err("no valid slides matched `slides_range`".to_string());
    }
    Ok(out)
}

pub fn notes_slide_box(paper: (f64, f64), aspect: f64) -> Rect {
    let (pw, ph) = paper;
    let mut w = (pw - 2.0 * 72.0).max(1.0);
    let mut h = w / aspect.max(0.01);
    let max_h = (ph * 0.5 - 54.0).max(1.0);
    if h > max_h {
        h = max_h;
        w = h * aspect;
    }
    let x = (pw - w) / 2.0;
    Rect::new(x, 54.0, x + w, 54.0 + h)
}

pub fn handout_boxes(per_page: u8, paper: (f64, f64), aspect: f64) -> Vec<Rect> {
    let (pw, ph) = paper;
    let (mx, top, bottom) = (54.0, 54.0, 54.0);
    let (cols, rows, notes) = match per_page {
        0 | 1 => (1, 1, false),
        2 => (1, 2, false),
        3 => (1, 3, true),
        4 => (2, 2, false),
        6 => (2, 3, false),
        _ => (3, 3, false),
    };
    let gap = 18.0;
    let aw = if notes {
        (pw - 2.0 * mx) * 0.5
    } else {
        pw - 2.0 * mx
    };
    let ah = ph - top - bottom - 18.0;
    let cw = (aw - gap * (cols as f64 - 1.0)) / cols as f64;
    let ch = (ah - gap * (rows as f64 - 1.0)) / rows as f64;
    let (w, h) = if cw / ch > aspect {
        (ch * aspect, ch)
    } else {
        (cw, cw / aspect)
    };
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let cx = mx + c as f64 * (cw + gap) + (cw - w) / 2.0;
            let cy = top + r as f64 * (ch + gap) + (ch - h) / 2.0;
            let cx = if notes { mx } else { cx };
            out.push(Rect::new(cx, cy, cx + w, cy + h));
        }
    }
    out
}

pub fn export_pdf_bytes(doc: &DeckDocument, opts: &PdfOptions) -> Result<Vec<u8>> {
    let slides: Vec<usize> = match &opts.slides {
        Some(v) => v.iter().copied().filter(|i| *i < doc.slides.len()).collect(),
        None => (0..doc.slides.len())
            .filter(|i| opts.include_hidden || !doc.slides[*i].hidden)
            .collect(),
    };
    if slides.is_empty() {
        return Err("nothing to export (no slides in range)".to_string());
    }

    let font_set = resolve_font_set(opts.font_bytes.as_deref())?;
    let font = &font_set.regular;
    let title = opts.title.clone().unwrap_or_else(|| doc.title.clone());
    let metadata = krilla::metadata::Metadata::new()
        .title(title)
        .creator("Arunika".to_string())
        .producer("Arunika".to_string())
        .authors(vec![doc.author.clone()]);
    let mut document = krilla::Document::new();
    document.set_metadata(metadata);

    let (sw, sh) = doc.aspect.dimensions_pt();
    let pages = plan_pages(opts, &slides, sw, sh);
    let outline = build_outline(doc, &pages);
    document.set_outline(outline);

    let total_selected = slides.len();
    for (page_idx, v) in pages.iter().enumerate() {
        let (pw, ph) = match opts.layout {
            PageLayout::Slides => (sw as f64, sh as f64),
            _ => opts.paper,
        };
        let size =
            krilla::geom::Size::from_wh(pw as f32, ph as f32).ok_or("invalid page size")?;
        let mut page = document.start_page_with(krilla::page::PageSettings::new(size));
        {
            let mut surf = page.surface();
            for (i, b) in v {
                draw_slide_placeholder(
                    &mut surf,
                    *i,
                    page_idx,
                    total_selected,
                    *b,
                    doc,
                    &font_set,
                )?;
                match opts.layout {
                    PageLayout::Slides => {}
                    PageLayout::Notes => {
                        stroke_rect(&mut surf, *b, "#CBD5E1", 0.75);
                        draw_notes_section(&mut surf, *i, *b, (pw, ph), doc, &font);
                    }
                    PageLayout::Handouts { per_page } => {
                        stroke_rect(&mut surf, *b, "#CBD5E1", 0.75);
                        draw_handout_chrome(&mut surf, *i, *b, (pw, ph), per_page == 3, &font);
                    }
                }
            }
            surf.finish();
        }
        page.finish();
    }

    document
        .finish()
        .map_err(|e| format!("PDF generation failed: {e:?}"))
}

fn plan_pages(
    opts: &PdfOptions,
    slides: &[usize],
    sw: f32,
    sh: f32,
) -> Vec<Vec<(usize, Rect)>> {
    match opts.layout {
        PageLayout::Slides => slides
            .iter()
            .map(|&i| vec![(i, Rect::new(0.0, 0.0, sw as f64, sh as f64))])
            .collect(),
        PageLayout::Notes => {
            let aspect = (sw / sh) as f64;
            let b = notes_slide_box(opts.paper, aspect);
            slides.iter().map(|&i| vec![(i, b)]).collect()
        }
        PageLayout::Handouts { per_page } => {
            let boxes = handout_boxes(per_page, opts.paper, (sw / sh) as f64);
            slides
                .chunks(boxes.len())
                .map(|c| c.iter().zip(&boxes).map(|(i, b)| (*i, *b)).collect())
                .collect()
        }
    }
}

fn build_outline(doc: &DeckDocument, pages: &[Vec<(usize, Rect)>]) -> krilla::outline::Outline {
    let mut outline = krilla::outline::Outline::new();
    for (p, v) in pages.iter().enumerate() {
        for (i, _) in v {
            let t = &doc.slides[*i].title;
            let label = if t.is_empty() {
                format!("Slide {}", i + 1)
            } else {
                format!("{}. {}", i + 1, t)
            };
            outline.push_child(krilla::outline::OutlineNode::new(
                label,
                krilla::destination::XyzDestination::new(
                    p,
                    krilla::geom::Point::from_xy(0.0, 0.0),
                ),
            ));
        }
    }
    outline
}

fn draw_notes_section(
    surf: &mut krilla::surface::Surface,
    slide_idx: usize,
    slide_box: Rect,
    paper: (f64, f64),
    doc: &DeckDocument,
    font: &krilla::text::Font,
) {
    let (pw, ph) = paper;
    let margin_x = 72.0_f32;
    let sep_y = (slide_box.y1 + 16.0) as f32;
    draw_line(
        surf,
        margin_x,
        sep_y,
        (pw as f32 - margin_x).max(margin_x + 10.0),
        sep_y,
        "#CBD5E1",
        0.75,
    );

    let slide = &doc.slides[slide_idx];
    let heading = if slide.title.trim().is_empty() {
        format!("Speaker Notes — Slide {}", slide_idx + 1)
    } else {
        format!(
            "Speaker Notes — Slide {}: {}",
            slide_idx + 1,
            slide.title.trim()
        )
    };
    surf.set_fill(Some(parse_color("#334155")));
    surf.draw_text(
        krilla::geom::Point::from_xy(margin_x, sep_y + 18.0),
        font.clone(),
        10.5,
        &heading,
        false,
        krilla::text::TextDirection::Auto,
    );

    let usable_w = (pw - (margin_x as f64) * 2.0).max(120.0);
    let max_chars = ((usable_w / 5.8).floor() as usize).max(24);
    let notes_raw = slide.notes.as_deref().unwrap_or("").trim();
    let lines = if notes_raw.is_empty() {
        surf.set_fill(Some(parse_color("#94A3B8")));
        vec!["(No speaker notes)".to_string()]
    } else {
        surf.set_fill(Some(parse_color("#1E293B")));
        wrap_lines(notes_raw, max_chars)
    };

    let mut y = sep_y + 38.0;
    let bottom_limit = ph as f32 - 48.0;
    for line in lines {
        if y > bottom_limit {
            break;
        }
        surf.draw_text(
            krilla::geom::Point::from_xy(margin_x, y),
            font.clone(),
            11.0,
            &line,
            false,
            krilla::text::TextDirection::Auto,
        );
        y += 15.0;
    }
}

fn draw_handout_chrome(
    surf: &mut krilla::surface::Surface,
    slide_idx: usize,
    slide_box: Rect,
    paper: (f64, f64),
    draw_note_lines: bool,
    font: &krilla::text::Font,
) {
    surf.set_fill(Some(parse_color("#64748B")));
    surf.draw_text(
        krilla::geom::Point::from_xy(slide_box.x0 as f32, slide_box.y1 as f32 + 10.5),
        font.clone(),
        8.5,
        &format!("{}", slide_idx + 1),
        false,
        krilla::text::TextDirection::Auto,
    );

    if draw_note_lines {
        let line_x0 = slide_box.x1 as f32 + 18.0;
        let line_x1 = (paper.0 as f32 - 54.0).max(line_x0 + 24.0);
        let top = slide_box.y0 as f32 + 16.0;
        let height = (slide_box.height() as f32 - 16.0).max(20.0);
        let step = height / 4.0;
        for row in 0..5 {
            let y = top + row as f32 * step;
            draw_line(surf, line_x0, y, line_x1, y, "#CBD5E1", 0.75);
        }
    }
}

fn estimate_text_width(text: &str, font_size: f32) -> f32 {
    let mut units = 0.0_f32;
    for ch in text.chars() {
        units += match ch {
            'i' | 'l' | 'I' | '1' | '.' | ',' | ':' | ';' | '!' | '|' => 0.28,
            'f' | 'j' | 'r' | 't' | ' ' | '-' | '(' | ')' => 0.36,
            'm' | 'w' | 'M' | 'W' | 'G' | 'Q' => 0.82,
            c if c.is_ascii_uppercase() => 0.66,
            _ => 0.54,
        };
    }
    units * font_size
}

fn aligned_x(x: f32, w: f32, text: &str, font_size: f32, align: TextAlign) -> f32 {
    let tw = estimate_text_width(text, font_size);
    match align {
        TextAlign::Left => x,
        TextAlign::Center => (x + (w - tw) * 0.5).max(x),
        TextAlign::Right => (x + w - tw).max(x),
    }
}

fn wrap_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                out.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    out
}

fn draw_line(
    surf: &mut krilla::surface::Surface,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    hex: &str,
    width: f32,
) {
    let mut pb = krilla::geom::PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(path) = pb.finish() {
        let mut stroke = parse_stroke(hex);
        stroke.width = width;
        surf.set_fill(None);
        surf.set_stroke(Some(stroke));
        surf.draw_path(&path);
        surf.set_stroke(None);
    }
}

fn stroke_rect(surf: &mut krilla::surface::Surface, r: Rect, hex: &str, width: f32) {
    let mut stroke = parse_stroke(hex);
    stroke.width = width;
    surf.set_fill(None);
    surf.set_stroke(Some(stroke));
    surf.draw_path(&rect_path(r));
    surf.set_stroke(None);
}

fn draw_slide_header(
    surf: &mut krilla::surface::Surface,
    slide_idx: usize,
    doc: &DeckDocument,
    sw: f32,
    sh: f32,
    font: &krilla::text::Font,
) {
    let slide = &doc.slides[slide_idx];
    let has_top_textbox = slide.elements.iter().any(|el| match el {
        SlideElement::TextBox { y_pt, paragraphs, .. } => {
            *y_pt < 100.0
                && !slide.title.trim().is_empty()
                && paragraphs
                    .iter()
                    .flat_map(|p| p.iter())
                    .map(|r| r.text.as_str())
                    .collect::<String>()
                    .contains(slide.title.trim())
        }
        _ => false,
    });
    if has_top_textbox || slide.title.trim().is_empty() {
        return;
    }

    match slide.layout {
        SlideLayout::Title | SlideLayout::SectionHeader => {
            let accent = if slide.layout == SlideLayout::SectionHeader {
                &doc.theme.accent_color
            } else {
                &doc.theme.primary_color
            };
            surf.set_fill(Some(parse_color(accent)));
            surf.draw_path(&rect_path(Rect::new(48.0, 0.0, 56.0, sh as f64)));

            let title_y = sh * 0.44;
            let title_x = aligned_x(80.0, sw - 160.0, slide.title.trim(), 30.0, TextAlign::Center);
            surf.set_fill(Some(parse_color(&doc.theme.primary_color)));
            surf.draw_text(
                krilla::geom::Point::from_xy(title_x, title_y),
                font.clone(),
                30.0,
                slide.title.trim(),
                false,
                krilla::text::TextDirection::Auto,
            );
            if let Some(sub) = slide.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let sub_x = aligned_x(80.0, sw - 160.0, sub, 16.0, TextAlign::Center);
                surf.set_fill(Some(parse_color(&doc.theme.accent_color)));
                surf.draw_text(
                    krilla::geom::Point::from_xy(sub_x, title_y + 34.0),
                    font.clone(),
                    16.0,
                    sub,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
        }
        _ => {
            surf.set_fill(Some(parse_color(&doc.theme.accent_color)));
            surf.draw_path(&rect_path(Rect::new(0.0, 0.0, sw as f64, 5.0)));

            surf.set_fill(Some(parse_color(&doc.theme.primary_color)));
            surf.draw_text(
                krilla::geom::Point::from_xy(48.0, 52.0),
                font.clone(),
                24.0,
                slide.title.trim(),
                false,
                krilla::text::TextDirection::Auto,
            );
            if let Some(sub) = slide.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                surf.set_fill(Some(parse_color("#64748B")));
                surf.draw_text(
                    krilla::geom::Point::from_xy(48.0, 76.0),
                    font.clone(),
                    13.0,
                    sub,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
            draw_line(surf, 48.0, 88.0, sw - 48.0, 88.0, "#E2E8F0", 1.0);
        }
    }
}

fn draw_slide_placeholder(
    surf: &mut krilla::surface::Surface,
    slide_idx: usize,
    _page_idx: usize,
    total_selected: usize,
    bounds: Rect,
    doc: &DeckDocument,
    font_set: &PdfFontSet,
) -> Result<()> {
    let font = &font_set.regular;
    let slide = &doc.slides[slide_idx];
    let (sw, sh) = doc.aspect.dimensions_pt();
    let sx = bounds.width() as f32 / sw.max(1.0);
    let sy = bounds.height() as f32 / sh.max(1.0);
    let transform =
        krilla::geom::Transform::from_row(sx, 0.0, 0.0, sy, bounds.x0 as f32, bounds.y0 as f32);
    surf.push_transform(&transform);
    surf.set_fill(Some(parse_color(
        slide
            .background_color
            .as_deref()
            .unwrap_or(&doc.theme.bg_color),
    )));
    surf.draw_path(&rect_path(Rect::new(0.0, 0.0, sw as f64, sh as f64)));

    draw_slide_header(surf, slide_idx, doc, sw, sh, font);

    for element in &slide.elements {
        match element {
            SlideElement::TextBox {
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                paragraphs,
                fill_color,
                bullet,
                align,
            } => {
                if let Some(color) = fill_color {
                    surf.set_fill(Some(parse_color(color)));
                    surf.draw_path(&rect_path(Rect::new(
                        *x_pt as f64,
                        *y_pt as f64,
                        (*x_pt + *w_pt) as f64,
                        (*y_pt + *h_pt) as f64,
                    )));
                }
                let max_y = *y_pt + *h_pt;
                let mut y = *y_pt + 18.0;
                for paragraph in paragraphs {
                    let has_text = paragraph.iter().any(|run| !run.text.is_empty());
                    if !has_text {
                        y += 10.0;
                        continue;
                    }
                    let lines = layout_styled_paragraph_lines(
                        paragraph,
                        *bullet,
                        *w_pt,
                        &doc.theme.text_color,
                    );
                    for line in lines {
                        if *h_pt > 0.0 && y > max_y {
                            break;
                        }
                        let line_max_size = line
                            .iter()
                            .map(|seg| seg.size)
                            .fold(14.0_f32, f32::max);
                        let line_width: f32 = line
                            .iter()
                            .map(|seg| estimate_text_width(&seg.text, seg.size))
                            .sum();
                        let mut cur_x = match align {
                            TextAlign::Left => *x_pt,
                            TextAlign::Center => *x_pt + ((*w_pt - line_width) * 0.5).max(0.0),
                            TextAlign::Right => *x_pt + (*w_pt - line_width).max(0.0),
                        };
                        for seg in &line {
                            let seg_font = font_set.pick(seg.bold, seg.italic);
                            surf.set_fill(Some(parse_color(&seg.color)));
                            surf.draw_text(
                                krilla::geom::Point::from_xy(cur_x, y),
                                seg_font.clone(),
                                seg.size,
                                &seg.text,
                                false,
                                krilla::text::TextDirection::Auto,
                            );
                            let seg_w = estimate_text_width(&seg.text, seg.size);
                            if seg.underline {
                                draw_line(surf, cur_x, y + 2.0, cur_x + seg_w, y + 2.0, &seg.color, 0.8);
                            }
                            cur_x += seg_w;
                        }
                        y += line_max_size * 1.35;
                    }
                }
            }
            SlideElement::Shape {
                shape,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                fill_color,
                line_color,
                text,
                opacity,
                rotation_deg,
                gradient_end_color,
                gradient_angle_deg,
                line_dashed,
            } => {
                let shape_bounds = Rect::new(
                    *x_pt as f64,
                    *y_pt as f64,
                    (*x_pt + *w_pt) as f64,
                    (*y_pt + *h_pt) as f64,
                );
                let path = shape_path(*shape, shape_bounds);
                let has_rot = rotation_deg.is_some_and(|d| d.abs() > 0.01);
                if let Some(deg) = rotation_deg.filter(|d| d.abs() > 0.01) {
                    let cx = *x_pt + *w_pt * 0.5;
                    let cy = *y_pt + *h_pt * 0.5;
                    surf.push_transform(&krilla::geom::Transform::from_rotate_at(deg, cx, cy));
                }
                let alpha = opacity
                    .unwrap_or(1.0)
                    .clamp(0.0, 1.0);
                let norm_alpha = krilla::num::NormalizedF32::new(alpha)
                    .unwrap_or(krilla::num::NormalizedF32::ONE);
                if let Some(color) = fill_color {
                    let fill = if let Some(end_color) = gradient_end_color {
                        build_linear_gradient_fill(
                            color,
                            end_color,
                            gradient_angle_deg.unwrap_or(0.0),
                            shape_bounds,
                            norm_alpha,
                        )
                    } else {
                        let mut f = parse_color(color);
                        f.opacity = norm_alpha;
                        f
                    };
                    surf.set_fill(Some(fill));
                    surf.draw_path(&path);
                }
                if let Some(color) = line_color {
                    surf.set_fill(None);
                    let mut stroke = parse_stroke(color);
                    stroke.opacity = norm_alpha;
                    if line_dashed.unwrap_or(false) {
                        stroke.dash = Some(krilla::paint::StrokeDash {
                            array: vec![5.0, 3.0],
                            offset: 0.0,
                        });
                    }
                    surf.set_stroke(Some(stroke));
                    surf.draw_path(&path);
                    surf.set_stroke(None);
                }
                if !text.is_empty() {
                    let size = 14.0_f32;
                    let tx = aligned_x(*x_pt + 6.0, (*w_pt - 12.0).max(10.0), text, size, TextAlign::Center);
                    let ty = *y_pt + (*h_pt * 0.5) + (size * 0.35);
                    let txt_color = if fill_color.is_some() {
                        "#FFFFFF"
                    } else {
                        &doc.theme.text_color
                    };
                    let mut txt_fill = parse_color(txt_color);
                    txt_fill.opacity = norm_alpha;
                    surf.set_fill(Some(txt_fill));
                    surf.draw_text(
                        krilla::geom::Point::from_xy(tx, ty),
                        font.clone(),
                        size,
                        text,
                        false,
                        krilla::text::TextDirection::Auto,
                    );
                }
                if has_rot {
                    surf.pop();
                }
            }
            SlideElement::Table {
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                rows,
                has_header,
            } => {
                let row_h = *h_pt / rows.len().max(1) as f32;
                let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let col_w = *w_pt / cols as f32;
                for (ri, row) in rows.iter().enumerate() {
                    for (ci, cell) in row.iter().enumerate() {
                        let rect = Rect::new(
                            (*x_pt + ci as f32 * col_w) as f64,
                            (*y_pt + ri as f32 * row_h) as f64,
                            (*x_pt + (ci + 1) as f32 * col_w) as f64,
                            (*y_pt + (ri + 1) as f32 * row_h) as f64,
                        );
                        if *has_header && ri == 0 {
                            surf.set_fill(Some(parse_color(&doc.theme.primary_color)));
                            surf.draw_path(&rect_path(rect));
                        } else if ri % 2 == 1 {
                            surf.set_fill(Some(parse_color("#F8FAFC")));
                            surf.draw_path(&rect_path(rect));
                        }
                        surf.set_fill(None);
                        surf.set_stroke(Some(parse_stroke("#CBD5E1")));
                        surf.draw_path(&rect_path(rect));
                        surf.set_stroke(None);
                        let cell_color = if *has_header && ri == 0 {
                            "#FFFFFF"
                        } else {
                            doc.theme.text_color.as_str()
                        };
                        let max_chars = ((col_w - 8.0) / 5.6).floor().max(4.0) as usize;
                        surf.set_fill(Some(parse_color(cell_color)));
                        for (li, line) in wrap_lines(cell, max_chars).into_iter().take(3).enumerate() {
                            surf.draw_text(
                                krilla::geom::Point::from_xy(
                                    rect.x0 as f32 + 5.0,
                                    rect.y0 as f32 + 14.0 + li as f32 * 12.0,
                                ),
                                font.clone(),
                                10.0,
                                &line,
                                false,
                                krilla::text::TextDirection::Auto,
                            );
                        }
                    }
                }
            }
            SlideElement::Chart {
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                chart,
            } => draw_chart(surf, *x_pt, *y_pt, *w_pt, *h_pt, chart, doc, font),
            SlideElement::SmartArt {
                smart_kind,
                items,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
            } => draw_smartart(surf, *smart_kind, items, *x_pt, *y_pt, *w_pt, *h_pt, doc, font),
            SlideElement::Image {
                media_id,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                alt,
            } => {
                let decoded = doc.media.get(media_id).and_then(|bytes| {
                    krilla::image::Image::from_png(bytes.clone().into(), true)
                        .or_else(|_| krilla::image::Image::from_jpeg(bytes.clone().into(), true))
                        .or_else(|_| krilla::image::Image::from_gif(bytes.clone().into(), true))
                        .or_else(|_| krilla::image::Image::from_webp(bytes.clone().into(), true))
                        .ok()
                });
                if let (Some(image), Some(sz)) = (decoded, krilla::geom::Size::from_wh(*w_pt, *h_pt)) {
                    surf.push_transform(&krilla::geom::Transform::from_translate(*x_pt, *y_pt));
                    surf.draw_image(image, sz);
                    surf.pop();
                } else {
                    let rect = Rect::new(
                        *x_pt as f64,
                        *y_pt as f64,
                        (*x_pt + *w_pt) as f64,
                        (*y_pt + *h_pt) as f64,
                    );
                    surf.set_fill(Some(parse_color("#F1F5F9")));
                    surf.draw_path(&rect_path(rect));
                    stroke_rect(surf, rect, "#CBD5E1", 1.0);
                    let label = if alt.trim().is_empty() {
                        format!("[image: {}]", media_id)
                    } else {
                        format!("[image: {}]", alt.trim())
                    };
                    surf.set_fill(Some(parse_color("#64748B")));
                    surf.draw_text(
                        krilla::geom::Point::from_xy(*x_pt + 10.0, *y_pt + (*h_pt * 0.5).max(16.0)),
                        font.clone(),
                        11.0,
                        &label,
                        false,
                        krilla::text::TextDirection::Auto,
                    );
                }
            }
            SlideElement::Media {
                media_kind,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                label,
                ..
            } => {
                let rect = Rect::new(
                    *x_pt as f64,
                    *y_pt as f64,
                    (*x_pt + *w_pt) as f64,
                    (*y_pt + *h_pt) as f64,
                );
                surf.set_fill(Some(parse_color("#0F172A")));
                surf.draw_path(&rect_path(rect));
                stroke_rect(surf, rect, "#475569", 1.0);
                let tag = match media_kind {
                    MediaKind::Audio => "Audio",
                    MediaKind::Video => "Video",
                };
                let caption = if label.trim().is_empty() {
                    format!("[{tag}]")
                } else {
                    format!("[{tag}: {}]", label.trim())
                };
                let tx = aligned_x(*x_pt + 8.0, (*w_pt - 16.0).max(16.0), &caption, 12.0, TextAlign::Center);
                surf.set_fill(Some(parse_color("#E2E8F0")));
                surf.draw_text(
                    krilla::geom::Point::from_xy(tx, *y_pt + *h_pt * 0.5 + 4.0),
                    font.clone(),
                    12.0,
                    &caption,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
        }
    }

    if total_selected > 1 {
        let footer = format!("{} / {}", slide_idx + 1, doc.slides.len());
        surf.set_fill(Some(parse_color("#94A3B8")));
        surf.draw_text(
            krilla::geom::Point::from_xy(sw - 64.0, sh - 16.0),
            font.clone(),
            9.0,
            &footer,
            false,
            krilla::text::TextDirection::Auto,
        );
    }

    surf.pop();
    Ok(())
}

fn draw_smartart(
    surf: &mut krilla::surface::Surface,
    kind: SmartArtKind,
    items: &[String],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    doc: &DeckDocument,
    font: &krilla::text::Font,
) {
    if items.is_empty() {
        return;
    }
    let palette = series_palette(doc);
    match kind {
        SmartArtKind::Hierarchy => {
            let root_w = (w * 0.42).max(80.0);
            let root_h = (h * 0.34).max(28.0);
            let root_x = x + (w - root_w) * 0.5;
            let root_rect = Rect::new(root_x as f64, y as f64, (root_x + root_w) as f64, (y + root_h) as f64);
            surf.set_fill(Some(parse_color(palette[0])));
            surf.draw_path(&shape_path(ShapeKind::RoundRect, root_rect));
            let tx = aligned_x(root_x + 4.0, root_w - 8.0, &items[0], 12.0, TextAlign::Center);
            surf.set_fill(Some(parse_color("#FFFFFF")));
            surf.draw_text(
                krilla::geom::Point::from_xy(tx, y + root_h * 0.5 + 4.0),
                font.clone(),
                12.0,
                &items[0],
                false,
                krilla::text::TextDirection::Auto,
            );
            let children = &items[1..];
            if !children.is_empty() {
                let child_y = y + h * 0.56;
                let child_h = (h * 0.36).max(26.0);
                let col_w = w / children.len() as f32;
                let mid_y = y + root_h + (child_y - (y + root_h)) * 0.5;
                draw_line(surf, x + w * 0.5, y + root_h, x + w * 0.5, mid_y, "#94A3B8", 1.0);
                for (ci, item) in children.iter().enumerate() {
                    let cx0 = x + ci as f32 * col_w + 4.0;
                    let cw = (col_w - 8.0).max(24.0);
                    let cx_mid = cx0 + cw * 0.5;
                    draw_line(surf, x + w * 0.5, mid_y, cx_mid, mid_y, "#94A3B8", 1.0);
                    draw_line(surf, cx_mid, mid_y, cx_mid, child_y, "#94A3B8", 1.0);
                    let rect = Rect::new(cx0 as f64, child_y as f64, (cx0 + cw) as f64, (child_y + child_h) as f64);
                    surf.set_fill(Some(parse_color(palette[(ci + 1) % palette.len()])));
                    surf.draw_path(&shape_path(ShapeKind::RoundRect, rect));
                    let c_tx = aligned_x(cx0 + 4.0, cw - 8.0, item, 11.0, TextAlign::Center);
                    surf.set_fill(Some(parse_color("#FFFFFF")));
                    surf.draw_text(
                        krilla::geom::Point::from_xy(c_tx, child_y + child_h * 0.5 + 4.0),
                        font.clone(),
                        11.0,
                        item,
                        false,
                        krilla::text::TextDirection::Auto,
                    );
                }
            }
        }
        SmartArtKind::Matrix => {
            let cols = if items.len() <= 2 { items.len() } else { 2 };
            let rows = (items.len() + cols - 1) / cols.max(1);
            let cw = w / cols.max(1) as f32;
            let rh = h / rows.max(1) as f32;
            for (idx, item) in items.iter().enumerate() {
                let r = idx / cols.max(1);
                let c = idx % cols.max(1);
                let rx = x + c as f32 * cw + 4.0;
                let ry = y + r as f32 * rh + 4.0;
                let rw = (cw - 8.0).max(20.0);
                let rht = (rh - 8.0).max(20.0);
                let rect = Rect::new(rx as f64, ry as f64, (rx + rw) as f64, (ry + rht) as f64);
                surf.set_fill(Some(parse_color(palette[idx % palette.len()])));
                surf.draw_path(&shape_path(ShapeKind::RoundRect, rect));
                let tx = aligned_x(rx + 4.0, rw - 8.0, item, 11.5, TextAlign::Center);
                surf.set_fill(Some(parse_color("#FFFFFF")));
                surf.draw_text(
                    krilla::geom::Point::from_xy(tx, ry + rht * 0.5 + 4.0),
                    font.clone(),
                    11.5,
                    item,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
        }
        SmartArtKind::Pyramid => {
            let n = items.len().max(1);
            let layer_h = h / n as f32;
            for (idx, item) in items.iter().enumerate() {
                let frac = (idx + 1) as f32 / n as f32;
                let lw = (w * (0.35 + 0.65 * frac)).min(w);
                let lx = x + (w - lw) * 0.5;
                let ly = y + idx as f32 * layer_h + 2.0;
                let rect = Rect::new(lx as f64, ly as f64, (lx + lw) as f64, (ly + layer_h - 4.0) as f64);
                surf.set_fill(Some(parse_color(palette[idx % palette.len()])));
                surf.draw_path(&rect_path(rect));
                let tx = aligned_x(lx + 4.0, lw - 8.0, item, 11.5, TextAlign::Center);
                surf.set_fill(Some(parse_color("#FFFFFF")));
                surf.draw_text(
                    krilla::geom::Point::from_xy(tx, ly + (layer_h - 4.0) * 0.5 + 4.0),
                    font.clone(),
                    11.5,
                    item,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
        }
        SmartArtKind::Cycle => {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let radius = (w.min(h) * 0.34).max(32.0);
            let node_w = (w * 0.24).clamp(60.0, 140.0);
            let node_h = 30.0_f32;
            let n = items.len().max(1);
            for idx in 0..n {
                let a0 = -std::f32::consts::FRAC_PI_2
                    + (idx as f32 / n as f32) * std::f32::consts::TAU;
                let a1 = -std::f32::consts::FRAC_PI_2
                    + (((idx + 1) % n) as f32 / n as f32) * std::f32::consts::TAU;
                draw_line(
                    surf,
                    cx + radius * a0.cos(),
                    cy + radius * a0.sin(),
                    cx + radius * a1.cos(),
                    cy + radius * a1.sin(),
                    "#94A3B8",
                    1.2,
                );
            }
            for (idx, item) in items.iter().enumerate() {
                let angle = -std::f32::consts::FRAC_PI_2
                    + (idx as f32 / n as f32) * std::f32::consts::TAU;
                let nx = cx + radius * angle.cos() - node_w * 0.5;
                let ny = cy + radius * angle.sin() - node_h * 0.5;
                let rect = Rect::new(nx as f64, ny as f64, (nx + node_w) as f64, (ny + node_h) as f64);
                surf.set_fill(Some(parse_color(palette[idx % palette.len()])));
                surf.draw_path(&shape_path(ShapeKind::RoundRect, rect));
                let tx = aligned_x(nx + 4.0, node_w - 8.0, item, 10.5, TextAlign::Center);
                surf.set_fill(Some(parse_color("#FFFFFF")));
                surf.draw_text(
                    krilla::geom::Point::from_xy(tx, ny + node_h * 0.5 + 3.5),
                    font.clone(),
                    10.5,
                    item,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
        }
        SmartArtKind::List => {
            let row_h = (h / items.len().max(1) as f32).min(48.0);
            for (idx, item) in items.iter().enumerate() {
                let ry = y + idx as f32 * row_h + 3.0;
                let rh = (row_h - 6.0).max(20.0);
                let rect = Rect::new(x as f64, ry as f64, (x + w) as f64, (ry + rh) as f64);
                surf.set_fill(Some(parse_color("#F1F5F9")));
                surf.draw_path(&rect_path(rect));
                surf.set_fill(Some(parse_color(palette[idx % palette.len()])));
                surf.draw_path(&rect_path(Rect::new(x as f64, ry as f64, (x + 6.0) as f64, (ry + rh) as f64)));
                surf.set_fill(Some(parse_color(&doc.theme.text_color)));
                surf.draw_text(
                    krilla::geom::Point::from_xy(x + 14.0, ry + rh * 0.5 + 4.0),
                    font.clone(),
                    11.5,
                    item,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
        }
        SmartArtKind::Process => {
            let gap = 14.0_f32;
            let n = items.len().max(1);
            let box_w = ((w - gap * (n.saturating_sub(1)) as f32) / n as f32).max(24.0);
            for (i, item) in items.iter().enumerate() {
                let bx = x + i as f32 * (box_w + gap);
                let rect = Rect::new(bx as f64, y as f64, (bx + box_w) as f64, (y + h) as f64);
                surf.set_fill(Some(parse_color(palette[i % palette.len()])));
                surf.draw_path(&shape_path(ShapeKind::RoundRect, rect));
                let tx = aligned_x(bx + 4.0, box_w - 8.0, item, 11.5, TextAlign::Center);
                surf.set_fill(Some(parse_color("#FFFFFF")));
                surf.draw_text(
                    krilla::geom::Point::from_xy(tx, y + h * 0.5 + 4.0),
                    font.clone(),
                    11.5,
                    item,
                    false,
                    krilla::text::TextDirection::Auto,
                );
                if i + 1 < n {
                    let ax0 = bx + box_w + 2.0;
                    let ax1 = ax0 + gap - 4.0;
                    let ay = y + h * 0.5;
                    draw_line(surf, ax0, ay, ax1, ay, "#64748B", 1.5);
                }
            }
        }
    }
}

struct StyledLineSegment {
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    color: String,
    size: f32,
}

fn layout_styled_paragraph_lines(
    paragraph: &[crate::model::TextRun],
    bullet: bool,
    max_width_pt: f32,
    default_color: &str,
) -> Vec<Vec<StyledLineSegment>> {
    let limit = max_width_pt.max(24.0);
    let mut lines: Vec<Vec<StyledLineSegment>> = vec![Vec::new()];
    let mut cur_w = 0.0_f32;
    let mut need_bullet = bullet;

    for run in paragraph {
        if run.text.is_empty() && !need_bullet {
            continue;
        }
        let size = run.font_size_pt.unwrap_or(18.0);
        let color = run.color.as_deref().unwrap_or(default_color).to_string();
        let mut raw = run.text.clone();
        if need_bullet {
            raw = format!("• {}", raw);
            need_bullet = false;
        }

        for word in raw.split_inclusive(' ') {
            let word_w = estimate_text_width(word, size);
            let current_line = lines.last().unwrap();
            if !current_line.is_empty() && cur_w + word_w > limit {
                lines.push(Vec::new());
                cur_w = 0.0;
            }
            let target_line = lines.last_mut().unwrap();
            if let Some(last_seg) = target_line.last_mut() {
                if last_seg.bold == run.bold
                    && last_seg.italic == run.italic
                    && last_seg.underline == run.underline
                    && last_seg.color == color
                    && (last_seg.size - size).abs() < 0.01
                {
                    last_seg.text.push_str(word);
                    cur_w += word_w;
                    continue;
                }
            }
            target_line.push(StyledLineSegment {
                text: word.to_string(),
                bold: run.bold,
                italic: run.italic,
                underline: run.underline,
                color: color.clone(),
                size,
            });
            cur_w += word_w;
        }
    }

    lines.retain(|l| !l.is_empty());
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

fn resolve_font_set(custom_bytes: Option<&[u8]>) -> Result<PdfFontSet> {
    if let Some(bytes) = custom_bytes {
        let font = krilla::text::Font::new(bytes.to_vec().into(), 0)
            .ok_or_else(|| "failed to parse provided PDF font bytes".to_string())?;
        return Ok(PdfFontSet::from_single(font));
    }
    CACHED_FONT_SET.get_or_init(load_font_set).clone()
}

fn load_font_variant(names: &[&str], fixed_paths: &[&str]) -> Option<krilla::text::Font> {
    let mut candidates = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        let fonts_dir = std::path::PathBuf::from(windir).join("Fonts");
        for name in names {
            candidates.push(fonts_dir.join(name));
        }
    }
    for fixed in fixed_paths {
        candidates.push(std::path::PathBuf::from(fixed));
    }
    for path in candidates {
        if let Ok(data) = std::fs::read(&path) {
            if let Some(font) = krilla::text::Font::new(data.into(), 0) {
                return Some(font);
            }
        }
    }
    None
}

fn load_font_set() -> Result<PdfFontSet> {
    let regular = load_font_variant(
        &["arial.ttf", "segoeui.ttf", "calibri.ttf", "tahoma.ttf", "verdana.ttf"],
        &[
            "C:\\Windows\\Fonts\\arial.ttf",
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "/Library/Fonts/Arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        ],
    )
    .ok_or_else(|| "no usable system TrueType/OpenType font found for PDF text rendering".to_string())?;

    let bold = load_font_variant(
        &["arialbd.ttf", "segoeuib.ttf", "calibrib.ttf", "tahomabd.ttf", "verdanab.ttf"],
        &[
            "C:\\Windows\\Fonts\\arialbd.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ],
    )
    .unwrap_or_else(|| regular.clone());

    let italic = load_font_variant(
        &["ariali.ttf", "segoeuii.ttf", "calibrii.ttf", "verdanai.ttf"],
        &[
            "C:\\Windows\\Fonts\\ariali.ttf",
            "/System/Library/Fonts/Supplemental/Arial Italic.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Italic.ttf",
        ],
    )
    .unwrap_or_else(|| regular.clone());

    let bold_italic = load_font_variant(
        &["arialbi.ttf", "segoeuiz.ttf", "calibriz.ttf", "verdanaz.ttf"],
        &[
            "C:\\Windows\\Fonts\\arialbi.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold Italic.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-BoldOblique.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-BoldItalic.ttf",
        ],
    )
    .unwrap_or_else(|| bold.clone());

    Ok(PdfFontSet {
        regular,
        bold,
        italic,
        bold_italic,
    })
}

fn parse_rgb_color(hex: &str) -> krilla::color::rgb::Color {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            return krilla::color::rgb::Color::new(r, g, b);
        }
    }
    krilla::color::rgb::Color::new(0, 0, 0)
}

fn build_linear_gradient_fill(
    start_hex: &str,
    end_hex: &str,
    angle_deg: f32,
    bounds: Rect,
    opacity: krilla::num::NormalizedF32,
) -> krilla::paint::Fill {
    let rad = angle_deg.to_radians();
    let cx = (bounds.x0 + bounds.x1) as f32 * 0.5;
    let cy = (bounds.y0 + bounds.y1) as f32 * 0.5;
    let hw = bounds.width() as f32 * 0.5;
    let hh = bounds.height() as f32 * 0.5;
    let dx = rad.cos() * hw;
    let dy = rad.sin() * hh;
    let gradient = krilla::paint::LinearGradient {
        x1: cx - dx,
        y1: cy - dy,
        x2: cx + dx,
        y2: cy + dy,
        transform: krilla::geom::Transform::identity(),
        spread_method: krilla::paint::SpreadMethod::Pad,
        stops: vec![
            krilla::paint::Stop {
                offset: krilla::num::NormalizedF32::ZERO,
                color: parse_rgb_color(start_hex).into(),
                opacity: krilla::num::NormalizedF32::ONE,
            },
            krilla::paint::Stop {
                offset: krilla::num::NormalizedF32::ONE,
                color: parse_rgb_color(end_hex).into(),
                opacity: krilla::num::NormalizedF32::ONE,
            },
        ],
        anti_alias: true,
    };
    krilla::paint::Fill {
        paint: gradient.into(),
        opacity,
        ..Default::default()
    }
}

fn parse_stroke(hex: &str) -> krilla::paint::Stroke {
    krilla::paint::Stroke {
        paint: parse_color(hex).paint,
        ..Default::default()
    }
}

fn polygon_path(pts: &[(f32, f32)]) -> krilla::geom::Path {
    let mut pb = krilla::geom::PathBuilder::new();
    if let Some(&(first_x, first_y)) = pts.first() {
        pb.move_to(first_x, first_y);
        for &(px, py) in &pts[1..] {
            pb.line_to(px, py);
        }
        pb.close();
    }
    pb.finish().unwrap()
}

fn shape_path(shape: ShapeKind, bounds: Rect) -> krilla::geom::Path {
    let mut pb = krilla::geom::PathBuilder::new();
    let x0 = bounds.x0 as f32;
    let y0 = bounds.y0 as f32;
    let x1 = bounds.x1 as f32;
    let y1 = bounds.y1 as f32;
    let w = (x1 - x0).max(1.0);
    let h = (y1 - y0).max(1.0);
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;

    match shape {
        ShapeKind::RoundRect => {
            let r = (w.min(h) * 0.16).min(14.0);
            let k = r * 0.5522848;
            pb.move_to(x0 + r, y0);
            pb.line_to(x1 - r, y0);
            pb.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
            pb.line_to(x1, y1 - r);
            pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
            pb.line_to(x0 + r, y1);
            pb.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
            pb.line_to(x0, y0 + r);
            pb.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
            pb.close();
        }
        ShapeKind::Ellipse => {
            let rx = w * 0.5;
            let ry = h * 0.5;
            let k = 0.5522848;
            pb.move_to(cx + rx, cy);
            pb.cubic_to(cx + rx, cy + ry * k, cx + rx * k, cy + ry, cx, cy + ry);
            pb.cubic_to(cx - rx * k, cy + ry, cx - rx, cy + ry * k, cx - rx, cy);
            pb.cubic_to(cx - rx, cy - ry * k, cx - rx * k, cy - ry, cx, cy - ry);
            pb.cubic_to(cx + rx * k, cy - ry, cx + rx, cy - ry * k, cx + rx, cy);
            pb.close();
        }
        ShapeKind::Triangle => {
            return polygon_path(&[(cx, y0), (x1, y1), (x0, y1)]);
        }
        ShapeKind::Diamond => {
            return polygon_path(&[(cx, y0), (x1, cy), (cx, y1), (x0, cy)]);
        }
        ShapeKind::Pentagon => {
            let pts: Vec<(f32, f32)> = (0..5)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                    (cx + w * 0.5 * a.cos(), cy + h * 0.5 * a.sin())
                })
                .collect();
            return polygon_path(&pts);
        }
        ShapeKind::Hexagon => {
            return polygon_path(&[
                (x0 + w * 0.25, y0),
                (x0 + w * 0.75, y0),
                (x1, cy),
                (x0 + w * 0.75, y1),
                (x0 + w * 0.25, y1),
                (x0, cy),
            ]);
        }
        ShapeKind::Star5 => {
            let pts: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let r = if i % 2 == 0 { 0.5 } else { 0.21 };
                    (cx + w * r * a.cos(), cy + h * r * a.sin())
                })
                .collect();
            return polygon_path(&pts);
        }
        ShapeKind::RightArrow => {
            let head = x0 + w * 0.62;
            return polygon_path(&[
                (x0, y0 + h * 0.28),
                (head, y0 + h * 0.28),
                (head, y0),
                (x1, cy),
                (head, y1),
                (head, y0 + h * 0.72),
                (x0, y0 + h * 0.72),
            ]);
        }
        ShapeKind::LeftArrow => {
            let head = x0 + w * 0.38;
            return polygon_path(&[
                (x0, cy),
                (head, y0),
                (head, y0 + h * 0.28),
                (x1, y0 + h * 0.28),
                (x1, y0 + h * 0.72),
                (head, y0 + h * 0.72),
                (head, y1),
            ]);
        }
        ShapeKind::UpArrow => {
            let head = y0 + h * 0.38;
            return polygon_path(&[
                (cx, y0),
                (x1, head),
                (x0 + w * 0.72, head),
                (x0 + w * 0.72, y1),
                (x0 + w * 0.28, y1),
                (x0 + w * 0.28, head),
                (x0, head),
            ]);
        }
        ShapeKind::DownArrow => {
            let head = y0 + h * 0.62;
            return polygon_path(&[
                (x0 + w * 0.28, y0),
                (x0 + w * 0.72, y0),
                (x0 + w * 0.72, head),
                (x1, head),
                (cx, y1),
                (x0, head),
                (x0 + w * 0.28, head),
            ]);
        }
        ShapeKind::Callout => {
            let body_b = y0 + h * 0.76;
            return polygon_path(&[
                (x0, y0),
                (x1, y0),
                (x1, body_b),
                (x0 + w * 0.45, body_b),
                (x0 + w * 0.24, y1),
                (x0 + w * 0.28, body_b),
                (x0, body_b),
            ]);
        }
        ShapeKind::Cloud => {
            let rx = w * 0.5;
            let ry = h * 0.5;
            pb.move_to(x0 + w * 0.22, y0 + h * 0.78);
            pb.cubic_to(x0, y0 + h * 0.78, x0, y0 + h * 0.38, x0 + w * 0.24, y0 + h * 0.38);
            pb.cubic_to(x0 + w * 0.28, y0 + h * 0.08, x0 + w * 0.66, y0 + h * 0.06, x0 + w * 0.72, y0 + h * 0.34);
            pb.cubic_to(x0 + rx + rx * 0.98, y0 + h * 0.34, x1, y0 + h * 0.78, x0 + w * 0.76, y0 + h * 0.78);
            pb.cubic_to(x0 + w * 0.62, y0 + cy * 0.0 + h * 0.90, x0 + w * 0.36, y0 + ry + ry * 0.75, x0 + w * 0.22, y0 + h * 0.78);
            pb.close();
        }
        ShapeKind::Heart => {
            pb.move_to(cx, y1);
            pb.cubic_to(x0, y0 + h * 0.62, x0, y0 + h * 0.08, cx, y0 + h * 0.32);
            pb.cubic_to(x1, y0 + h * 0.08, x1, y0 + h * 0.62, cx, y1);
            pb.close();
        }
        ShapeKind::Plus => {
            let (xa, xb) = (x0 + w * 0.33, x0 + w * 0.67);
            let (ya, yb) = (y0 + h * 0.33, y0 + h * 0.67);
            return polygon_path(&[
                (xa, y0),
                (xb, y0),
                (xb, ya),
                (x1, ya),
                (x1, yb),
                (xb, yb),
                (xb, y1),
                (xa, y1),
                (xa, yb),
                (x0, yb),
                (x0, ya),
                (xa, ya),
            ]);
        }
        ShapeKind::Minus => {
            return polygon_path(&[
                (x0, y0 + h * 0.38),
                (x1, y0 + h * 0.38),
                (x1, y0 + h * 0.62),
                (x0, y0 + h * 0.62),
            ]);
        }
        ShapeKind::Line | ShapeKind::Connector => {
            pb.move_to(x0, y0);
            pb.line_to(x1, y1);
        }
        ShapeKind::Rect => {
            pb.move_to(x0, y0);
            pb.line_to(x1, y0);
            pb.line_to(x1, y1);
            pb.line_to(x0, y1);
            pb.close();
        }
    }
    pb.finish().unwrap()
}

fn series_palette(doc: &DeckDocument) -> [&str; 6] {
    [
        doc.theme.accent_color.as_str(),
        doc.theme.primary_color.as_str(),
        "#0EA5E9",
        "#10B981",
        "#F59E0B",
        "#8B5CF6",
    ]
}

fn draw_chart(
    surf: &mut krilla::surface::Surface,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    chart: &SlideChart,
    doc: &DeckDocument,
    font: &krilla::text::Font,
) {
    let palette = series_palette(doc);
    surf.set_fill(Some(parse_color(&doc.theme.text_color)));
    surf.draw_text(
        krilla::geom::Point::from_xy(x, y + 14.0),
        font.clone(),
        13.0,
        &chart.title,
        false,
        krilla::text::TextDirection::Auto,
    );

    let has_legend = chart.legend != ChartLegendPos::None && !chart.series.is_empty();
    let plot_x = x + if chart.y_axis_title.is_some() { 38.0 } else { 28.0 };
    let plot_y = y + 24.0;
    let legend_h = if has_legend { 22.0 } else { 0.0 };
    let plot_w = (w - (plot_x - x) - 10.0).max(40.0);
    let plot_h = (h - 46.0 - legend_h).max(40.0);

    let values: Vec<f64> = chart
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .collect();
    let max_val = values.iter().copied().fold(0.0f64, f64::max).max(1.0);

    let is_pie_like = matches!(
        chart.kind,
        ChartKind::Pie | ChartKind::Doughnut | ChartKind::Sunburst
    );
    let is_radar = matches!(chart.kind, ChartKind::Radar | ChartKind::FilledRadar);
    let is_horizontal = matches!(
        chart.kind,
        ChartKind::Bar | ChartKind::StackedBar | ChartKind::PercentBar | ChartKind::Funnel
    );
    let is_line_like = matches!(
        chart.kind,
        ChartKind::Line
            | ChartKind::LineMarkers
            | ChartKind::StackedLine
            | ChartKind::Area
            | ChartKind::StackedArea
            | ChartKind::Scatter
            | ChartKind::Bubble
    );

    if is_pie_like {
        let first_vals = chart
            .series
            .first()
            .map(|s| s.values.as_slice())
            .unwrap_or(&[]);
        let sum: f64 = first_vals.iter().map(|v| v.max(0.0)).sum::<f64>().max(1.0);
        let cx = plot_x + plot_w * 0.5;
        let cy = plot_y + plot_h * 0.5;
        let rad = (plot_w.min(plot_h) * 0.42).max(16.0);
        let mut angle = -std::f32::consts::FRAC_PI_2;
        for (idx, val) in first_vals.iter().enumerate() {
            let sweep = (val.max(0.0) / sum) as f32 * std::f32::consts::TAU;
            let end_angle = angle + sweep;
            let steps = ((sweep / 0.25).ceil() as usize).clamp(3, 24);
            let mut pb = krilla::geom::PathBuilder::new();
            pb.move_to(cx, cy);
            for s in 0..=steps {
                let a = angle + sweep * (s as f32 / steps as f32);
                pb.line_to(cx + rad * a.cos(), cy + rad * a.sin());
            }
            pb.close();
            if let Some(wedge) = pb.finish() {
                surf.set_fill(Some(parse_color(palette[idx % palette.len()])));
                surf.draw_path(&wedge);
            }
            angle = end_angle;
        }
        if chart.kind == ChartKind::Doughnut {
            let inner = rad * 0.48;
            let hole = shape_path(
                ShapeKind::Ellipse,
                Rect::new((cx - inner) as f64, (cy - inner) as f64, (cx + inner) as f64, (cy + inner) as f64),
            );
            surf.set_fill(Some(parse_color(&doc.theme.bg_color)));
            surf.draw_path(&hole);
        }
    } else if is_radar {
        let count = chart.categories.len().max(3);
        let cx = plot_x + plot_w * 0.5;
        let cy = plot_y + plot_h * 0.5;
        let rad = (plot_w.min(plot_h) * 0.42).max(16.0);
        for ring in 1..=3 {
            let r = rad * (ring as f32 / 3.0);
            let pts: Vec<(f32, f32)> = (0..count)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / count as f32) * std::f32::consts::TAU;
                    (cx + r * a.cos(), cy + r * a.sin())
                })
                .collect();
            let mut stroke = parse_stroke("#CBD5E1");
            stroke.width = 0.6;
            surf.set_fill(None);
            surf.set_stroke(Some(stroke));
            surf.draw_path(&polygon_path(&pts));
            surf.set_stroke(None);
        }
        for (si, series) in chart.series.iter().enumerate() {
            let pts: Vec<(f32, f32)> = (0..count)
                .map(|i| {
                    let v = series.values.get(i).copied().unwrap_or(0.0).max(0.0);
                    let r = rad * (v / max_val) as f32;
                    let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / count as f32) * std::f32::consts::TAU;
                    (cx + r * a.cos(), cy + r * a.sin())
                })
                .collect();
            let path = polygon_path(&pts);
            let col = palette[si % palette.len()];
            if chart.kind == ChartKind::FilledRadar {
                let mut fill = parse_color(col);
                fill.opacity = krilla::num::NormalizedF32::new(0.25).unwrap();
                surf.set_fill(Some(fill));
                surf.draw_path(&path);
            }
            let mut stroke = parse_stroke(col);
            stroke.width = 1.6;
            surf.set_fill(None);
            surf.set_stroke(Some(stroke));
            surf.draw_path(&path);
            surf.set_stroke(None);
        }
    } else {
        if chart.show_gridlines {
            for g in 0..=4 {
                let gy = plot_y + plot_h * (g as f32 / 4.0);
                draw_line(surf, plot_x, gy, plot_x + plot_w, gy, "#E2E8F0", 0.6);
            }
        }
        draw_line(surf, plot_x, plot_y, plot_x, plot_y + plot_h, "#94A3B8", 1.0);
        draw_line(surf, plot_x, plot_y + plot_h, plot_x + plot_w, plot_y + plot_h, "#94A3B8", 1.0);

        let count = chart
            .categories
            .len()
            .max(chart.series.iter().map(|s| s.values.len()).max().unwrap_or(0))
            .max(1);

        if is_horizontal {
            let group_h = plot_h / count as f32;
            let bar_h = (group_h * 0.7 / chart.series.len().max(1) as f32).max(4.0);
            for (si, series) in chart.series.iter().enumerate() {
                let col = palette[si % palette.len()];
                for (i, value) in series.values.iter().enumerate() {
                    let bw = (value.max(0.0) / max_val) as f32 * (plot_w - 8.0);
                    let y0 = plot_y + i as f32 * group_h + si as f32 * bar_h + 2.0;
                    let bar_x0 = if chart.kind == ChartKind::Funnel {
                        plot_x + (plot_w - bw) * 0.5
                    } else {
                        plot_x
                    };
                    let rect = Rect::new(bar_x0 as f64, y0 as f64, (bar_x0 + bw) as f64, (y0 + bar_h) as f64);
                    surf.set_fill(Some(parse_color(col)));
                    surf.draw_path(&rect_path(rect));
                }
            }
        } else if is_line_like {
            let step_x = if count > 1 {
                plot_w / (count - 1) as f32
            } else {
                plot_w
            };
            for (si, series) in chart.series.iter().enumerate() {
                let col = palette[si % palette.len()];
                let mut pts = Vec::new();
                for (i, value) in series.values.iter().enumerate() {
                    let px = plot_x + i as f32 * step_x;
                    let py = plot_y + plot_h - (value.max(0.0) / max_val) as f32 * plot_h;
                    pts.push((px, py));
                }
                if matches!(chart.kind, ChartKind::Area | ChartKind::StackedArea) && pts.len() >= 2 {
                    let mut pb = krilla::geom::PathBuilder::new();
                    pb.move_to(pts[0].0, plot_y + plot_h);
                    for &(px, py) in &pts {
                        pb.line_to(px, py);
                    }
                    pb.line_to(pts.last().unwrap().0, plot_y + plot_h);
                    pb.close();
                    if let Some(area) = pb.finish() {
                        let mut fill = parse_color(col);
                        fill.opacity = krilla::num::NormalizedF32::new(0.25).unwrap();
                        surf.set_fill(Some(fill));
                        surf.draw_path(&area);
                    }
                }
                if !matches!(chart.kind, ChartKind::Scatter | ChartKind::Bubble) && pts.len() >= 2 {
                    let mut pb = krilla::geom::PathBuilder::new();
                    pb.move_to(pts[0].0, pts[0].1);
                    for &(px, py) in &pts[1..] {
                        pb.line_to(px, py);
                    }
                    if let Some(line_p) = pb.finish() {
                        let mut stroke = parse_stroke(col);
                        stroke.width = 2.0;
                        surf.set_fill(None);
                        surf.set_stroke(Some(stroke));
                        surf.draw_path(&line_p);
                        surf.set_stroke(None);
                    }
                }
                if matches!(
                    chart.kind,
                    ChartKind::LineMarkers | ChartKind::Scatter | ChartKind::Bubble
                ) {
                    let r = if chart.kind == ChartKind::Bubble { 6.0 } else { 3.2 };
                    surf.set_fill(Some(parse_color(col)));
                    for (px, py) in &pts {
                        surf.draw_path(&shape_path(
                            ShapeKind::Ellipse,
                            Rect::new((*px - r) as f64, (*py - r) as f64, (*px + r) as f64, (*py + r) as f64),
                        ));
                    }
                }
            }
        } else {
            let group_w = plot_w / count as f32;
            let bar_w = (group_w * 0.7 / chart.series.len().max(1) as f32).max(4.0);
            for (si, series) in chart.series.iter().enumerate() {
                let col = palette[si % palette.len()];
                for (i, value) in series.values.iter().enumerate() {
                    let bh = (value.max(0.0) / max_val) as f32 * plot_h;
                    let bx0 = plot_x + i as f32 * group_w + si as f32 * bar_w + 4.0;
                    let rect = Rect::new(
                        bx0 as f64,
                        (plot_y + plot_h - bh) as f64,
                        (bx0 + bar_w) as f64,
                        (plot_y + plot_h) as f64,
                    );
                    surf.set_fill(Some(parse_color(col)));
                    surf.draw_path(&rect_path(rect));
                    if chart.show_data_labels {
                        surf.set_fill(Some(parse_color("#334155")));
                        surf.draw_text(
                            krilla::geom::Point::from_xy(bx0, (plot_y + plot_h - bh - 3.0).max(plot_y + 8.0)),
                            font.clone(),
                            8.0,
                            &format!("{value:.0}"),
                            false,
                            krilla::text::TextDirection::Auto,
                        );
                    }
                }
            }
            for (i, cat) in chart.categories.iter().enumerate().take(count) {
                let lx = plot_x + i as f32 * group_w + 4.0;
                surf.set_fill(Some(parse_color("#64748B")));
                surf.draw_text(
                    krilla::geom::Point::from_xy(lx, plot_y + plot_h + 12.0),
                    font.clone(),
                    8.5,
                    cat,
                    false,
                    krilla::text::TextDirection::Auto,
                );
            }
        }

        if chart.trendline.is_some() {
            if let Some(first_ser) = chart.series.first() {
                let n = first_ser.values.len();
                if n >= 2 {
                    let y0 = plot_y + plot_h - (first_ser.values[0].max(0.0) / max_val) as f32 * plot_h;
                    let y1 = plot_y + plot_h - (first_ser.values[n - 1].max(0.0) / max_val) as f32 * plot_h;
                    draw_line(surf, plot_x, y0, plot_x + plot_w, y1, "#EF4444", 1.2);
                }
            }
        }
    }

    if let Some(ref xt) = chart.x_axis_title {
        surf.set_fill(Some(parse_color("#475569")));
        surf.draw_text(
            krilla::geom::Point::from_xy(plot_x + plot_w * 0.4, plot_y + plot_h + 22.0),
            font.clone(),
            9.0,
            xt,
            false,
            krilla::text::TextDirection::Auto,
        );
    }

    if has_legend {
        let ly = y + h - 8.0;
        let mut lx = plot_x;
        for (si, ser) in chart.series.iter().enumerate() {
            let col = palette[si % palette.len()];
            surf.set_fill(Some(parse_color(col)));
            surf.draw_path(&rect_path(Rect::new(lx as f64, (ly - 7.0) as f64, (lx + 8.0) as f64, (ly + 1.0) as f64)));
            surf.set_fill(Some(parse_color("#475569")));
            surf.draw_text(
                krilla::geom::Point::from_xy(lx + 11.0, ly),
                font.clone(),
                8.5,
                &ser.name,
                false,
                krilla::text::TextDirection::Auto,
            );
            lx += estimate_text_width(&ser.name, 8.5) + 24.0;
        }
    }
}

fn rect_path(r: Rect) -> krilla::geom::Path {
    let mut pb = krilla::geom::PathBuilder::new();
    pb.move_to(r.x0 as f32, r.y0 as f32);
    pb.line_to(r.x1 as f32, r.y0 as f32);
    pb.line_to(r.x1 as f32, r.y1 as f32);
    pb.line_to(r.x0 as f32, r.y1 as f32);
    pb.close();
    pb.finish().unwrap()
}

fn parse_color(hex: &str) -> krilla::paint::Fill {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            return krilla::paint::Fill {
                paint: krilla::color::rgb::Color::new(r, g, b).into(),
                opacity: krilla::num::NormalizedF32::ONE,
                ..Default::default()
            };
        }
    }
    krilla::paint::Fill::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChartSeries, ChartTrendline, DeckDocument, Slide, TextRun};

    #[test]
    fn pdf_exports_slide_page_and_rejects_empty_selection() {
        let mut deck = DeckDocument::new("PDF test title");
        let mut slide = Slide::default();
        slide.title = "PDF slide".to_string();
        slide.background_color = Some("#F8FAFC".to_string());
        deck.slides.push(slide);

        let bytes = export_pdf_bytes(&deck, &PdfOptions::default()).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 500);

        let err = export_pdf_bytes(
            &deck,
            &PdfOptions {
                slides: Some(Vec::new()),
                ..Default::default()
            },
        );
        assert!(err.is_err());
    }

    #[test]
    fn pdf_notes_handouts_and_slide_range_parsing_work() {
        let mut deck = DeckDocument::new("Quarterly Review");
        for idx in 1..=4 {
            let mut slide = Slide::default();
            slide.title = format!("Section {idx}");
            slide.notes = Some(format!("Detailed presenter note line for slide {idx}."));
            deck.slides.push(slide);
        }

        let notes_pdf = export_pdf_bytes(
            &deck,
            &PdfOptions {
                layout: PageLayout::Notes,
                paper: paper_size("a4", false).unwrap(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(notes_pdf.starts_with(b"%PDF-"));

        let handouts_pdf = export_pdf_bytes(
            &deck,
            &PdfOptions {
                layout: PageLayout::Handouts { per_page: 3 },
                ..Default::default()
            },
        )
        .unwrap();
        assert!(handouts_pdf.starts_with(b"%PDF-"));
        assert_ne!(notes_pdf, handouts_pdf);

        assert_eq!(parse_slides_range("1, 3-4", 4).unwrap(), vec![0, 2, 3]);
        assert!(parse_slides_range("0", 4).is_err());
        assert!(parse_slides_range("4-2", 4).is_err());
        assert!(parse_slides_range("5", 4).is_err());
    }

    #[test]
    fn pdf_renders_all_shapes_chart_kinds_smartart_and_wrapped_text() {
        let mut deck = DeckDocument::new("Parity Deck");
        let mut s1 = Slide::default();
        s1.title = "Shapes & Charts".to_string();
        s1.subtitle = Some("Full vector parity check".to_string());
        s1.layout = SlideLayout::TitleContent;
        s1.elements.push(SlideElement::TextBox {
            x_pt: 48.0,
            y_pt: 110.0,
            w_pt: 320.0,
            h_pt: 100.0,
            paragraphs: vec![vec![TextRun {
                text: "Centered wrapped heading text spanning multiple lines".to_string(),
                underline: true,
                color: Some("#0F172A".to_string()),
                font_size_pt: Some(14.0),
                ..Default::default()
            }]],
            align: TextAlign::Center,
            fill_color: Some("#F1F5F9".to_string()),
            bullet: false,
        });
        for (idx, kind) in [
            ShapeKind::RoundRect,
            ShapeKind::Star5,
            ShapeKind::RightArrow,
            ShapeKind::Cloud,
            ShapeKind::Heart,
            ShapeKind::Hexagon,
        ]
        .into_iter()
        .enumerate()
        {
            s1.elements.push(SlideElement::Shape {
                shape: kind,
                x_pt: 48.0 + idx as f32 * 64.0,
                y_pt: 230.0,
                w_pt: 52.0,
                h_pt: 44.0,
                fill_color: Some("#2563EB".to_string()),
                line_color: Some("#0F172A".to_string()),
                text: format!("{}", idx + 1),
                opacity: None,
                rotation_deg: None,
                gradient_end_color: None,
                gradient_angle_deg: None,
                line_dashed: None,
            });
        }
        s1.elements.push(SlideElement::Chart {
            x_pt: 48.0,
            y_pt: 300.0,
            w_pt: 400.0,
            h_pt: 200.0,
            chart: SlideChart {
                kind: ChartKind::LineMarkers,
                title: "Revenue Trend".to_string(),
                categories: vec!["Q1".into(), "Q2".into(), "Q3".into()],
                series: vec![ChartSeries {
                    name: "Actual".into(),
                    values: vec![120.0, 180.0, 240.0],
                }],
                legend: ChartLegendPos::Bottom,
                show_data_labels: true,
                show_gridlines: true,
                x_axis_title: Some("Quarter".into()),
                y_axis_title: None,
                trendline: Some(ChartTrendline::Linear),
            },
        });
        s1.elements.push(SlideElement::Chart {
            x_pt: 480.0,
            y_pt: 300.0,
            w_pt: 420.0,
            h_pt: 200.0,
            chart: SlideChart {
                kind: ChartKind::Doughnut,
                title: "Share".to_string(),
                categories: vec!["A".into(), "B".into()],
                series: vec![ChartSeries {
                    name: "Mix".into(),
                    values: vec![65.0, 35.0],
                }],
                legend: ChartLegendPos::Bottom,
                show_data_labels: false,
                show_gridlines: false,
                x_axis_title: None,
                y_axis_title: None,
                trendline: None,
            },
        });
        s1.elements.push(SlideElement::SmartArt {
            smart_kind: SmartArtKind::Hierarchy,
            items: vec!["CEO".into(), "Ops".into(), "Eng".into()],
            x_pt: 480.0,
            y_pt: 110.0,
            w_pt: 420.0,
            h_pt: 150.0,
        });
        deck.slides.push(s1);

        let pdf = export_pdf_bytes(&deck, &PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 2000);
    }

    #[test]
    fn pdf_supports_bold_italic_runs_and_handles_missing_or_invalid_media() {
        let mut deck = DeckDocument::new("Font & Media Resilience");
        deck.media
            .insert("bad_img".to_string(), b"not-a-valid-png".to_vec());
        let mut s1 = Slide::default();
        s1.title = "Styled Text & Media".to_string();
        s1.elements.push(SlideElement::TextBox {
            x_pt: 48.0,
            y_pt: 110.0,
            w_pt: 400.0,
            h_pt: 140.0,
            paragraphs: vec![
                vec![TextRun {
                    text: "Bold Heading".to_string(),
                    bold: true,
                    font_size_pt: Some(18.0),
                    ..Default::default()
                }],
                vec![TextRun {
                    text: "Italic Note".to_string(),
                    italic: true,
                    font_size_pt: Some(14.0),
                    ..Default::default()
                }],
                vec![TextRun {
                    text: "Bold Italic Emphasis".to_string(),
                    bold: true,
                    italic: true,
                    font_size_pt: Some(14.0),
                    ..Default::default()
                }],
            ],
            align: TextAlign::Left,
            fill_color: None,
            bullet: false,
        });
        s1.elements.push(SlideElement::Image {
            media_id: "missing_img".to_string(),
            x_pt: 48.0,
            y_pt: 280.0,
            w_pt: 200.0,
            h_pt: 120.0,
            alt: "Missing".to_string(),
        });
        s1.elements.push(SlideElement::Image {
            media_id: "bad_img".to_string(),
            x_pt: 280.0,
            y_pt: 280.0,
            w_pt: 200.0,
            h_pt: 120.0,
            alt: "Corrupt".to_string(),
        });
        deck.slides.push(s1);

        let pdf = export_pdf_bytes(&deck, &PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn pdf_renders_mixed_inline_styled_runs_in_single_paragraph() {
        let mut deck = DeckDocument::new("Mixed Inline Runs");
        let mut s1 = Slide::default();
        s1.title = "Inline Styling".to_string();
        s1.elements.push(SlideElement::TextBox {
            x_pt: 48.0,
            y_pt: 120.0,
            w_pt: 320.0,
            h_pt: 160.0,
            paragraphs: vec![vec![
                TextRun {
                    text: "Bold Red ".to_string(),
                    bold: true,
                    color: Some("#DC2626".to_string()),
                    font_size_pt: Some(16.0),
                    ..Default::default()
                },
                TextRun {
                    text: "Italic Blue ".to_string(),
                    italic: true,
                    color: Some("#2563EB".to_string()),
                    font_size_pt: Some(14.0),
                    ..Default::default()
                },
                TextRun {
                    text: "Underlined Green across wrapping boundary".to_string(),
                    underline: true,
                    color: Some("#16A34A".to_string()),
                    font_size_pt: Some(14.0),
                    ..Default::default()
                },
            ]],
            align: TextAlign::Center,
            fill_color: None,
            bullet: true,
        });
        deck.slides.push(s1);

        let pdf = export_pdf_bytes(&deck, &PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1500);
    }

    #[test]
    fn pdf_renders_shape_gradients_opacity_rotation_and_dashed_strokes() {
        let mut deck = DeckDocument::new("Advanced Shape Effects");
        let mut s1 = Slide::default();
        s1.title = "DrawingML Effects".to_string();
        s1.elements.push(SlideElement::Shape {
            shape: ShapeKind::RoundRect,
            x_pt: 80.0,
            y_pt: 140.0,
            w_pt: 240.0,
            h_pt: 120.0,
            fill_color: Some("#2563EB".to_string()),
            line_color: Some("#0F172A".to_string()),
            text: "Rotated Gradient".to_string(),
            opacity: Some(0.85),
            rotation_deg: Some(12.0),
            gradient_end_color: Some("#10B981".to_string()),
            gradient_angle_deg: Some(45.0),
            line_dashed: Some(true),
        });
        deck.slides.push(s1);

        let pdf = export_pdf_bytes(&deck, &PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1500);
    }

    #[test]
    fn pdf_structure_contains_pages_fonts_outlines_and_shading() {
        let mut deck = DeckDocument::new("Structural Check");
        let mut s1 = Slide::default();
        s1.title = "Slide One".to_string();
        s1.elements.push(SlideElement::Shape {
            shape: ShapeKind::Rect,
            x_pt: 48.0,
            y_pt: 110.0,
            w_pt: 200.0,
            h_pt: 100.0,
            fill_color: Some("#1D4ED8".to_string()),
            line_color: None,
            text: "Grad".to_string(),
            opacity: Some(0.9),
            rotation_deg: None,
            gradient_end_color: Some("#0EA5E9".to_string()),
            gradient_angle_deg: Some(90.0),
            line_dashed: None,
        });
        let mut s2 = Slide::default();
        s2.title = "Slide Two".to_string();
        deck.slides.push(s1);
        deck.slides.push(s2);

        let pdf = export_pdf_bytes(&deck, &PdfOptions::default()).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-"));
        assert!(text.contains("/Type/Page") || text.contains("/Type /Page"));
        assert!(text.contains("/Type/Font") || text.contains("/Type /Font"));
        assert!(text.contains("/Outlines"));
        assert!(text.contains("/Shading"));
        assert!(text.trim_end().ends_with("%%EOF"));
    }
}
