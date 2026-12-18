use crate::model::{DeckDocument, ShapeKind, SlideElement};
use kurbo::Rect;
use std::sync::OnceLock;

pub type Result<T> = std::result::Result<T, String>;

static CACHED_SYSTEM_FONT: OnceLock<std::result::Result<krilla::text::Font, String>> =
    OnceLock::new();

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

    let font = resolve_font(opts.font_bytes.as_deref())?;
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

    for v in &pages {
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
                draw_slide_placeholder(&mut surf, *i, *b, doc, &font)?;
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
        format!("Speaker Notes — Slide {}: {}", slide_idx + 1, slide.title.trim())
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

fn draw_slide_placeholder(
    surf: &mut krilla::surface::Surface,
    slide_idx: usize,
    bounds: Rect,
    doc: &DeckDocument,
    font: &krilla::text::Font,
) -> Result<()> {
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
                let mut y = *y_pt + 18.0;
                for paragraph in paragraphs {
                    let text = paragraph
                        .iter()
                        .map(|run| run.text.as_str())
                        .collect::<String>();
                    if !text.is_empty() {
                        let size = paragraph
                            .iter()
                            .find_map(|run| run.font_size_pt)
                            .unwrap_or(18.0);
                        let color_hex = paragraph
                            .iter()
                            .find_map(|run| run.color.as_deref())
                            .unwrap_or(&doc.theme.text_color);
                        let x = match align {
                            crate::model::TextAlign::Left => *x_pt,
                            crate::model::TextAlign::Center => *x_pt + *w_pt * 0.5,
                            crate::model::TextAlign::Right => *x_pt + *w_pt,
                        };
                        let text = if *bullet {
                            format!("• {text}")
                        } else {
                            text
                        };
                        surf.set_fill(Some(parse_color(color_hex)));
                        surf.draw_text(
                            krilla::geom::Point::from_xy(x, y),
                            font.clone(),
                            size,
                            &text,
                            false,
                            krilla::text::TextDirection::Auto,
                        );
                        y += size * 1.35;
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
            } => {
                let shape_bounds = Rect::new(
                    *x_pt as f64,
                    *y_pt as f64,
                    (*x_pt + *w_pt) as f64,
                    (*y_pt + *h_pt) as f64,
                );
                if let Some(color) = fill_color {
                    surf.set_fill(Some(parse_color(color)));
                    surf.draw_path(&shape_path(*shape, shape_bounds));
                }
                if let Some(color) = line_color {
                    surf.set_fill(None);
                    surf.set_stroke(Some(parse_stroke(color)));
                    surf.draw_path(&shape_path(*shape, shape_bounds));
                    surf.set_stroke(None);
                }
                if !text.is_empty() {
                    surf.set_fill(Some(parse_color(&doc.theme.text_color)));
                    surf.draw_text(
                        krilla::geom::Point::from_xy(*x_pt, *y_pt + 18.0),
                        font.clone(),
                        16.0,
                        text,
                        false,
                        krilla::text::TextDirection::Auto,
                    );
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
                        surf.set_fill(Some(parse_color(cell_color)));
                        surf.draw_text(
                            krilla::geom::Point::from_xy(
                                rect.x0 as f32 + 5.0,
                                rect.y0 as f32 + 15.0,
                            ),
                            font.clone(),
                            10.0,
                            cell,
                            false,
                            krilla::text::TextDirection::Auto,
                        );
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
                items,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                ..
            } => {
                let box_w = *w_pt / items.len().max(1) as f32;
                for (i, item) in items.iter().enumerate() {
                    let rect = Rect::new(
                        (*x_pt + i as f32 * box_w) as f64,
                        *y_pt as f64,
                        (*x_pt + (i + 1) as f32 * box_w - 6.0) as f64,
                        (*y_pt + *h_pt) as f64,
                    );
                    surf.set_fill(Some(parse_color(&doc.theme.accent_color)));
                    surf.draw_path(&rect_path(rect));
                    surf.set_fill(Some(parse_color("#FFFFFF")));
                    surf.draw_text(
                        krilla::geom::Point::from_xy(rect.x0 as f32 + 6.0, rect.y0 as f32 + 18.0),
                        font.clone(),
                        12.0,
                        item,
                        false,
                        krilla::text::TextDirection::Auto,
                    );
                }
            }
            SlideElement::Image {
                media_id,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                ..
            } => {
                if let Some(bytes) = doc.media.get(media_id) {
                    let image = krilla::image::Image::from_png(bytes.clone().into(), true)
                        .or_else(|_| krilla::image::Image::from_jpeg(bytes.clone().into(), true))
                        .or_else(|_| krilla::image::Image::from_gif(bytes.clone().into(), true))
                        .or_else(|_| krilla::image::Image::from_webp(bytes.clone().into(), true))
                        .map_err(|e| format!("image {media_id}: {e}"))?;
                    surf.push_transform(&krilla::geom::Transform::from_translate(*x_pt, *y_pt));
                    surf.draw_image(
                        image,
                        krilla::geom::Size::from_wh(*w_pt, *h_pt).ok_or("invalid image size")?,
                    );
                    surf.pop();
                }
            }
            SlideElement::Media { .. } => {}
        }
    }

    surf.pop();
    Ok(())
}

fn resolve_font(custom_bytes: Option<&[u8]>) -> Result<krilla::text::Font> {
    if let Some(bytes) = custom_bytes {
        return krilla::text::Font::new(bytes.to_vec().into(), 0)
            .ok_or_else(|| "failed to parse provided PDF font bytes".to_string());
    }
    CACHED_SYSTEM_FONT
        .get_or_init(load_system_font)
        .clone()
}

fn load_system_font() -> Result<krilla::text::Font> {
    let mut candidates = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        let fonts_dir = std::path::PathBuf::from(windir).join("Fonts");
        for name in [
            "arial.ttf",
            "segoeui.ttf",
            "calibri.ttf",
            "tahoma.ttf",
            "verdana.ttf",
        ] {
            candidates.push(fonts_dir.join(name));
        }
    }
    for fixed in [
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/Library/Fonts/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    ] {
        candidates.push(std::path::PathBuf::from(fixed));
    }

    for path in candidates {
        if let Ok(data) = std::fs::read(&path) {
            if let Some(font) = krilla::text::Font::new(data.into(), 0) {
                return Ok(font);
            }
        }
    }
    Err("no usable system TrueType/OpenType font found for PDF text rendering".to_string())
}

fn parse_stroke(hex: &str) -> krilla::paint::Stroke {
    krilla::paint::Stroke {
        paint: parse_color(hex).paint,
        ..Default::default()
    }
}

fn shape_path(shape: ShapeKind, bounds: Rect) -> krilla::geom::Path {
    let mut pb = krilla::geom::PathBuilder::new();
    let x0 = bounds.x0 as f32;
    let y0 = bounds.y0 as f32;
    let x1 = bounds.x1 as f32;
    let y1 = bounds.y1 as f32;
    match shape {
        ShapeKind::Ellipse => {
            let cx = (x0 + x1) * 0.5;
            let cy = (y0 + y1) * 0.5;
            let rx = (x1 - x0) * 0.5;
            let ry = (y1 - y0) * 0.5;
            let k = 0.5522848;
            pb.move_to(cx + rx, cy);
            pb.cubic_to(cx + rx, cy + ry * k, cx + rx * k, cy + ry, cx, cy + ry);
            pb.cubic_to(cx - rx * k, cy + ry, cx - rx, cy + ry * k, cx - rx, cy);
            pb.cubic_to(cx - rx, cy - ry * k, cx - rx * k, cy - ry, cx, cy - ry);
            pb.cubic_to(cx + rx * k, cy - ry, cx + rx, cy - ry * k, cx + rx, cy);
            pb.close();
        }
        ShapeKind::Triangle => {
            pb.move_to((x0 + x1) * 0.5, y0);
            pb.line_to(x1, y1);
            pb.line_to(x0, y1);
            pb.close();
        }
        ShapeKind::Diamond => {
            pb.move_to((x0 + x1) * 0.5, y0);
            pb.line_to(x1, (y0 + y1) * 0.5);
            pb.line_to((x0 + x1) * 0.5, y1);
            pb.line_to(x0, (y0 + y1) * 0.5);
            pb.close();
        }
        ShapeKind::Line | ShapeKind::Connector => {
            pb.move_to(x0, y0);
            pb.line_to(x1, y1);
        }
        _ => {
            pb.move_to(x0, y0);
            pb.line_to(x1, y0);
            pb.line_to(x1, y1);
            pb.line_to(x0, y1);
            pb.close();
        }
    }
    pb.finish().unwrap()
}

fn draw_chart(
    surf: &mut krilla::surface::Surface,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    chart: &crate::model::SlideChart,
    doc: &DeckDocument,
    font: &krilla::text::Font,
) {
    surf.set_fill(Some(parse_color(&doc.theme.text_color)));
    surf.draw_text(
        krilla::geom::Point::from_xy(x, y + 14.0),
        font.clone(),
        13.0,
        &chart.title,
        false,
        krilla::text::TextDirection::Auto,
    );
    let values: Vec<f64> = chart
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .collect();
    let max = values.iter().copied().fold(0.0f64, f64::max).max(1.0);
    let count = chart.categories.len().max(values.len()).max(1);
    let group_w = w / count as f32;
    let bar_w = group_w * 0.7 / chart.series.len().max(1) as f32;
    for (si, series) in chart.series.iter().enumerate() {
        for (i, value) in series.values.iter().enumerate() {
            let bh = (value.max(0.0) / max) as f32 * (h - 28.0);
            let x0 = x + i as f32 * group_w + si as f32 * bar_w;
            let rect = Rect::new(
                x0 as f64,
                (y + h - bh) as f64,
                (x0 + bar_w) as f64,
                (y + h) as f64,
            );
            surf.set_fill(Some(parse_color(&doc.theme.accent_color)));
            surf.draw_path(&rect_path(rect));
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
    use crate::model::{DeckDocument, Slide};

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
}
