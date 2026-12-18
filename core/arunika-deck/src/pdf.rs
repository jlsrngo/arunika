use crate::model::{DeckDocument, ShapeKind, SlideElement};
use kurbo::Rect;

pub type Result<T> = std::result::Result<T, String>;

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
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            layout: PageLayout::Slides,
            slides: None,
            include_hidden: false,
            title: None,
            paper: (612.0, 792.0),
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
    let aw = if notes { (pw - 2.0 * mx) * 0.5 } else { pw - 2.0 * mx };
    let ah = ph - top - bottom - 18.0;
    let cw = (aw - gap * (cols as f64 - 1.0)) / cols as f64;
    let ch = (ah - gap * (rows as f64 - 1.0)) / rows as f64;
    let (w, h) = if cw / ch > aspect { (ch * aspect, ch) } else { (cw, cw / aspect) };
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
        None => (0..doc.slides.len()).filter(|i| opts.include_hidden || !doc.slides[*i].hidden).collect(),
    };
    if slides.is_empty() {
        return Err("nothing to export (no slides in range)".to_string());
    }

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
        let size = krilla::geom::Size::from_wh(pw as f32, ph as f32)
            .ok_or("invalid page size")?;
        let mut page = document.start_page_with(krilla::page::PageSettings::new(size));
        {
            let mut surf = page.surface();
            for (i, b) in v {
                draw_slide_placeholder(&mut surf, *i, *b, doc)?;
            }
            surf.finish();
        }
        page.finish();
    }

    document.finish().map_err(|e| format!("PDF generation failed: {e:?}"))
}

fn plan_pages(
    opts: &PdfOptions,
    slides: &[usize],
    sw: f32,
    sh: f32,
) -> Vec<Vec<(usize, Rect)>> {
    match opts.layout {
        PageLayout::Slides => slides.iter().map(|&i| vec![(i, Rect::new(0.0, 0.0, sw as f64, sh as f64))]).collect(),
        PageLayout::Notes => {
            let aspect = (sw / sh) as f64;
            let b = notes_slide_box(opts.paper, aspect);
            slides.iter().map(|&i| vec![(i, b)]).collect()
        }
        PageLayout::Handouts { per_page } => {
            let boxes = handout_boxes(per_page, opts.paper, (sw / sh) as f64);
            slides.chunks(boxes.len()).map(|c| c.iter().zip(&boxes).map(|(i, b)| (*i, *b)).collect()).collect()
        }
    }
}

fn build_outline(doc: &DeckDocument, pages: &[Vec<(usize, Rect)>]) -> krilla::outline::Outline {
    let mut outline = krilla::outline::Outline::new();
    for (p, v) in pages.iter().enumerate() {
        for (i, _) in v {
            let t = &doc.slides[*i].title;
            let label = if t.is_empty() { format!("Slide {}", i + 1) } else { format!("{}. {}", i + 1, t) };
            outline.push_child(krilla::outline::OutlineNode::new(
                label,
                krilla::destination::XyzDestination::new(p, krilla::geom::Point::from_xy(0.0, 0.0)),
            ));
        }
    }
    outline
}

fn draw_slide_placeholder(
    surf: &mut krilla::surface::Surface,
    slide_idx: usize,
    bounds: Rect,
    doc: &DeckDocument,
) -> Result<()> {
    let slide = &doc.slides[slide_idx];
    let (sw, sh) = doc.aspect.dimensions_pt();
    let sx = bounds.width() as f32 / sw.max(1.0);
    let sy = bounds.height() as f32 / sh.max(1.0);
    let transform = krilla::geom::Transform::from_row(
        sx,
        0.0,
        0.0,
        sy,
        bounds.x0 as f32,
        bounds.y0 as f32,
    );
    surf.push_transform(&transform);
    surf.set_fill(Some(parse_color(slide.background_color.as_deref().unwrap_or(&doc.theme.bg_color))));
    surf.draw_path(&rect_path(Rect::new(0.0, 0.0, sw as f64, sh as f64)));

    for element in &slide.elements {
        match element {
            SlideElement::TextBox { x_pt, y_pt, w_pt, h_pt, paragraphs, fill_color, bullet, align } => {
                if let Some(color) = fill_color {
                    surf.set_fill(Some(parse_color(color)));
                    surf.draw_path(&rect_path(Rect::new(*x_pt as f64, *y_pt as f64, (*x_pt + *w_pt) as f64, (*y_pt + *h_pt) as f64)));
                }
                let mut y = *y_pt + 18.0;
                for paragraph in paragraphs {
                    let text = paragraph.iter().map(|run| run.text.as_str()).collect::<String>();
                    if !text.is_empty() {
                        let size = paragraph.iter().find_map(|run| run.font_size_pt).unwrap_or(18.0);
                        let x = match align {
                            crate::model::TextAlign::Left => *x_pt,
                            crate::model::TextAlign::Center => *x_pt + *w_pt * 0.5,
                            crate::model::TextAlign::Right => *x_pt + *w_pt,
                        };
                        let text = if *bullet { format!("• {text}") } else { text };
                        surf.draw_text(
                            krilla::geom::Point::from_xy(x, y),
                            fallback_font()?,
                            size,
                            &text,
                            false,
                            krilla::text::TextDirection::Auto,
                        );
                        y += size * 1.35;
                    }
                }
            }
            SlideElement::Shape { shape, x_pt, y_pt, w_pt, h_pt, fill_color, line_color, text } => {
                let bounds = Rect::new(*x_pt as f64, *y_pt as f64, (*x_pt + *w_pt) as f64, (*y_pt + *h_pt) as f64);
                if let Some(color) = fill_color {
                    surf.set_fill(Some(parse_color(color)));
                    surf.draw_path(&shape_path(*shape, bounds));
                }
                if let Some(color) = line_color {
                    surf.set_stroke(Some(parse_stroke(color)));
                    surf.draw_path(&shape_path(*shape, bounds));
                    surf.set_stroke(None);
                }
                if !text.is_empty() {
                    surf.draw_text(krilla::geom::Point::from_xy(*x_pt, *y_pt + 18.0), fallback_font()?, 16.0, text, false, krilla::text::TextDirection::Auto);
                }
            }
            SlideElement::Table { x_pt, y_pt, w_pt, h_pt, rows, has_header } => {
                let row_h = *h_pt / rows.len().max(1) as f32;
                let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let col_w = *w_pt / cols as f32;
                for (ri, row) in rows.iter().enumerate() {
                    for (ci, cell) in row.iter().enumerate() {
                        let rect = Rect::new((*x_pt + ci as f32 * col_w) as f64, (*y_pt + ri as f32 * row_h) as f64, (*x_pt + (ci + 1) as f32 * col_w) as f64, (*y_pt + (ri + 1) as f32 * row_h) as f64);
                        if *has_header && ri == 0 {
                            surf.set_fill(Some(parse_color(&doc.theme.primary_color)));
                            surf.draw_path(&rect_path(rect));
                        }
                        surf.set_stroke(Some(parse_stroke("#CBD5E1")));
                        surf.draw_path(&rect_path(rect));
                        surf.set_stroke(None);
                        surf.draw_text(krilla::geom::Point::from_xy(rect.x0 as f32 + 5.0, rect.y0 as f32 + 15.0), fallback_font()?, 10.0, cell, false, krilla::text::TextDirection::Auto);
                    }
                }
            }
            SlideElement::Chart { x_pt, y_pt, w_pt, h_pt, chart } => draw_chart(surf, *x_pt, *y_pt, *w_pt, *h_pt, chart, doc)?,
            SlideElement::SmartArt { items, x_pt, y_pt, w_pt, h_pt, .. } => {
                let box_w = *w_pt / items.len().max(1) as f32;
                for (i, item) in items.iter().enumerate() {
                    let rect = Rect::new((*x_pt + i as f32 * box_w) as f64, *y_pt as f64, (*x_pt + (i + 1) as f32 * box_w - 6.0) as f64, (*y_pt + *h_pt) as f64);
                    surf.set_fill(Some(parse_color(&doc.theme.accent_color)));
                    surf.draw_path(&rect_path(rect));
                    surf.draw_text(krilla::geom::Point::from_xy(rect.x0 as f32 + 6.0, rect.y0 as f32 + 18.0), fallback_font()?, 12.0, item, false, krilla::text::TextDirection::Auto);
                }
            }
            SlideElement::Image { media_id, x_pt, y_pt, w_pt, h_pt, .. } => {
                if let Some(bytes) = doc.media.get(media_id) {
                    let image = krilla::image::Image::from_png(bytes.clone().into(), true)
                        .or_else(|_| krilla::image::Image::from_jpeg(bytes.clone().into(), true))
                        .map_err(|e| format!("image {media_id}: {e}"))?;
                    surf.push_transform(&krilla::geom::Transform::from_translate(*x_pt, *y_pt));
                    surf.draw_image(image, krilla::geom::Size::from_wh(*w_pt, *h_pt).ok_or("invalid image size")?);
                    surf.pop();
                }
            }
            SlideElement::Media { .. } => {}
        }
    }

    surf.pop();
    Ok(())
}

fn fallback_font() -> Result<krilla::text::Font> {
    let font_path = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("Fonts").join("arial.ttf"))
        .ok_or_else(|| "Windows font directory is unavailable".to_string())?;
    let data = std::fs::read(&font_path)
        .map_err(|e| format!("failed to read fallback font {}: {e}", font_path.display()))?;
    krilla::text::Font::new(data.into(), 0)
        .ok_or_else(|| format!("failed to parse fallback font {}", font_path.display()))
}

fn parse_stroke(hex: &str) -> krilla::paint::Stroke {
    krilla::paint::Stroke { paint: parse_color(hex).paint, ..Default::default() }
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

fn draw_chart(surf: &mut krilla::surface::Surface, x: f32, y: f32, w: f32, h: f32, chart: &crate::model::SlideChart, doc: &DeckDocument) -> Result<()> {
    surf.draw_text(krilla::geom::Point::from_xy(x, y + 14.0), fallback_font()?, 13.0, &chart.title, false, krilla::text::TextDirection::Auto);
    let values: Vec<f64> = chart.series.iter().flat_map(|s| s.values.iter().copied()).collect();
    let max = values.iter().copied().fold(0.0f64, f64::max).max(1.0);
    let count = chart.categories.len().max(values.len()).max(1);
    let group_w = w / count as f32;
    let bar_w = group_w * 0.7 / chart.series.len().max(1) as f32;
    for (si, series) in chart.series.iter().enumerate() {
        for (i, value) in series.values.iter().enumerate() {
            let bh = (value.max(0.0) / max) as f32 * (h - 28.0);
            let x0 = x + i as f32 * group_w + si as f32 * bar_w;
            let rect = Rect::new(x0 as f64, (y + h - bh) as f64, (x0 + bar_w) as f64, (y + h) as f64);
            surf.set_fill(Some(parse_color(&doc.theme.accent_color)));
            surf.draw_path(&rect_path(rect));
        }
    }
    Ok(())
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
            &PdfOptions { slides: Some(Vec::new()), ..Default::default() },
        );
        assert!(err.is_err());
    }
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
