use crate::model::{PdfChartKind, PdfDocument, PdfElement, PdfPage, PdfShapeKind};

fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\r' | '\n' => out.push(' '),
            c if c.is_ascii() && !c.is_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn hex_to_rgb01(hex: &str) -> (f32, f32, f32) {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        }
    }
    (0.06, 0.09, 0.16)
}

fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw_line in text.lines() {
        if raw_line.len() <= max_chars || max_chars == 0 {
            lines.push(raw_line.to_string());
            continue;
        }
        let mut current = String::new();
        for word in raw_line.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else if current.len() + 1 + word.len() <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn build_page_stream(page: &PdfPage, page_num: usize, total_pages: usize) -> String {
    let mut s = String::new();
    let h = page.height_pt;

    if let Some(wm) = &page.watermark {
        if !wm.is_empty() {
            s.push_str(&format!(
                "q 0.88 0.88 0.88 rg BT /F2 44 Tf 1 0.5 -0.5 1 {:.2} {:.2} Tm ({}) Tj ET Q\n",
                page.width_pt * 0.22,
                h * 0.42,
                pdf_escape(wm)
            ));
        }
    }

    if let Some(hdr) = &page.header {
        if !hdr.is_empty() {
            s.push_str(&format!(
                "0.4 0.45 0.53 rg BT /F1 9 Tf 54 {:.2} Td ({}) Tj ET\n",
                h - 28.0,
                pdf_escape(hdr)
            ));
        }
    }

    if let Some(ftr) = &page.footer {
        if !ftr.is_empty() {
            let txt = ftr
                .replace("{page}", &page_num.to_string())
                .replace("{pages}", &total_pages.to_string());
            s.push_str(&format!(
                "0.4 0.45 0.53 rg BT /F1 9 Tf 54 24 Td ({}) Tj ET\n",
                pdf_escape(&txt)
            ));
        }
    }

    for el in &page.elements {
        match el {
            PdfElement::Heading {
                level,
                text,
                x_pt,
                y_pt,
                color,
            } => {
                let sz = match level {
                    1 => 20.0,
                    2 => 16.0,
                    3 => 13.0,
                    _ => 12.0,
                };
                let (r, g, b) = color.as_deref().map(hex_to_rgb01).unwrap_or((0.06, 0.09, 0.16));
                let py = (h - *y_pt - sz).max(10.0);
                s.push_str(&format!(
                    "{r:.3} {g:.3} {b:.3} rg BT /F2 {sz:.1} Tf {x_pt:.2} {py:.2} Td ({}) Tj ET\n",
                    pdf_escape(text)
                ));
            }
            PdfElement::Text {
                text,
                x_pt,
                y_pt,
                font_size_pt,
                bold,
                italic,
                color,
                max_width_pt,
            } => {
                let font = if *bold {
                    "/F2"
                } else if *italic {
                    "/F3"
                } else {
                    "/F1"
                };
                let (r, g, b) = color.as_deref().map(hex_to_rgb01).unwrap_or((0.12, 0.16, 0.23));
                let max_chars = max_width_pt
                    .map(|w| ((w / (*font_size_pt * 0.52)).max(12.0)) as usize)
                    .unwrap_or(92);
                let lines = wrap_text(text, max_chars);
                let leading = *font_size_pt * 1.4;
                for (li, line) in lines.iter().enumerate() {
                    let py = (h - *y_pt - *font_size_pt - (li as f32 * leading)).max(10.0);
                    s.push_str(&format!(
                        "{r:.3} {g:.3} {b:.3} rg BT {font} {font_size_pt:.1} Tf {x_pt:.2} {py:.2} Td ({}) Tj ET\n",
                        pdf_escape(line)
                    ));
                }
            }
            PdfElement::Table {
                x_pt,
                y_pt,
                col_widths_pt,
                rows,
                has_header,
            } => {
                let ncols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                if ncols == 0 {
                    continue;
                }
                let default_w = 480.0 / ncols as f32;
                let row_h = 22.0f32;
                for (ri, row) in rows.iter().enumerate() {
                    let top_y = h - *y_pt - (ri as f32 * row_h);
                    let bot_y = top_y - row_h;
                    let mut cx = *x_pt;
                    for (ci, cell) in row.iter().enumerate() {
                        let cw = col_widths_pt.get(ci).copied().unwrap_or(default_w);
                        if *has_header && ri == 0 {
                            s.push_str(&format!(
                                "0.94 0.96 0.98 rg {cx:.2} {bot_y:.2} {cw:.2} {row_h:.2} re f\n"
                            ));
                        }
                        s.push_str(&format!(
                            "0.80 0.84 0.88 RG 0.6 w {cx:.2} {bot_y:.2} {cw:.2} {row_h:.2} re S\n"
                        ));
                        let font = if *has_header && ri == 0 { "/F2" } else { "/F1" };
                        s.push_str(&format!(
                            "0.09 0.12 0.18 rg BT {font} 10 Tf {:.2} {:.2} Td ({}) Tj ET\n",
                            cx + 5.0,
                            bot_y + 7.0,
                            pdf_escape(cell)
                        ));
                        cx += cw;
                    }
                }
            }
            PdfElement::Shape {
                shape,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                fill_color,
                stroke_color,
                line_width_pt,
            } => {
                let bot_y = h - *y_pt - *h_pt;
                match shape {
                    PdfShapeKind::Line => {
                        let (sr, sg, sb) = stroke_color
                            .as_deref()
                            .map(hex_to_rgb01)
                            .unwrap_or((0.2, 0.25, 0.33));
                        s.push_str(&format!(
                            "{sr:.3} {sg:.3} {sb:.3} RG {line_width_pt:.2} w {x_pt:.2} {:.2} m {:.2} {:.2} l S\n",
                            h - *y_pt,
                            *x_pt + *w_pt,
                            bot_y
                        ));
                    }
                    PdfShapeKind::Rect => {
                        if let Some(fc) = fill_color {
                            let (fr, fg, fb) = hex_to_rgb01(fc);
                            s.push_str(&format!(
                                "{fr:.3} {fg:.3} {fb:.3} rg {x_pt:.2} {bot_y:.2} {w_pt:.2} {h_pt:.2} re f\n"
                            ));
                        }
                        if let Some(sc) = stroke_color {
                            let (sr, sg, sb) = hex_to_rgb01(sc);
                            s.push_str(&format!(
                                "{sr:.3} {sg:.3} {sb:.3} RG {line_width_pt:.2} w {x_pt:.2} {bot_y:.2} {w_pt:.2} {h_pt:.2} re S\n"
                            ));
                        }
                    }
                    PdfShapeKind::Circle => {
                        let cx = *x_pt + *w_pt * 0.5;
                        let cy = bot_y + *h_pt * 0.5;
                        let rx = *w_pt * 0.5;
                        let ry = *h_pt * 0.5;
                        let k = 0.55228475f32;
                        let ox = rx * k;
                        let oy = ry * k;
                        let path = format!(
                            "{:.2} {:.2} m {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h",
                            cx + rx, cy,
                            cx + rx, cy + oy, cx + ox, cy + ry, cx, cy + ry,
                            cx - ox, cy + ry, cx - rx, cy + oy, cx - rx, cy,
                            cx - rx, cy - oy, cx - ox, cy - ry, cx, cy - ry,
                            cx + ox, cy - ry, cx + rx, cy - oy, cx + rx, cy,
                        );
                        if let Some(fc) = fill_color {
                            let (fr, fg, fb) = hex_to_rgb01(fc);
                            s.push_str(&format!("{fr:.3} {fg:.3} {fb:.3} rg {path} f\n"));
                        }
                        if let Some(sc) = stroke_color {
                            let (sr, sg, sb) = hex_to_rgb01(sc);
                            s.push_str(&format!("{sr:.3} {sg:.3} {sb:.3} RG {line_width_pt:.2} w {path} S\n"));
                        }
                    }
                }
            }
            PdfElement::Chart {
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                chart_kind,
                title,
                categories,
                series,
            } => {
                let bot_y = h - *y_pt - *h_pt;
                s.push_str(&format!(
                    "0.98 0.98 0.99 rg {x_pt:.2} {bot_y:.2} {w_pt:.2} {h_pt:.2} re f\n\
0.80 0.84 0.88 RG 0.8 w {x_pt:.2} {bot_y:.2} {w_pt:.2} {h_pt:.2} re S\n\
0.06 0.09 0.16 rg BT /F2 11 Tf {:.2} {:.2} Td ({}) Tj ET\n",
                    *x_pt + 10.0,
                    bot_y + *h_pt - 18.0,
                    pdf_escape(title)
                ));
                let plot_x = *x_pt + 24.0;
                let plot_y = bot_y + 24.0;
                let plot_w = (*w_pt - 40.0).max(40.0);
                let plot_h = (*h_pt - 56.0).max(30.0);
                let max_val = series
                    .iter()
                    .flat_map(|sr| sr.values.iter().copied())
                    .fold(1.0f64, f64::max);
                let colors = [(0.15, 0.39, 0.92), (0.06, 0.72, 0.51), (0.96, 0.62, 0.04)];
                match chart_kind {
                    PdfChartKind::Line => {
                        s.push_str(&format!(
                            "0.75 0.78 0.84 RG 0.8 w {plot_x:.2} {plot_y:.2} m {:.2} {plot_y:.2} l S\n",
                            plot_x + plot_w
                        ));
                        for (si, sr) in series.iter().enumerate() {
                            if sr.values.is_empty() {
                                continue;
                            }
                            let (cr, cg, cb) = colors[si % colors.len()];
                            s.push_str(&format!("{cr:.2} {cg:.2} {cb:.2} RG 1.6 w "));
                            for (vi, v) in sr.values.iter().enumerate() {
                                let px = plot_x + (vi as f32 / (sr.values.len().saturating_sub(1).max(1) as f32)) * plot_w;
                                let py = plot_y + ((*v / max_val) as f32) * plot_h;
                                if vi == 0 {
                                    s.push_str(&format!("{px:.2} {py:.2} m "));
                                } else {
                                    s.push_str(&format!("{px:.2} {py:.2} l "));
                                }
                            }
                            s.push_str("S\n");
                        }
                    }
                    PdfChartKind::Bar | PdfChartKind::Pie => {
                        let count = categories.len().max(
                            series.first().map(|sr| sr.values.len()).unwrap_or(1),
                        );
                        let group_w = plot_w / count.max(1) as f32;
                        let bar_w = (group_w - 6.0) / series.len().max(1) as f32;
                        for ci in 0..count {
                            for (si, sr) in series.iter().enumerate() {
                                let v = sr.values.get(ci).copied().unwrap_or(0.0);
                                let bh = ((v / max_val) as f32 * plot_h).max(2.0);
                                let bx = plot_x + ci as f32 * group_w + si as f32 * bar_w;
                                let (cr, cg, cb) = colors[si % colors.len()];
                                s.push_str(&format!(
                                    "{cr:.2} {cg:.2} {cb:.2} rg {bx:.2} {plot_y:.2} {:.2} {bh:.2} re f\n",
                                    (bar_w - 1.5).max(3.0)
                                ));
                            }
                            if let Some(cat) = categories.get(ci) {
                                s.push_str(&format!(
                                    "0.35 0.40 0.48 rg BT /F1 8 Tf {:.2} {:.2} Td ({}) Tj ET\n",
                                    plot_x + ci as f32 * group_w + 2.0,
                                    plot_y - 11.0,
                                    pdf_escape(cat)
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    s
}

pub fn export_pdf_bytes(doc: &PdfDocument) -> Result<Vec<u8>, String> {
    let pages: Vec<PdfPage> = if doc.pages.is_empty() {
        vec![PdfPage::default()]
    } else {
        doc.pages.clone()
    };

    let mut objects: Vec<String> = Vec::new();
    objects.push(String::new());
    objects.push(String::new());
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_string());
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Oblique >>".to_string());

    let info_id = objects.len() + 1;
    objects.push(format!(
        "<< /Title ({}) /Author ({}) /Subject ({}) /Producer (Arunika PDF) >>",
        pdf_escape(&doc.title),
        pdf_escape(&doc.author),
        pdf_escape(&doc.subject)
    ));

    let total = pages.len();
    let mut page_ids = Vec::with_capacity(total);
    for (idx, p) in pages.iter().enumerate() {
        let stream = build_page_stream(p, idx + 1, total);
        let content_id = objects.len() + 1;
        objects.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        ));

        let mut annot_ids = Vec::new();
        for a in &p.annotations {
            let aid = objects.len() + 1;
            let ay = (p.height_pt - a.y_pt).max(10.0);
            objects.push(format!(
                "<< /Type /Annot /Subtype /Text /Rect [{:.2} {:.2} {:.2} {:.2}] /Contents ({}) /T ({}) >>",
                a.x_pt,
                ay - 18.0,
                a.x_pt + 18.0,
                ay,
                pdf_escape(&a.text),
                pdf_escape(&a.author)
            ));
            annot_ids.push(aid);
        }

        let annots_entry = if annot_ids.is_empty() {
            String::new()
        } else {
            let refs: Vec<String> = annot_ids.iter().map(|id| format!("{id} 0 R")).collect();
            format!(" /Annots [{}]", refs.join(" "))
        };
        let rot_entry = if p.rotation_deg != 0 {
            format!(" /Rotate {}", p.rotation_deg)
        } else {
            String::new()
        };

        let page_id = objects.len() + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> /Contents {content_id} 0 R{rot_entry}{annots_entry} >>",
            p.width_pt, p.height_pt
        ));
        page_ids.push(page_id);
    }

    let kids: Vec<String> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
    objects[0] = "<< /Type /Catalog /Pages 2 0 R >>".to_string();
    objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_ids.len());

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len() + 1);
    offsets.push(0usize);
    for (idx, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        let block = format!("{} 0 obj\n{}\nendobj\n", idx + 1, obj);
        out.extend_from_slice(block.as_bytes());
    }
    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info {info_id} 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    Ok(out)
}
