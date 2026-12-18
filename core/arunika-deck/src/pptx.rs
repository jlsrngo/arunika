use crate::model::{
    DeckDocument, ShapeKind, Slide, SlideAspect, SlideElement, SlideTransition, TextAlign, TextRun,
};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const EMU_PER_PT: f32 = 12700.0;

fn pt_to_emu(pt: f32) -> i64 {
    (pt * EMU_PER_PT).round() as i64
}

fn emu_to_pt(emu: f32) -> f32 {
    emu / EMU_PER_PT
}

fn strip_hash(hex: &str) -> &str {
    hex.trim().trim_start_matches('#')
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn zip_write_str(
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    opts: SimpleFileOptions,
    path: &str,
    content: &str,
) -> Result<(), String> {
    zip.start_file(path, opts).map_err(|e| e.to_string())?;
    zip.write_all(content.as_bytes()).map_err(|e| e.to_string())
}

fn zip_write_bytes(
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    opts: SimpleFileOptions,
    path: &str,
    bytes: &[u8],
) -> Result<(), String> {
    zip.start_file(path, opts).map_err(|e| e.to_string())?;
    zip.write_all(bytes).map_err(|e| e.to_string())
}

fn media_ext(media_id: &str) -> &str {
    if let Some((_, ext)) = media_id.rsplit_once('.') {
        let lower = ext.to_ascii_lowercase();
        if matches!(lower.as_str(), "png" | "jpg" | "jpeg" | "gif" | "svg") {
            return ext;
        }
    }
    "png"
}

fn media_content_type(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "image/png",
    }
}

pub fn export_pptx_bytes(doc: &DeckDocument) -> Result<Vec<u8>, String> {
    let buf = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(buf);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let (w_pt, h_pt) = doc.aspect.dimensions_pt();
    let cx = pt_to_emu(w_pt);
    let cy = pt_to_emu(h_pt);
    let aspect_type = match doc.aspect {
        SlideAspect::Widescreen16x9 => "screen16x9",
        SlideAspect::Standard4x3 => "screen4x3",
    };

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\n",
    );

    let mut seen_exts = Vec::new();
    for mid in doc.media.keys() {
        let ext = media_ext(mid).to_ascii_lowercase();
        if !seen_exts.contains(&ext) {
            content_types.push_str(&format!(
                "<Default Extension=\"{ext}\" ContentType=\"{}\"/>\n",
                media_content_type(&ext)
            ));
            seen_exts.push(ext);
        }
    }

    content_types.push_str(
        "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\n\
<Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>\n\
<Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>\n\
<Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>\n\
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\n",
    );

    for (idx, slide) in doc.slides.iter().enumerate() {
        let n = idx + 1;
        content_types.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>\n"
        ));
        if slide.notes.as_ref().is_some_and(|s| !s.is_empty()) {
            content_types.push_str(&format!(
                "<Override PartName=\"/ppt/notesSlides/notesSlide{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>\n"
            ));
        }
    }
    content_types.push_str("</Types>");
    zip_write_str(&mut zip, opts, "[Content_Types].xml", &content_types)?;

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\n\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\n\
</Relationships>";
    zip_write_str(&mut zip, opts, "_rels/.rels", root_rels)?;

    let core_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
<dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>",
        xml_escape(&doc.title),
        xml_escape(&doc.author)
    );
    zip_write_str(&mut zip, opts, "docProps/core.xml", &core_xml)?;

    let mut pres_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\n\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>\n",
    );
    let mut sld_id_lst = String::new();
    for idx in 0..doc.slides.len() {
        let n = idx + 1;
        let rid = format!("rId{}", n + 2);
        let sld_id = 256 + idx;
        pres_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{n}.xml\"/>\n"
        ));
        sld_id_lst.push_str(&format!("<p:sldId id=\"{sld_id}\" r:id=\"{rid}\"/>"));
    }
    pres_rels.push_str("</Relationships>");
    zip_write_str(&mut zip, opts, "ppt/_rels/presentation.xml.rels", &pres_rels)?;

    let pres_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
<p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\n\
<p:sldIdLst>{sld_id_lst}</p:sldIdLst>\n\
<p:sldSz cx=\"{cx}\" cy=\"{cy}\" type=\"{aspect_type}\"/>\n\
<p:notesSz cx=\"6858000\" cy=\"9144000\"/>\n\
</p:presentation>"
    );
    zip_write_str(&mut zip, opts, "ppt/presentation.xml", &pres_xml)?;

    let theme_xml = build_theme_xml(doc);
    zip_write_str(&mut zip, opts, "ppt/theme/theme1.xml", &theme_xml)?;

    let master_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sldMaster xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>\n\
<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\n\
<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst>\n\
</p:sldMaster>";
    zip_write_str(&mut zip, opts, "ppt/slideMasters/slideMaster1.xml", master_xml)?;

    let master_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/>\n\
</Relationships>";
    zip_write_str(
        &mut zip,
        opts,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        master_rels,
    )?;

    let layout_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sldLayout xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" type=\"blank\">\n\
<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>\n\
</p:sldLayout>";
    zip_write_str(&mut zip, opts, "ppt/slideLayouts/slideLayout1.xml", layout_xml)?;

    let layout_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/>\n\
</Relationships>";
    zip_write_str(
        &mut zip,
        opts,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        layout_rels,
    )?;

    let mut written_media = Vec::new();
    for (idx, slide) in doc.slides.iter().enumerate() {
        let n = idx + 1;
        let (slide_xml, slide_rels) = build_slide_xml(doc, slide, n, &mut written_media, &mut zip, opts)?;
        zip_write_str(&mut zip, opts, &format!("ppt/slides/slide{n}.xml"), &slide_xml)?;
        zip_write_str(
            &mut zip,
            opts,
            &format!("ppt/slides/_rels/slide{n}.xml.rels"),
            &slide_rels,
        )?;
        if let Some(notes) = &slide.notes {
            if !notes.is_empty() {
                let notes_xml = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:notes xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>\n\
<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr>\n\
<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>\n\
</p:spTree></p:cSld></p:notes>",
                    xml_escape(notes)
                );
                let notes_rels = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"../slides/slide{n}.xml\"/>\n\
</Relationships>"
                );
                zip_write_str(&mut zip, opts, &format!("ppt/notesSlides/notesSlide{n}.xml"), &notes_xml)?;
                zip_write_str(
                    &mut zip,
                    opts,
                    &format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"),
                    &notes_rels,
                )?;
            }
        }
    }

    let cursor = zip.finish().map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

fn build_theme_xml(doc: &DeckDocument) -> String {
    let bg = strip_hash(&doc.theme.bg_color);
    let primary = strip_hash(&doc.theme.primary_color);
    let accent = strip_hash(&doc.theme.accent_color);
    let text = strip_hash(&doc.theme.text_color);
    let font = xml_escape(&doc.theme.font_family);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Arunika\">\n\
<a:themeElements>\n\
<a:clrScheme name=\"Arunika\">\n\
<a:dk1><a:srgbClr val=\"{text}\"/></a:dk1>\n\
<a:lt1><a:srgbClr val=\"{bg}\"/></a:lt1>\n\
<a:dk2><a:srgbClr val=\"{primary}\"/></a:dk2>\n\
<a:lt2><a:srgbClr val=\"F8FAFC\"/></a:lt2>\n\
<a:accent1><a:srgbClr val=\"{accent}\"/></a:accent1>\n\
<a:accent2><a:srgbClr val=\"0EA5E9\"/></a:accent2>\n\
<a:accent3><a:srgbClr val=\"10B981\"/></a:accent3>\n\
<a:accent4><a:srgbClr val=\"F59E0B\"/></a:accent4>\n\
<a:accent5><a:srgbClr val=\"EF4444\"/></a:accent5>\n\
<a:accent6><a:srgbClr val=\"8B5CF6\"/></a:accent6>\n\
<a:hlink><a:srgbClr val=\"{accent}\"/></a:hlink>\n\
<a:folHlink><a:srgbClr val=\"6366F1\"/></a:folHlink>\n\
</a:clrScheme>\n\
<a:fontScheme name=\"Arunika\">\n\
<a:majorFont><a:latin typeface=\"{font}\"/></a:majorFont>\n\
<a:minorFont><a:latin typeface=\"{font}\"/></a:minorFont>\n\
</a:fontScheme>\n\
<a:fmtScheme name=\"Arunika\"><a:fillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>\n\
</a:themeElements>\n\
</a:theme>"
    )
}

fn build_slide_xml(
    doc: &DeckDocument,
    slide: &Slide,
    slide_num: usize,
    written_media: &mut Vec<String>,
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    opts: SimpleFileOptions,
) -> Result<(String, String), String> {
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n",
    );
    let mut next_rid = 2usize;
    if slide.notes.as_ref().is_some_and(|s| !s.is_empty()) {
        let rid = format!("rId{next_rid}");
        next_rid += 1;
        rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide{slide_num}.xml\"/>\n"
        ));
    }

    let bg_xml = slide
        .background_color
        .as_deref()
        .map(|hex| {
            format!(
                "<p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>",
                strip_hash(hex)
            )
        })
        .unwrap_or_default();

    let mut sp_tree = String::from(
        "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>",
    );
    let mut shape_id = 2usize;

    if !slide.title.is_empty() {
        let sid = shape_id;
        shape_id += 1;
        let sub_xml = slide
            .subtitle
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|sub| {
                format!(
                    "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"1600\"/><a:t>{}</a:t></a:r></a:p>",
                    xml_escape(sub)
                )
            })
            .unwrap_or_default();
        sp_tree.push_str(&format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{sid}\" name=\"Title\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\n\
<p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\n\
<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"2800\" b=\"1\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>{sub_xml}</p:txBody></p:sp>",
            pt_to_emu(48.0),
            pt_to_emu(28.0),
            pt_to_emu(864.0),
            pt_to_emu(64.0),
            strip_hash(&doc.theme.primary_color),
            xml_escape(&slide.title)
        ));
    }

    for el in &slide.elements {
        let sid = shape_id;
        shape_id += 1;
        match el {
            SlideElement::TextBox {
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                paragraphs,
                align,
                fill_color,
                bullet,
            } => {
                let fill_xml = fill_color
                    .as_deref()
                    .map(|c| {
                        format!(
                            "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
                            strip_hash(c)
                        )
                    })
                    .unwrap_or_else(|| "<a:noFill/>".to_string());
                let algn = match align {
                    TextAlign::Left => "l",
                    TextAlign::Center => "ctr",
                    TextAlign::Right => "r",
                };
                let mut paras_xml = String::new();
                for p in paragraphs {
                    let bu = if *bullet { "<a:buChar char=\"•\"/>" } else { "" };
                    let mut runs_xml = String::new();
                    for r in p {
                        let sz = (r.font_size_pt.unwrap_or(14.0) * 100.0).round() as i32;
                        let b = if r.bold { " b=\"1\"" } else { "" };
                        let i = if r.italic { " i=\"1\"" } else { "" };
                        let u = if r.underline { " u=\"sng\"" } else { "" };
                        let clr = r
                            .color
                            .as_deref()
                            .map(|c| {
                                format!(
                                    "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
                                    strip_hash(c)
                                )
                            })
                            .unwrap_or_default();
                        runs_xml.push_str(&format!(
                            "<a:r><a:rPr lang=\"en-US\" sz=\"{sz}\"{b}{i}{u}>{clr}</a:rPr><a:t>{}</a:t></a:r>",
                            xml_escape(&r.text)
                        ));
                    }
                    paras_xml.push_str(&format!(
                        "<a:p><a:pPr algn=\"{algn}\">{bu}</a:pPr>{runs_xml}</a:p>"
                    ));
                }
                sp_tree.push_str(&format!(
                    "<p:sp><p:nvSpPr><p:cNvPr id=\"{sid}\" name=\"TextBox {sid}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\n\
<p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill_xml}</p:spPr>\n\
<p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>{paras_xml}</p:txBody></p:sp>",
                    pt_to_emu(*x_pt),
                    pt_to_emu(*y_pt),
                    pt_to_emu(*w_pt),
                    pt_to_emu(*h_pt),
                ));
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
                let prst = match shape {
                    ShapeKind::Rect => "rect",
                    ShapeKind::RoundRect => "roundRect",
                    ShapeKind::Ellipse => "ellipse",
                    ShapeKind::Line => "line",
                };
                let fill_xml = fill_color
                    .as_deref()
                    .map(|c| {
                        format!(
                            "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
                            strip_hash(c)
                        )
                    })
                    .unwrap_or_default();
                let ln_xml = line_color
                    .as_deref()
                    .map(|c| {
                        format!(
                            "<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:ln>",
                            strip_hash(c)
                        )
                    })
                    .unwrap_or_default();
                let tx_xml = if text.is_empty() {
                    String::new()
                } else {
                    format!(
                        "<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1400\"/><a:t>{}</a:t></a:r></a:p></p:txBody>",
                        xml_escape(text)
                    )
                };
                sp_tree.push_str(&format!(
                    "<p:sp><p:nvSpPr><p:cNvPr id=\"{sid}\" name=\"Shape {sid}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\n\
<p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"{prst}\"><a:avLst/></a:prstGeom>{fill_xml}{ln_xml}</p:spPr>{tx_xml}</p:sp>",
                    pt_to_emu(*x_pt),
                    pt_to_emu(*y_pt),
                    pt_to_emu(*w_pt),
                    pt_to_emu(*h_pt),
                ));
            }
            SlideElement::Table {
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                rows,
                has_header,
            } => {
                let col_count = rows.first().map(|r| r.len()).unwrap_or(1).max(1);
                let col_w = pt_to_emu(*w_pt) / col_count as i64;
                let row_h = pt_to_emu(*h_pt) / rows.len().max(1) as i64;
                let grid_cols: String = (0..col_count)
                    .map(|_| format!("<a:gridCol w=\"{col_w}\"/>"))
                    .collect();
                let mut rows_xml = String::new();
                for (ri, row) in rows.iter().enumerate() {
                    rows_xml.push_str(&format!("<a:tr h=\"{row_h}\">"));
                    let bold = if *has_header && ri == 0 { " b=\"1\"" } else { "" };
                    for cell in row {
                        rows_xml.push_str(&format!(
                            "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1200\"{bold}/><a:t>{}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>",
                            xml_escape(cell)
                        ));
                    }
                    rows_xml.push_str("</a:tr>");
                }
                sp_tree.push_str(&format!(
                    "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{sid}\" name=\"Table {sid}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>\n\
<p:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></p:xfrm>\n\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"{}\"/><a:tblGrid>{grid_cols}</a:tblGrid>{rows_xml}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
                    pt_to_emu(*x_pt),
                    pt_to_emu(*y_pt),
                    pt_to_emu(*w_pt),
                    pt_to_emu(*h_pt),
                    if *has_header { "1" } else { "0" }
                ));
            }
            SlideElement::Image {
                media_id,
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                alt,
            } => {
                if let Some(bytes) = doc.media.get(media_id) {
                    if !written_media.contains(media_id) {
                        zip_write_bytes(zip, opts, &format!("ppt/media/{media_id}"), bytes)?;
                        written_media.push(media_id.clone());
                    }
                    let rid = format!("rId{next_rid}");
                    next_rid += 1;
                    rels.push_str(&format!(
                        "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{media_id}\"/>\n"
                    ));
                    sp_tree.push_str(&format!(
                        "<p:pic><p:nvPicPr><p:cNvPr id=\"{sid}\" name=\"{}\" descr=\"{}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>\n\
<p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\n\
<p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
                        xml_escape(media_id),
                        xml_escape(alt),
                        pt_to_emu(*x_pt),
                        pt_to_emu(*y_pt),
                        pt_to_emu(*w_pt),
                        pt_to_emu(*h_pt),
                    ));
                }
            }
            SlideElement::Chart {
                x_pt,
                y_pt,
                w_pt,
                h_pt,
                chart,
            } => {
                let summary = chart
                    .series
                    .iter()
                    .map(|s| format!("{}: {:?}", s.name, s.values))
                    .collect::<Vec<_>>()
                    .join(" | ");
                sp_tree.push_str(&format!(
                    "<p:sp><p:nvSpPr><p:cNvPr id=\"{sid}\" name=\"Chart: {}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\n\
<p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"F8FAFC\"/></a:solidFill><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"CBD5E1\"/></a:solidFill></a:ln></p:spPr>\n\
<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1300\" b=\"1\"/><a:t>[Chart] {}</a:t></a:r></a:p><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1000\"/><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
                    xml_escape(&chart.title),
                    pt_to_emu(*x_pt),
                    pt_to_emu(*y_pt),
                    pt_to_emu(*w_pt),
                    pt_to_emu(*h_pt),
                    xml_escape(&chart.title),
                    xml_escape(&summary)
                ));
            }
        }
    }

    let trans_xml = match slide.transition {
        SlideTransition::None => String::new(),
        SlideTransition::Fade => "<p:transition><p:fade/></p:transition>".to_string(),
        SlideTransition::Push => "<p:transition><p:push/></p:transition>".to_string(),
        SlideTransition::Wipe => "<p:transition><p:wipe/></p:transition>".to_string(),
    };

    let show_attr = if slide.hidden { " show=\"0\"" } else { "" };
    let slide_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"{show_attr}>\n\
<p:cSld>{bg_xml}<p:spTree>{sp_tree}</p:spTree></p:cSld>\n\
<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>{trans_xml}\n\
</p:sld>"
    );
    rels.push_str("</Relationships>");
    Ok((slide_xml, rels))
}

fn read_zip_entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut f = archive.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

fn read_zip_bytes(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let mut f = archive.by_name(name).ok()?;
    let mut b = Vec::new();
    f.read_to_end(&mut b).ok()?;
    Some(b)
}

fn extract_tag_inner<'a>(xml: &'a str, open_prefix: &str, close_tag: &str) -> Option<&'a str> {
    let start = xml.find(open_prefix)?;
    let gt = xml[start..].find('>')? + start + 1;
    let end = xml[gt..].find(close_tag)? + gt;
    Some(&xml[gt..end])
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let pat = format!("{attr}=\"");
    let s = tag.find(&pat)? + pat.len();
    let e = tag[s..].find('"')? + s;
    Some(&tag[s..e])
}

fn extract_all_t_text(xml: &str) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    while let Some(s) = xml[pos..].find("<a:t") {
        let abs = pos + s;
        if let Some(gt) = xml[abs..].find('>') {
            let content_start = abs + gt + 1;
            if let Some(end) = xml[content_start..].find("</a:t>") {
                out.push_str(&xml_unescape(&xml[content_start..content_start + end]));
                pos = content_start + end + 6;
                continue;
            }
        }
        break;
    }
    out
}

fn parse_rels_map(rels_xml: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut pos = 0usize;
    while let Some(s) = rels_xml[pos..].find("<Relationship ") {
        let abs = pos + s;
        let end = rels_xml[abs..].find('>').map(|o| abs + o + 1).unwrap_or(rels_xml.len());
        let tag = &rels_xml[abs..end];
        if let (Some(id), Some(target)) = (extract_attr(tag, "Id"), extract_attr(tag, "Target")) {
            map.insert(id.to_string(), target.to_string());
        }
        pos = end;
    }
    map
}

pub fn import_pptx_bytes(bytes: &[u8]) -> Result<DeckDocument, String> {
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|e| format!("Invalid PPTX zip: {e}"))?;

    let mut doc = DeckDocument::new("Imported Deck");
    if let Some(core) = read_zip_entry(&mut archive, "docProps/core.xml") {
        if let Some(t) = extract_tag_inner(&core, "<dc:title", "</dc:title>") {
            if !t.trim().is_empty() {
                doc.title = xml_unescape(t);
            }
        }
        if let Some(a) = extract_tag_inner(&core, "<dc:creator", "</dc:creator>") {
            if !a.trim().is_empty() {
                doc.author = xml_unescape(a);
            }
        }
    }

    if let Some(pres) = read_zip_entry(&mut archive, "ppt/presentation.xml") {
        if pres.contains("screen4x3") {
            doc.aspect = SlideAspect::Standard4x3;
        }
    }

    let mut slide_names: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            let f = archive.by_index(i).ok()?;
            let name = f.name().to_string();
            if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    slide_names.sort_by_key(|name| {
        name.trim_start_matches("ppt/slides/slide")
            .trim_end_matches(".xml")
            .parse::<usize>()
            .unwrap_or(usize::MAX)
    });

    for (idx, sname) in slide_names.iter().enumerate() {
        let Some(sxml) = read_zip_entry(&mut archive, sname) else {
            continue;
        };
        let n = idx + 1;
        let rels_path = format!("ppt/slides/_rels/slide{n}.xml.rels");
        let rels_map = read_zip_entry(&mut archive, &rels_path)
            .map(|r| parse_rels_map(&r))
            .unwrap_or_default();

        let mut slide = Slide::default();
        if sxml.contains("show=\"0\"") {
            slide.hidden = true;
        }
        if sxml.contains("<p:fade") {
            slide.transition = SlideTransition::Fade;
        } else if sxml.contains("<p:push") {
            slide.transition = SlideTransition::Push;
        } else if sxml.contains("<p:wipe") {
            slide.transition = SlideTransition::Wipe;
        }
        if let Some(bg_inner) = extract_tag_inner(&sxml, "<p:bg>", "</p:bg>") {
            if let Some(val) = extract_attr(bg_inner, "val") {
                slide.background_color = Some(format!("#{val}"));
            }
        }

        let mut pos = 0usize;
        while let Some(sp_off) = sxml[pos..].find("<p:sp>") {
            let abs = pos + sp_off;
            let Some(end_off) = sxml[abs..].find("</p:sp>") else {
                break;
            };
            let sp = &sxml[abs..abs + end_off + 7];
            pos = abs + end_off + 7;

            if sp.contains("<p:ph type=\"title\"") {
                let mut paras = Vec::new();
                let mut ppos = 0usize;
                while let Some(po) = sp[ppos..].find("<a:p") {
                    let pabs = ppos + po;
                    let Some(pend) = sp[pabs..].find("</a:p>") else {
                        break;
                    };
                    paras.push(extract_all_t_text(&sp[pabs..pabs + pend + 6]));
                    ppos = pabs + pend + 6;
                }
                if let Some(t) = paras.first() {
                    slide.title = t.clone();
                }
                if let Some(sub) = paras.get(1) {
                    if !sub.is_empty() {
                        slide.subtitle = Some(sub.clone());
                    }
                }
                continue;
            }

            let (x_pt, y_pt, w_pt, h_pt) = parse_xfrm(sp);
            let txt = extract_all_t_text(sp);
            if sp.contains("txBox=\"1\"") || sp.contains("TextBox") {
                let mut paragraphs = Vec::new();
                let mut ppos = 0usize;
                while let Some(po) = sp[ppos..].find("<a:p") {
                    let pabs = ppos + po;
                    let Some(pend) = sp[pabs..].find("</a:p>") else {
                        break;
                    };
                    let pt = extract_all_t_text(&sp[pabs..pabs + pend + 6]);
                    paragraphs.push(vec![TextRun::plain(pt)]);
                    ppos = pabs + pend + 6;
                }
                if paragraphs.is_empty() && !txt.is_empty() {
                    paragraphs.push(vec![TextRun::plain(txt)]);
                }
                slide.elements.push(SlideElement::TextBox {
                    x_pt,
                    y_pt,
                    w_pt,
                    h_pt,
                    paragraphs,
                    align: TextAlign::Left,
                    fill_color: None,
                    bullet: sp.contains("<a:buChar"),
                });
            } else {
                let shape = if sp.contains("prst=\"ellipse\"") {
                    ShapeKind::Ellipse
                } else if sp.contains("prst=\"roundRect\"") {
                    ShapeKind::RoundRect
                } else if sp.contains("prst=\"line\"") {
                    ShapeKind::Line
                } else {
                    ShapeKind::Rect
                };
                slide.elements.push(SlideElement::Shape {
                    shape,
                    x_pt,
                    y_pt,
                    w_pt,
                    h_pt,
                    fill_color: None,
                    line_color: None,
                    text: txt,
                });
            }
        }

        let mut gpos = 0usize;
        while let Some(gf_off) = sxml[gpos..].find("<p:graphicFrame>") {
            let abs = gpos + gf_off;
            let Some(end_off) = sxml[abs..].find("</p:graphicFrame>") else {
                break;
            };
            let gf = &sxml[abs..abs + end_off + 17];
            gpos = abs + end_off + 17;
            if gf.contains("<a:tbl>") {
                let (x_pt, y_pt, w_pt, h_pt) = parse_xfrm(gf);
                let mut rows = Vec::new();
                let mut rpos = 0usize;
                while let Some(ro) = gf[rpos..].find("<a:tr") {
                    let rabs = rpos + ro;
                    let Some(rend) = gf[rabs..].find("</a:tr>") else {
                        break;
                    };
                    let row_xml = &gf[rabs..rabs + rend + 7];
                    rpos = rabs + rend + 7;
                    let mut cells = Vec::new();
                    let mut cpos = 0usize;
                    while let Some(co) = row_xml[cpos..].find("<a:tc") {
                        let cabs = cpos + co;
                        let Some(cend) = row_xml[cabs..].find("</a:tc>") else {
                            break;
                        };
                        cells.push(extract_all_t_text(&row_xml[cabs..cabs + cend + 7]));
                        cpos = cabs + cend + 7;
                    }
                    if !cells.is_empty() {
                        rows.push(cells);
                    }
                }
                if !rows.is_empty() {
                    slide.elements.push(SlideElement::Table {
                        x_pt,
                        y_pt,
                        w_pt,
                        h_pt,
                        rows,
                        has_header: gf.contains("firstRow=\"1\""),
                    });
                }
            }
        }

        let mut ppos = 0usize;
        while let Some(pic_off) = sxml[ppos..].find("<p:pic>") {
            let abs = ppos + pic_off;
            let Some(end_off) = sxml[abs..].find("</p:pic>") else {
                break;
            };
            let pic = &sxml[abs..abs + end_off + 8];
            ppos = abs + end_off + 8;
            if let Some(rid) = extract_attr(pic, "r:embed") {
                if let Some(target) = rels_map.get(rid) {
                    let clean = target.trim_start_matches("../");
                    let zip_path = format!("ppt/{clean}");
                    let media_id = clean.rsplit('/').next().unwrap_or(clean).to_string();
                    if let Some(img_bytes) = read_zip_bytes(&mut archive, &zip_path) {
                        doc.media.insert(media_id.clone(), img_bytes);
                        let (x_pt, y_pt, w_pt, h_pt) = parse_xfrm(pic);
                        let alt = extract_attr(pic, "descr").unwrap_or("").to_string();
                        slide.elements.push(SlideElement::Image {
                            media_id,
                            x_pt,
                            y_pt,
                            w_pt,
                            h_pt,
                            alt,
                        });
                    }
                }
            }
        }

        let notes_path = format!("ppt/notesSlides/notesSlide{n}.xml");
        if let Some(nxml) = read_zip_entry(&mut archive, &notes_path) {
            let nt = extract_all_t_text(&nxml);
            if !nt.trim().is_empty() {
                slide.notes = Some(nt);
            }
        }

        doc.slides.push(slide);
    }

    Ok(doc)
}

fn parse_xfrm(xml: &str) -> (f32, f32, f32, f32) {
    let x = extract_tag_inner(xml, "<a:off", "/>")
        .or_else(|| {
            let s = xml.find("<a:off")?;
            let e = xml[s..].find('>')?;
            Some(&xml[s..s + e + 1])
        })
        .and_then(|t| extract_attr(t, "x"))
        .and_then(|v| v.parse::<f32>().ok())
        .map(emu_to_pt)
        .unwrap_or(48.0);
    let y = xml
        .find("<a:off")
        .and_then(|s| xml[s..].find('>').map(|e| &xml[s..s + e + 1]))
        .and_then(|t| extract_attr(t, "y"))
        .and_then(|v| v.parse::<f32>().ok())
        .map(emu_to_pt)
        .unwrap_or(110.0);
    let w = xml
        .find("<a:ext")
        .and_then(|s| xml[s..].find('>').map(|e| &xml[s..s + e + 1]))
        .and_then(|t| extract_attr(t, "cx"))
        .and_then(|v| v.parse::<f32>().ok())
        .map(emu_to_pt)
        .unwrap_or(400.0);
    let h = xml
        .find("<a:ext")
        .and_then(|s| xml[s..].find('>').map(|e| &xml[s..s + e + 1]))
        .and_then(|t| extract_attr(t, "cy"))
        .and_then(|v| v.parse::<f32>().ok())
        .map(emu_to_pt)
        .unwrap_or(180.0);
    (x, y, w, h)
}
