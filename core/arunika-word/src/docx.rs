use crate::model::{
    Align, Block, CharProps, ContentControlKind, CustomStyle, DocumentProtection, FieldKind,
    ListKind, PageOrientation, ParaProps, Paragraph, RevisionInfo, RevisionKind, Run,
    SectionBreakType, SectionProps, ShapeKind, SmartArtLayout, Table, TableCell, TableRow,
    VMerge, WordChartKind, WordChartSeries, WordDocument,
};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn pt_to_twips(pt: f32) -> i32 {
    (pt * 20.0).round() as i32
}

fn twips_to_pt(twips: f32) -> f32 {
    twips / 20.0
}

fn clean_hex(s: &str) -> String {
    s.trim().trim_start_matches('#').to_uppercase()
}

pub fn export_docx_bytes(doc: &WordDocument) -> Result<Vec<u8>, String> {
    let buf = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(buf);
    let opts = FileOptions::default().compression_method(CompressionMethod::Deflated);

    let has_header = doc.section.header_text.is_some() || doc.section.watermark.is_some();
    let has_footer = doc.section.footer_text.is_some() || doc.section.page_numbers;
    let has_comments = !doc.comments.is_empty();
    let has_footnotes = !doc.footnotes.is_empty();
    let has_endnotes = !doc.endnotes.is_empty();
    let has_lists = doc.blocks.iter().any(|b| match b {
        Block::Para(p) => p.props.list_kind.is_some(),
        _ => false,
    });

    let mut hyperlink_rels: Vec<(String, String)> = Vec::new();
    let mut image_rels: Vec<(String, String)> = Vec::new();
    let mut chart_parts: Vec<(String, String, String)> = Vec::new();
    let mut rel_id_counter = 2usize;

    let mut body_xml = String::new();
    let mut comment_map: HashMap<usize, Vec<u32>> = HashMap::new();
    for c in &doc.comments {
        comment_map.entry(c.block_index).or_default().push(c.id);
    }
    let mut footnote_map: HashMap<usize, Vec<u32>> = HashMap::new();
    for f in &doc.footnotes {
        footnote_map.entry(f.block_index).or_default().push(f.id);
    }
    let mut endnote_map: HashMap<usize, Vec<u32>> = HashMap::new();
    for e in &doc.endnotes {
        endnote_map.entry(e.block_index).or_default().push(e.id);
    }

    for (bi, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::Para(p) => {
                write_paragraph_xml(
                    &mut body_xml,
                    p,
                    comment_map.get(&bi).map(|v| v.as_slice()).unwrap_or(&[]),
                    footnote_map.get(&bi).map(|v| v.as_slice()).unwrap_or(&[]),
                    endnote_map.get(&bi).map(|v| v.as_slice()).unwrap_or(&[]),
                    &mut hyperlink_rels,
                    &mut rel_id_counter,
                );
            }
            Block::Table(t) => {
                write_table_xml(&mut body_xml, t, &mut hyperlink_rels, &mut rel_id_counter);
            }
            Block::PageBreak => {
                body_xml.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
            }
            Block::Toc { title } => {
                let mut entries_xml = String::new();
                for (lvl, txt) in doc.collect_headings() {
                    let indent = ((lvl.saturating_sub(1)) as i32) * 240;
                    entries_xml.push_str(&format!(
                        "<w:p><w:pPr><w:pStyle w:val=\"TOC{lvl}\"/><w:ind w:left=\"{indent}\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                        xml_escape(&txt)
                    ));
                }
                body_xml.push_str(&format!(
                    "<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr>\
<w:sdtContent><w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>\
<w:p><w:fldSimple w:instr=\"TOC \\o &quot;1-3&quot; \\h \\z \\u\"/></w:p>{entries_xml}</w:sdtContent></w:sdt>",
                    xml_escape(title)
                ));
            }
            Block::Image {
                media_id,
                width_pt,
                height_pt,
                alt,
            } => {
                let rid = format!("rId{rel_id_counter}");
                let doc_pr_id = rel_id_counter;
                rel_id_counter += 1;
                image_rels.push((rid.clone(), format!("media/{media_id}")));
                let cx = (*width_pt * 12700.0).round() as i64;
                let cy = (*height_pt * 12700.0).round() as i64;
                let esc_alt = xml_escape(alt);
                body_xml.push_str(&format!(
                    "<w:p><w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\">\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{doc_pr_id}\" name=\"{esc_alt}\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:nvPicPr><pic:cNvPr id=\"{doc_pr_id}\" name=\"{esc_alt}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
                ));
            }
            Block::Equation { latex } => {
                body_xml.push_str(&format!(
                    "<w:p><m:oMathPara><m:oMath><m:r><m:t xml:space=\"preserve\">{}</m:t></m:r></m:oMath></m:oMathPara></w:p>",
                    xml_escape(latex)
                ));
            }
            Block::ContentControl {
                tag,
                alias,
                control_kind,
                value,
                checked,
                options,
            } => {
                let kind_pr = match control_kind {
                    ContentControlKind::CheckBox => format!(
                        "<w14:checkbox xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w14:checked w14:val=\"{}\"/></w14:checkbox>",
                        if *checked { "1" } else { "0" }
                    ),
                    ContentControlKind::DropDown => {
                        let items: String = options
                            .iter()
                            .map(|o| {
                                let esc = xml_escape(o);
                                format!("<w:listItem w:displayText=\"{esc}\" w:value=\"{esc}\"/>")
                            })
                            .collect();
                        format!("<w:dropDownList>{items}</w:dropDownList>")
                    }
                    ContentControlKind::Date => "<w:date/>".to_string(),
                    ContentControlKind::PlainText => "<w:text/>".to_string(),
                    ContentControlKind::RichText => String::new(),
                };
                let display = if *control_kind == ContentControlKind::CheckBox {
                    if *checked { "☒" } else { "☐" }
                } else {
                    value.as_str()
                };
                body_xml.push_str(&format!(
                    "<w:sdt><w:sdtPr><w:alias w:val=\"{}\"/><w:tag w:val=\"{}\"/>{kind_pr}</w:sdtPr><w:sdtContent><w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:sdtContent></w:sdt>",
                    xml_escape(alias),
                    xml_escape(tag),
                    xml_escape(display)
                ));
            }
            Block::Shape {
                shape_kind,
                text,
                width_pt,
                height_pt,
                fill_color,
                border_color,
            } => {
                let kind_str = match shape_kind {
                    ShapeKind::Rect => "rect",
                    ShapeKind::RoundRect => "round_rect",
                    ShapeKind::Ellipse => "ellipse",
                    ShapeKind::Arrow => "arrow",
                    ShapeKind::TextBox => "textbox",
                    ShapeKind::WordArt => "wordart",
                };
                let fill_attr = fill_color
                    .as_deref()
                    .map(|c| format!(" fillcolor=\"#{}\"", clean_hex(c)))
                    .unwrap_or_else(|| " filled=\"f\"".to_string());
                let stroke_attr = border_color
                    .as_deref()
                    .map(|c| format!(" strokecolor=\"#{}\"", clean_hex(c)))
                    .unwrap_or_default();
                body_xml.push_str(&format!(
                    "<w:p><w:r><w:pict><v:shape id=\"shape_{bi}\" type=\"{kind_str}\" style=\"width:{width_pt}pt;height:{height_pt}pt\"{fill_attr}{stroke_attr}><v:textbox><w:txbxContent><w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>",
                    xml_escape(text)
                ));
            }
            Block::Bibliography { title, style } => {
                let mut bib_items = String::new();
                for c in &doc.citations {
                    bib_items.push_str(&format!(
                        "<w:p><w:r><w:t xml:space=\"preserve\">{} ({}). {}. {}</w:t></w:r></w:p>",
                        xml_escape(&c.author),
                        xml_escape(&c.year),
                        xml_escape(&c.title),
                        xml_escape(&c.publisher)
                    ));
                }
                body_xml.push_str(&format!(
                    "<w:sdt><w:sdtPr><w:tag w:val=\"BIBLIOGRAPHY\"/><w:alias w:val=\"{}\"/></w:sdtPr><w:sdtContent><w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>{bib_items}</w:sdtContent></w:sdt>",
                    xml_escape(style),
                    xml_escape(title)
                ));
            }
            Block::SectionBreak(sec) => {
                let spr = build_sect_pr_xml(sec, None, None);
                body_xml.push_str(&format!("<w:p><w:pPr>{spr}</w:pPr></w:p>"));
            }
            Block::Field {
                field_kind,
                target,
                label,
            } => {
                let instr = match field_kind {
                    FieldKind::Ref => format!("REF {} \\h", xml_escape(target)),
                    FieldKind::PageRef => format!("PAGEREF {} \\h", xml_escape(target)),
                    FieldKind::Caption => format!("SEQ {}", xml_escape(target)),
                    FieldKind::IndexEntry => format!("XE &quot;{}&quot;", xml_escape(target)),
                    FieldKind::IndexTable => "INDEX \\c &quot;2&quot;".to_string(),
                };
                let display = if label.is_empty() { target } else { label };
                body_xml.push_str(&format!(
                    "<w:p><w:fldSimple w:instr=\"{instr}\"><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:fldSimple></w:p>",
                    xml_escape(display)
                ));
            }
            Block::Chart {
                title,
                chart_kind,
                categories,
                series,
            } => {
                let rid = format!("rId{rel_id_counter}");
                rel_id_counter += 1;
                let chart_idx = chart_parts.len() + 1;
                let chart_path = format!("word/charts/chart{chart_idx}.xml");
                let chart_xml = build_chart_xml(title, *chart_kind, categories, series);
                chart_parts.push((rid.clone(), format!("charts/chart{chart_idx}.xml"), chart_xml));
                body_xml.push_str(&format!(
                    "<w:p><w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\">\
<wp:extent cx=\"4572000\" cy=\"2743200\"/><wp:docPr id=\"{chart_idx}\" name=\"{}\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
<c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"{rid}\"/>\
</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
                    xml_escape(title)
                ));
                let _ = chart_path;
            }
            Block::SmartArt { layout, items } => {
                let layout_str = match layout {
                    SmartArtLayout::Process => "process",
                    SmartArtLayout::Hierarchy => "hierarchy",
                    SmartArtLayout::Cycle => "cycle",
                    SmartArtLayout::List => "list",
                };
                let items_xml: String = items
                    .iter()
                    .map(|it| format!("<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", xml_escape(it)))
                    .collect();
                body_xml.push_str(&format!(
                    "<w:sdt><w:sdtPr><w:tag w:val=\"SMARTART\"/><w:alias w:val=\"{layout_str}\"/></w:sdtPr><w:sdtContent>{items_xml}</w:sdtContent></w:sdt>"
                ));
            }
        }
    }

    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
    );

    let mut next_rid = rel_id_counter.max(2);
    let mut header_rid: Option<String> = None;
    let mut footer_rid: Option<String> = None;

    if has_lists {
        let rid = format!("rId{next_rid}");
        next_rid += 1;
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>"
        ));
    }
    if has_header {
        let rid = format!("rId{next_rid}");
        next_rid += 1;
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/>"
        ));
        header_rid = Some(rid);
    }
    if has_footer {
        let rid = format!("rId{next_rid}");
        next_rid += 1;
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>"
        ));
        footer_rid = Some(rid);
    }
    if has_comments {
        let rid = format!("rId{next_rid}");
        next_rid += 1;
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments\" Target=\"comments.xml\"/>"
        ));
    }
    if has_footnotes {
        let rid = format!("rId{next_rid}");
        next_rid += 1;
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/>"
        ));
    }
    if has_endnotes {
        let rid = format!("rId{next_rid}");
        next_rid += 1;
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes\" Target=\"endnotes.xml\"/>"
        ));
    }
    {
        let rid = format!("rId{next_rid}");
        let _ = next_rid;
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>"
        ));
    }
    for (rid, url) in &hyperlink_rels {
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
            xml_escape(url)
        ));
    }
    for (rid, target) in &image_rels {
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"{}\"/>",
            xml_escape(target)
        ));
    }
    for (rid, target, _) in &chart_parts {
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"{}\"/>",
            xml_escape(target)
        ));
    }
    doc_rels.push_str("</Relationships>");

    let sect_pr = build_sect_pr_xml(
        &doc.section,
        header_rid.as_deref(),
        footer_rid.as_deref(),
    );

    let document_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\" xmlns:v=\"urn:schemas-microsoft-com:vml\">\
<w:body>{body_xml}{sect_pr}</w:body></w:document>"
    );

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"png\" ContentType=\"image/png\"/>\
<Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>",
    );
    if has_lists {
        content_types.push_str(
            "<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>",
        );
    }
    if has_header {
        content_types.push_str(
            "<Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>",
        );
    }
    if has_footer {
        content_types.push_str(
            "<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>",
        );
    }
    if has_comments {
        content_types.push_str(
            "<Override PartName=\"/word/comments.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml\"/>",
        );
    }
    if has_footnotes {
        content_types.push_str(
            "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>",
        );
    }
    if has_endnotes {
        content_types.push_str(
            "<Override PartName=\"/word/endnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml\"/>",
        );
    }
    content_types.push_str(
        "<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>",
    );
    content_types.push_str(
        "<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>",
    );
    for (_, target, _) in &chart_parts {
        content_types.push_str(&format!(
            "<Override PartName=\"/word/{target}\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
        ));
    }
    content_types.push_str("</Types>");

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
</Relationships>";

    let has_revisions = doc.blocks.iter().any(|b| match b {
        Block::Para(p) => p.runs.iter().any(|r| r.revision.is_some()),
        _ => false,
    });
    let prot_xml = match doc.protection {
        DocumentProtection::None => String::new(),
        DocumentProtection::ReadOnly => {
            "<w:documentProtection w:edit=\"readOnly\" w:enforcement=\"1\"/>".to_string()
        }
        DocumentProtection::Comments => {
            "<w:documentProtection w:edit=\"comments\" w:enforcement=\"1\"/>".to_string()
        }
        DocumentProtection::TrackedChanges => {
            "<w:documentProtection w:edit=\"trackedChanges\" w:enforcement=\"1\"/>".to_string()
        }
        DocumentProtection::Forms => {
            "<w:documentProtection w:edit=\"forms\" w:enforcement=\"1\"/>".to_string()
        }
    };
    let settings_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
{}{}{}<w:defaultTabStop w:val=\"720\"/></w:settings>",
        if has_revisions { "<w:trackRevisions/>" } else { "" },
        if doc.section.different_odd_even { "<w:evenAndOddHeaders/>" } else { "" },
        prot_xml
    );
    let core_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
<dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>",
        xml_escape(&doc.title),
        xml_escape(&doc.author)
    );

    zip_write_str(&mut zip, opts, "[Content_Types].xml", &content_types)?;
    zip_write_str(&mut zip, opts, "_rels/.rels", root_rels)?;
    zip_write_str(&mut zip, opts, "docProps/core.xml", &core_xml)?;
    zip_write_str(&mut zip, opts, "word/_rels/document.xml.rels", &doc_rels)?;
    zip_write_str(&mut zip, opts, "word/document.xml", &document_xml)?;
    zip_write_str(&mut zip, opts, "word/styles.xml", &build_styles_xml(&doc.styles))?;
    zip_write_str(&mut zip, opts, "word/settings.xml", &settings_xml)?;

    if has_lists {
        zip_write_str(&mut zip, opts, "word/numbering.xml", &build_numbering_xml())?;
    }
    for (name, bytes) in &doc.media {
        zip.start_file(format!("word/media/{name}"), opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())?;
    }
    for (_, target, chart_xml) in &chart_parts {
        zip_write_str(&mut zip, opts, &format!("word/{target}"), chart_xml)?;
    }
    if has_header {
        let mut hdr = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">",
        );
        if let Some(wm) = &doc.section.watermark {
            hdr.push_str(&format!(
                "<w:p><w:r><w:pict><v:shape id=\"PowerPlusWaterMarkObject1\" style=\"position:absolute;margin-left:0;margin-top:0;width:468pt;height:117pt;rotation:315;z-index:-251657216;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" fillcolor=\"#CBD5E1\" stroked=\"f\"><v:textpath style=\"font-family:&quot;Calibri&quot;;font-size:1pt\" string=\"{}\"/></v:shape></w:pict></w:r></w:p>",
                xml_escape(wm)
            ));
        }
        if let Some(htext) = &doc.section.header_text {
            hdr.push_str(&format!(
                "<w:p><w:pPr><w:jc w:val=\"right\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"18\"/><w:color w:val=\"64748B\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                xml_escape(htext)
            ));
        }
        hdr.push_str("</w:hdr>");
        zip_write_str(&mut zip, opts, "word/header1.xml", &hdr)?;
    }
    if has_footer {
        let mut ftr = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:ftr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>",
        );
        if let Some(ftext) = &doc.section.footer_text {
            ftr.push_str(&format!(
                "<w:r><w:rPr><w:sz w:val=\"18\"/><w:color w:val=\"64748B\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                xml_escape(ftext)
            ));
        }
        if doc.section.page_numbers {
            if doc.section.footer_text.is_some() {
                ftr.push_str("<w:r><w:t xml:space=\"preserve\">  |  Page </w:t></w:r>");
            } else {
                ftr.push_str("<w:r><w:t xml:space=\"preserve\">Page </w:t></w:r>");
            }
            ftr.push_str("<w:fldSimple w:instr=\" PAGE \"/>");
        }
        ftr.push_str("</w:p></w:ftr>");
        zip_write_str(&mut zip, opts, "word/footer1.xml", &ftr)?;
    }
    if has_comments {
        let mut cxml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
        );
        for c in &doc.comments {
            cxml.push_str(&format!(
                "<w:comment w:id=\"{}\" w:author=\"{}\" w:date=\"{}\"><w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:comment>",
                c.id,
                xml_escape(&c.author),
                xml_escape(&c.date),
                xml_escape(&c.text)
            ));
        }
        cxml.push_str("</w:comments>");
        zip_write_str(&mut zip, opts, "word/comments.xml", &cxml)?;
    }
    if has_footnotes {
        let mut fxml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:footnotes xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
        );
        for f in &doc.footnotes {
            fxml.push_str(&format!(
                "<w:footnote w:id=\"{}\"><w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:footnote>",
                f.id,
                xml_escape(&f.text)
            ));
        }
        fxml.push_str("</w:footnotes>");
        zip_write_str(&mut zip, opts, "word/footnotes.xml", &fxml)?;
    }
    if has_endnotes {
        let mut exml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:endnotes xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
        );
        for e in &doc.endnotes {
            exml.push_str(&format!(
                "<w:endnote w:id=\"{}\"><w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:endnote>",
                e.id,
                xml_escape(&e.text)
            ));
        }
        exml.push_str("</w:endnotes>");
        zip_write_str(&mut zip, opts, "word/endnotes.xml", &exml)?;
    }

    let finished = zip.finish().map_err(|e| e.to_string())?;
    Ok(finished.into_inner())
}

fn build_sect_pr_xml(
    sec: &SectionProps,
    header_rid: Option<&str>,
    footer_rid: Option<&str>,
) -> String {
    let (pg_w, pg_h, orient_attr) = match sec.orientation {
        PageOrientation::Portrait => (
            pt_to_twips(sec.page_width_pt.min(sec.page_height_pt)),
            pt_to_twips(sec.page_height_pt.max(sec.page_width_pt)),
            "",
        ),
        PageOrientation::Landscape => (
            pt_to_twips(sec.page_height_pt.max(sec.page_width_pt)),
            pt_to_twips(sec.page_width_pt.min(sec.page_height_pt)),
            " w:orient=\"landscape\"",
        ),
    };
    let mut sect_pr = String::from("<w:sectPr>");
    if let Some(hrid) = header_rid {
        sect_pr.push_str(&format!("<w:headerReference w:type=\"default\" r:id=\"{hrid}\"/>"));
    }
    if let Some(frid) = footer_rid {
        sect_pr.push_str(&format!("<w:footerReference w:type=\"default\" r:id=\"{frid}\"/>"));
    }
    sect_pr.push_str(&format!(
        "<w:pgSz w:w=\"{pg_w}\" w:h=\"{pg_h}\"{orient_attr}/>\
<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>",
        pt_to_twips(sec.margin_top_pt),
        pt_to_twips(sec.margin_right_pt),
        pt_to_twips(sec.margin_bottom_pt),
        pt_to_twips(sec.margin_left_pt),
    ));
    if sec.columns > 1 {
        sect_pr.push_str(&format!("<w:cols w:num=\"{}\" w:space=\"720\"/>", sec.columns));
    }
    if sec.line_numbering {
        sect_pr.push_str("<w:lnNumType w:countBy=\"1\" w:start=\"1\" w:restart=\"newPage\"/>");
    }
    if let Some(bc) = &sec.page_border_color {
        let hex = clean_hex(bc);
        sect_pr.push_str(&format!(
            "<w:pgBorders w:offsetFrom=\"page\">\
<w:top w:val=\"single\" w:sz=\"12\" w:space=\"24\" w:color=\"{hex}\"/>\
<w:left w:val=\"single\" w:sz=\"12\" w:space=\"24\" w:color=\"{hex}\"/>\
<w:bottom w:val=\"single\" w:sz=\"12\" w:space=\"24\" w:color=\"{hex}\"/>\
<w:right w:val=\"single\" w:sz=\"12\" w:space=\"24\" w:color=\"{hex}\"/>\
</w:pgBorders>"
        ));
    }
    let break_val = match sec.break_type {
        SectionBreakType::NextPage => None,
        SectionBreakType::Continuous => Some("continuous"),
        SectionBreakType::EvenPage => Some("evenPage"),
        SectionBreakType::OddPage => Some("oddPage"),
    };
    if let Some(bv) = break_val {
        sect_pr.push_str(&format!("<w:type w:val=\"{bv}\"/>"));
    }
    if sec.different_first_page {
        sect_pr.push_str("<w:titlePg/>");
    }
    sect_pr.push_str("</w:sectPr>");
    sect_pr
}

fn zip_write_str(
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    opts: FileOptions,
    name: &str,
    content: &str,
) -> Result<(), String> {
    zip.start_file(name, opts).map_err(|e| e.to_string())?;
    zip.write_all(content.as_bytes()).map_err(|e| e.to_string())
}

fn write_paragraph_xml(
    out: &mut String,
    p: &Paragraph,
    comment_ids: &[u32],
    footnote_ids: &[u32],
    endnote_ids: &[u32],
    hyperlink_rels: &mut Vec<(String, String)>,
    rel_counter: &mut usize,
) {
    out.push_str("<w:p>");
    if let Some(bm) = &p.bookmark {
        out.push_str(&format!(
            "<w:bookmarkStart w:id=\"0\" w:name=\"{}\"/>",
            xml_escape(bm)
        ));
    }

    let pr = &p.props;
    let has_ppr = pr.style_id.is_some()
        || pr.align != Align::Left
        || pr.space_before_pt.is_some()
        || pr.space_after_pt.is_some()
        || pr.line_spacing.is_some()
        || pr.indent_left_pt.is_some()
        || pr.indent_first_pt.is_some()
        || pr.page_break_before
        || pr.keep_with_next
        || pr.list_kind.is_some()
        || pr.shading.is_some()
        || pr.border_bottom
        || pr.bidi
        || pr.drop_cap;

    if has_ppr {
        out.push_str("<w:pPr>");
        if let Some(style) = &pr.style_id {
            out.push_str(&format!("<w:pStyle w:val=\"{}\"/>", xml_escape(style)));
        }
        if pr.keep_with_next {
            out.push_str("<w:keepNext/>");
        }
        if pr.page_break_before {
            out.push_str("<w:pageBreakBefore/>");
        }
        if pr.bidi {
            out.push_str("<w:bidi/>");
        }
        if pr.drop_cap {
            out.push_str("<w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/>");
        }
        if let Some(lk) = pr.list_kind {
            let num_id = match lk {
                ListKind::Bullet => 1,
                ListKind::Numbered => 2,
            };
            out.push_str(&format!(
                "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{num_id}\"/></w:numPr>",
                pr.list_level
            ));
        }
        if pr.border_bottom {
            out.push_str("<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"4\" w:color=\"CBD5E1\"/></w:pBdr>");
        }
        if let Some(sh) = &pr.shading {
            out.push_str(&format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", clean_hex(sh)));
        }
        if pr.space_before_pt.is_some() || pr.space_after_pt.is_some() || pr.line_spacing.is_some() {
            let before = pr
                .space_before_pt
                .map(|v| format!(" w:before=\"{}\"", pt_to_twips(v)))
                .unwrap_or_default();
            let after = pr
                .space_after_pt
                .map(|v| format!(" w:after=\"{}\"", pt_to_twips(v)))
                .unwrap_or_default();
            let line = pr
                .line_spacing
                .map(|v| format!(" w:line=\"{}\" w:lineRule=\"auto\"", (v * 240.0).round() as i32))
                .unwrap_or_default();
            out.push_str(&format!("<w:spacing{before}{after}{line}/>"));
        }
        if pr.indent_left_pt.is_some() || pr.indent_first_pt.is_some() {
            let left = pr
                .indent_left_pt
                .map(|v| format!(" w:left=\"{}\"", pt_to_twips(v)))
                .unwrap_or_default();
            let first = pr
                .indent_first_pt
                .map(|v| format!(" w:firstLine=\"{}\"", pt_to_twips(v)))
                .unwrap_or_default();
            out.push_str(&format!("<w:ind{left}{first}/>"));
        }
        if pr.align != Align::Left {
            let jc = match pr.align {
                Align::Left => "left",
                Align::Center => "center",
                Align::Right => "right",
                Align::Justify => "both",
            };
            out.push_str(&format!("<w:jc w:val=\"{jc}\"/>"));
        }
        out.push_str("</w:pPr>");
    }

    for cid in comment_ids {
        out.push_str(&format!("<w:commentRangeStart w:id=\"{cid}\"/>"));
    }

    let mut rev_id = 1usize;
    for r in &p.runs {
        if let Some(rev) = &r.revision {
            let tag = match rev.kind {
                RevisionKind::Insert => "w:ins",
                RevisionKind::Delete => "w:del",
            };
            out.push_str(&format!(
                "<{tag} w:id=\"{rev_id}\" w:author=\"{}\" w:date=\"{}\">",
                xml_escape(&rev.author),
                xml_escape(&rev.date)
            ));
            rev_id += 1;
            if rev.kind == RevisionKind::Delete {
                out.push_str(&format!(
                    "<w:r><w:delText xml:space=\"preserve\">{}</w:delText></w:r></{tag}>",
                    xml_escape(&r.text)
                ));
            } else {
                write_run_xml(out, r);
                out.push_str(&format!("</{tag}>"));
            }
        } else if let Some(url) = &r.hyperlink {
            let rid = format!("rId{}", *rel_counter);
            *rel_counter += 1;
            hyperlink_rels.push((rid.clone(), url.clone()));
            out.push_str(&format!("<w:hyperlink r:id=\"{rid}\">"));
            write_run_xml(out, r);
            out.push_str("</w:hyperlink>");
        } else {
            write_run_xml(out, r);
        }
    }

    for cid in comment_ids {
        out.push_str(&format!(
            "<w:commentRangeEnd w:id=\"{cid}\"/><w:r><w:commentReference w:id=\"{cid}\"/></w:r>"
        ));
    }
    for fid in footnote_ids {
        out.push_str(&format!(
            "<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:footnoteReference w:id=\"{fid}\"/></w:r>"
        ));
    }
    for eid in endnote_ids {
        out.push_str(&format!(
            "<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:endnoteReference w:id=\"{eid}\"/></w:r>"
        ));
    }

    if p.bookmark.is_some() {
        out.push_str("<w:bookmarkEnd w:id=\"0\"/>");
    }
    out.push_str("</w:p>");
}

fn write_run_xml(out: &mut String, r: &Run) {
    out.push_str("<w:r>");
    let cp = &r.props;
    let has_rpr = cp.bold
        || cp.italic
        || cp.underline
        || cp.strike
        || cp.superscript
        || cp.subscript
        || cp.font_family.is_some()
        || cp.font_size_pt.is_some()
        || cp.color.is_some()
        || cp.highlight.is_some()
        || r.hyperlink.is_some();

    if has_rpr {
        out.push_str("<w:rPr>");
        if let Some(ff) = &cp.font_family {
            let esc = xml_escape(ff);
            out.push_str(&format!(
                "<w:rFonts w:ascii=\"{esc}\" w:hAnsi=\"{esc}\" w:cs=\"{esc}\"/>"
            ));
        }
        if cp.bold {
            out.push_str("<w:b/>");
        }
        if cp.italic {
            out.push_str("<w:i/>");
        }
        if cp.strike {
            out.push_str("<w:strike/>");
        }
        if let Some(c) = &cp.color {
            out.push_str(&format!("<w:color w:val=\"{}\"/>", clean_hex(c)));
        } else if r.hyperlink.is_some() {
            out.push_str("<w:color w:val=\"2563EB\"/>");
        }
        if let Some(sz) = cp.font_size_pt {
            let half_pt = (sz * 2.0).round() as i32;
            out.push_str(&format!("<w:sz w:val=\"{half_pt}\"/><w:szCs w:val=\"{half_pt}\"/>"));
        }
        if cp.underline || r.hyperlink.is_some() {
            out.push_str("<w:u w:val=\"single\"/>");
        }
        if let Some(hl) = &cp.highlight {
            out.push_str(&format!("<w:highlight w:val=\"{}\"/>", xml_escape(hl)));
        }
        if cp.superscript {
            out.push_str("<w:vertAlign w:val=\"superscript\"/>");
        } else if cp.subscript {
            out.push_str("<w:vertAlign w:val=\"subscript\"/>");
        }
        out.push_str("</w:rPr>");
    }

    out.push_str(&format!(
        "<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        xml_escape(&r.text)
    ));
}

fn write_table_xml(
    out: &mut String,
    t: &Table,
    hyperlink_rels: &mut Vec<(String, String)>,
    rel_counter: &mut usize,
) {
    let bcolor = t
        .border_color
        .as_deref()
        .map(clean_hex)
        .unwrap_or_else(|| "CBD5E1".to_string());
    out.push_str("<w:tbl><w:tblPr>");
    if let Some(sn) = &t.style_name {
        out.push_str(&format!("<w:tblStyle w:val=\"{}\"/>", xml_escape(sn)));
    }
    out.push_str(&format!(
        "<w:tblW w:w=\"0\" w:type=\"auto\"/>\
<w:tblBorders>\
<w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{bcolor}\"/>\
<w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{bcolor}\"/>\
<w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{bcolor}\"/>\
<w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{bcolor}\"/>\
<w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{bcolor}\"/>\
<w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{bcolor}\"/>\
</w:tblBorders>\
</w:tblPr>"
    ));
    if !t.col_widths_pt.is_empty() {
        out.push_str("<w:tblGrid>");
        for w in &t.col_widths_pt {
            out.push_str(&format!("<w:gridCol w:w=\"{}\"/>", pt_to_twips(*w)));
        }
        out.push_str("</w:tblGrid>");
    }
    for (ri, row) in t.rows.iter().enumerate() {
        out.push_str("<w:tr>");
        if row.is_header || row.cant_split {
            out.push_str("<w:trPr>");
            if row.is_header {
                out.push_str("<w:tblHeader/>");
            }
            if row.cant_split {
                out.push_str("<w:cantSplit/>");
            }
            out.push_str("</w:trPr>");
        }
        for cell in &row.cells {
            out.push_str("<w:tc><w:tcPr>");
            if let Some(w) = cell.width_pt {
                out.push_str(&format!("<w:tcW w:w=\"{}\" w:type=\"dxa\"/>", pt_to_twips(w)));
            }
            if cell.span > 1 {
                out.push_str(&format!("<w:gridSpan w:val=\"{}\"/>", cell.span));
            }
            if let Some(vm) = cell.v_merge {
                match vm {
                    VMerge::Restart => out.push_str("<w:vMerge w:val=\"restart\"/>"),
                    VMerge::Continue => out.push_str("<w:vMerge/>"),
                }
            }
            if let Some(sh) = &cell.shading {
                out.push_str(&format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", clean_hex(sh)));
            } else if t.banded_rows && ri % 2 == 1 && !row.is_header {
                out.push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F8FAFC\"/>");
            }
            if let Some(bc) = &cell.border_color {
                let hex = clean_hex(bc);
                out.push_str(&format!(
                    "<w:tcBorders>\
<w:top w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"{hex}\"/>\
<w:left w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"{hex}\"/>\
<w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"{hex}\"/>\
<w:right w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"{hex}\"/>\
</w:tcBorders>"
                ));
            }
            if let Some(pad) = cell.padding_pt {
                let tw = pt_to_twips(pad);
                out.push_str(&format!(
                    "<w:tcMar><w:top w:w=\"{tw}\" w:type=\"dxa\"/><w:left w:w=\"{tw}\" w:type=\"dxa\"/><w:bottom w:w=\"{tw}\" w:type=\"dxa\"/><w:right w:w=\"{tw}\" w:type=\"dxa\"/></w:tcMar>"
                ));
            }
            out.push_str("</w:tcPr>");
            if cell.blocks.is_empty() {
                out.push_str("<w:p/>");
            } else {
                for cb in &cell.blocks {
                    match cb {
                        Block::Para(p) => write_paragraph_xml(
                            out,
                            p,
                            &[],
                            &[],
                            &[],
                            hyperlink_rels,
                            rel_counter,
                        ),
                        Block::Table(nt) => {
                            write_table_xml(out, nt, hyperlink_rels, rel_counter)
                        }
                        Block::PageBreak
                        | Block::Toc { .. }
                        | Block::Image { .. }
                        | Block::Equation { .. }
                        | Block::ContentControl { .. }
                        | Block::Shape { .. }
                        | Block::Bibliography { .. }
                        | Block::SectionBreak(_)
                        | Block::Field { .. }
                        | Block::Chart { .. }
                        | Block::SmartArt { .. } => {}
                    }
                }
            }
            out.push_str("</w:tc>");
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
}

fn build_styles_xml(custom_styles: &[CustomStyle]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:before=\"0\" w:after=\"240\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"56\"/><w:color w:val=\"0F172A\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"36\"/><w:color w:val=\"1E293B\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"200\" w:after=\"80\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"28\"/><w:color w:val=\"334155\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading3\"><w:name w:val=\"heading 3\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"160\" w:after=\"80\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"24\"/><w:color w:val=\"475569\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:left=\"720\"/></w:pPr><w:rPr><w:i/><w:color w:val=\"475569\"/></w:rPr></w:style>\
<w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/></w:style>",
    );
    for st in custom_styles {
        let based = st
            .based_on
            .as_deref()
            .map(|b| format!("<w:basedOn w:val=\"{}\"/>", xml_escape(b)))
            .unwrap_or_default();
        let ppr = st
            .space_after_pt
            .map(|sp| format!("<w:pPr><w:spacing w:after=\"{}\"/></w:pPr>", pt_to_twips(sp)))
            .unwrap_or_default();
        let mut rpr = String::new();
        if st.bold {
            rpr.push_str("<w:b/>");
        }
        if st.italic {
            rpr.push_str("<w:i/>");
        }
        if let Some(sz) = st.font_size_pt {
            rpr.push_str(&format!("<w:sz w:val=\"{}\"/>", (sz * 2.0).round() as i32));
        }
        if let Some(col) = &st.color {
            rpr.push_str(&format!("<w:color w:val=\"{}\"/>", clean_hex(col)));
        }
        let rpr_wrap = if rpr.is_empty() {
            String::new()
        } else {
            format!("<w:rPr>{rpr}</w:rPr>")
        };
        xml.push_str(&format!(
            "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"{}\"><w:name w:val=\"{}\"/>{based}{ppr}{rpr_wrap}</w:style>",
            xml_escape(&st.id),
            xml_escape(&st.name)
        ));
    }
    xml.push_str("</w:styles>");
    xml
}

fn build_numbering_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"•\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl></w:abstractNum>\
<w:abstractNum w:abstractNumId=\"1\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl></w:abstractNum>\
<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>\
<w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num>\
</w:numbering>".to_string()
}

pub fn import_docx_bytes(bytes: &[u8]) -> Result<WordDocument, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("invalid .docx zip: {e}"))?;

    let doc_xml = read_zip_entry(&mut archive, "word/document.xml")
        .ok_or_else(|| "missing word/document.xml".to_string())?;
    let rels_xml = read_zip_entry(&mut archive, "word/_rels/document.xml.rels").unwrap_or_default();
    let header_xml = read_zip_entry(&mut archive, "word/header1.xml");
    let footer_xml = read_zip_entry(&mut archive, "word/footer1.xml");
    let comments_xml = read_zip_entry(&mut archive, "word/comments.xml");
    let footnotes_xml = read_zip_entry(&mut archive, "word/footnotes.xml");
    let endnotes_xml = read_zip_entry(&mut archive, "word/endnotes.xml");

    let rel_targets = parse_rels_map(&rels_xml);
    let mut doc = WordDocument::new("Imported Document");
    if let Some(core_xml) = read_zip_entry(&mut archive, "docProps/core.xml") {
        if let Some(t) = extract_tag_inner(&core_xml, "<dc:title", "</dc:title>") {
            if !t.trim().is_empty() {
                doc.title = xml_unescape(t);
            }
        }
        if let Some(a) = extract_tag_inner(&core_xml, "<dc:creator", "</dc:creator>") {
            if !a.trim().is_empty() {
                doc.author = xml_unescape(a);
            }
        }
    }
    if let Some(settings_xml) = read_zip_entry(&mut archive, "word/settings.xml") {
        if settings_xml.contains("<w:evenAndOddHeaders") {
            doc.section.different_odd_even = true;
        }
        if let Some(edit) = extract_tag_attr(&settings_xml, "<w:documentProtection", "w:edit") {
            doc.protection = match edit.as_str() {
                "readOnly" => DocumentProtection::ReadOnly,
                "comments" => DocumentProtection::Comments,
                "trackedChanges" => DocumentProtection::TrackedChanges,
                "forms" => DocumentProtection::Forms,
                _ => DocumentProtection::None,
            };
        }
    }
    if let Some(styles_xml) = read_zip_entry(&mut archive, "word/styles.xml") {
        let mut spos = 0usize;
        while let Some(off) = styles_xml[spos..].find("<w:style ") {
            let abs = spos + off;
            if let Some(end) = styles_xml[abs..].find("</w:style>") {
                let block = &styles_xml[abs..abs + end + 10];
                if block.contains("w:customStyle=\"1\"") {
                    let id = extract_attr(block, "w:styleId").unwrap_or_default();
                    let name = extract_tag_attr(block, "<w:name", "w:val").unwrap_or_else(|| id.clone());
                    let based_on = extract_tag_attr(block, "<w:basedOn", "w:val");
                    let bold = block.contains("<w:b/>");
                    let italic = block.contains("<w:i/>");
                    let font_size_pt = extract_tag_attr(block, "<w:sz", "w:val")
                        .and_then(|v| v.parse::<f32>().ok())
                        .map(|v| v / 2.0);
                    let color = extract_tag_attr(block, "<w:color", "w:val").map(|c| format!("#{c}"));
                    let space_after_pt = extract_tag_attr(block, "<w:spacing", "w:after")
                        .and_then(|v| v.parse::<f32>().ok())
                        .map(twips_to_pt);
                    doc.styles.push(CustomStyle {
                        id,
                        name,
                        based_on,
                        bold,
                        italic,
                        font_size_pt,
                        color,
                        space_after_pt,
                    });
                }
                spos = abs + end + 10;
            } else {
                break;
            }
        }
    }

    for idx in 0..archive.len() {
        if let Ok(mut f) = archive.by_index(idx) {
            let name = f.name().to_string();
            if let Some(media_name) = name.strip_prefix("word/media/") {
                if !media_name.is_empty() {
                    let mut buf = Vec::new();
                    if f.read_to_end(&mut buf).is_ok() {
                        doc.media.insert(media_name.to_string(), buf);
                    }
                }
            }
        }
    }

    let body = extract_tag_inner(&doc_xml, "<w:body", "</w:body>").unwrap_or(&doc_xml);
    let mut pos = 0usize;
    while pos < body.len() {
        let next_p = body[pos..].find("<w:p").filter(|&i| {
            let after = body[pos + i + 4..].chars().next();
            matches!(after, Some('>') | Some(' '))
        });
        let next_t = body[pos..].find("<w:tbl").filter(|&i| {
            let after = body[pos + i + 6..].chars().next();
            matches!(after, Some('>') | Some(' '))
        });
        let next_sdt = body[pos..].find("<w:sdt");
        let next_s = body[pos..].find("<w:sectPr");

        let min_off = [next_p, next_t, next_sdt, next_s].into_iter().flatten().min();
        let Some(off) = min_off else {
            break;
        };
        let abs = pos + off;
        if Some(off) == next_s {
            if let Some(end) = body[abs..].find("</w:sectPr>") {
                doc.section = parse_sect_pr(&body[abs..abs + end + 11]);
                pos = abs + end + 11;
            } else {
                break;
            }
        } else if Some(off) == next_sdt {
            if let Some((end, sdt_xml)) = find_balanced_tag(&body[abs..], "<w:sdt", "</w:sdt>") {
                if sdt_xml.contains("w:val=\"BIBLIOGRAPHY\"") {
                    let style = extract_tag_attr(sdt_xml, "<w:alias", "w:val").unwrap_or_else(|| "APA".to_string());
                    let title = extract_tag_inner(sdt_xml, "<w:t>", "</w:t>")
                        .map(xml_unescape)
                        .unwrap_or_else(|| "References".to_string());
                    doc.blocks.push(Block::Bibliography { title, style });
                } else if sdt_xml.contains("w:val=\"SMARTART\"") {
                    let layout_str = extract_tag_attr(sdt_xml, "<w:alias", "w:val").unwrap_or_default();
                    let layout = match layout_str.as_str() {
                        "hierarchy" => SmartArtLayout::Hierarchy,
                        "cycle" => SmartArtLayout::Cycle,
                        "list" => SmartArtLayout::List,
                        _ => SmartArtLayout::Process,
                    };
                    let mut items = Vec::new();
                    let mut ipos = 0usize;
                    while let Some(ioff) = sdt_xml[ipos..].find("<w:p>") {
                        let iabs = ipos + ioff;
                        if let Some(iend) = sdt_xml[iabs..].find("</w:p>") {
                            let txt = extract_plain_text(&sdt_xml[iabs..iabs + iend + 6]);
                            if !txt.is_empty() {
                                items.push(txt);
                            }
                            ipos = iabs + iend + 6;
                        } else {
                            break;
                        }
                    }
                    doc.blocks.push(Block::SmartArt { layout, items });
                } else if sdt_xml.contains("TOC") {
                    let title = extract_tag_inner(sdt_xml, "<w:t", "</w:t>")
                        .map(xml_unescape)
                        .unwrap_or_default();
                    doc.blocks.push(Block::Toc {
                        title: if title.is_empty() {
                            "Table of Contents".to_string()
                        } else {
                            title
                        },
                    });
                } else {
                    let tag = extract_tag_attr(sdt_xml, "<w:tag", "w:val").unwrap_or_default();
                    let alias = extract_tag_attr(sdt_xml, "<w:alias", "w:val").unwrap_or_default();
                    let control_kind = if sdt_xml.contains("w14:checkbox") {
                        ContentControlKind::CheckBox
                    } else if sdt_xml.contains("<w:dropDownList") {
                        ContentControlKind::DropDown
                    } else if sdt_xml.contains("<w:date") {
                        ContentControlKind::Date
                    } else if sdt_xml.contains("<w:text") {
                        ContentControlKind::PlainText
                    } else {
                        ContentControlKind::RichText
                    };
                    let checked = extract_tag_attr(sdt_xml, "<w14:checked", "w14:val")
                        .map(|v| v == "1" || v == "true")
                        .unwrap_or(false);
                    let value = extract_plain_text(sdt_xml);
                    doc.blocks.push(Block::ContentControl {
                        tag,
                        alias,
                        control_kind,
                        value,
                        checked,
                        options: Vec::new(),
                    });
                }
                pos = abs + end;
            } else {
                break;
            }
        } else if Some(off) == next_p {
            if let Some((end, p_xml)) = find_balanced_tag(&body[abs..], "<w:p", "</w:p>") {
                if p_xml.contains("<m:oMath") {
                    let mut math_txt = String::new();
                    let mut mpos = 0usize;
                    while let Some(mo) = p_xml[mpos..].find("<m:t") {
                        let mabs = mpos + mo;
                        if let Some(gt) = p_xml[mabs..].find('>') {
                            let cs = mabs + gt + 1;
                            if let Some(me) = p_xml[cs..].find("</m:t>") {
                                math_txt.push_str(&xml_unescape(&p_xml[cs..cs + me]));
                                mpos = cs + me + 6;
                                continue;
                            }
                        }
                        break;
                    }
                    doc.blocks.push(Block::Equation { latex: math_txt });
                } else if p_xml.contains("<v:shape") {
                    let kind_str = extract_tag_attr(p_xml, "<v:shape", "type").unwrap_or_default();
                    let shape_kind = match kind_str.as_str() {
                        "round_rect" => ShapeKind::RoundRect,
                        "ellipse" => ShapeKind::Ellipse,
                        "arrow" => ShapeKind::Arrow,
                        "textbox" => ShapeKind::TextBox,
                        "wordart" => ShapeKind::WordArt,
                        _ => ShapeKind::Rect,
                    };
                    let fill_color = extract_tag_attr(p_xml, "<v:shape", "fillcolor");
                    let border_color = extract_tag_attr(p_xml, "<v:shape", "strokecolor");
                    let text = extract_plain_text(p_xml);
                    doc.blocks.push(Block::Shape {
                        shape_kind,
                        text,
                        width_pt: 180.0,
                        height_pt: 72.0,
                        fill_color,
                        border_color,
                    });
                } else if p_xml.contains("<w:fldSimple") {
                    let instr = extract_tag_attr(p_xml, "<w:fldSimple", "w:instr").unwrap_or_default();
                    let label = extract_plain_text(p_xml);
                    let upper = instr.trim().to_uppercase();
                    let (field_kind, target) = if let Some(rest) = upper.strip_prefix("PAGEREF ") {
                        (FieldKind::PageRef, rest.split_whitespace().next().unwrap_or("").to_string())
                    } else if let Some(rest) = upper.strip_prefix("REF ") {
                        (FieldKind::Ref, rest.split_whitespace().next().unwrap_or("").to_string())
                    } else if let Some(rest) = upper.strip_prefix("SEQ ") {
                        (FieldKind::Caption, rest.trim().to_string())
                    } else if upper.starts_with("XE ") {
                        let t = instr.split('"').nth(1).unwrap_or("").to_string();
                        (FieldKind::IndexEntry, t)
                    } else {
                        (FieldKind::IndexTable, String::new())
                    };
                    doc.blocks.push(Block::Field {
                        field_kind,
                        target,
                        label,
                    });
                } else if p_xml.contains("<w:drawing>") {
                    if let Some(rid) = extract_tag_attr(p_xml, "<c:chart", "r:id") {
                        let target = rel_targets.get(&rid).cloned().unwrap_or_default();
                        let entry = if target.starts_with("word/") {
                            target
                        } else {
                            format!("word/{target}")
                        };
                        let chart_xml = read_zip_entry(&mut archive, &entry).unwrap_or_default();
                        doc.blocks.push(parse_chart_xml(&chart_xml));
                    } else if let Some(rid) = extract_tag_attr(p_xml, "<a:blip", "r:embed") {
                        let target = rel_targets.get(&rid).cloned().unwrap_or_default();
                        let media_id = target.strip_prefix("media/").unwrap_or(&target).to_string();
                        let cx = extract_tag_attr(p_xml, "<wp:extent", "cx")
                            .and_then(|s| s.parse::<f32>().ok())
                            .map(|v| v / 12700.0)
                            .unwrap_or(72.0);
                        let cy = extract_tag_attr(p_xml, "<wp:extent", "cy")
                            .and_then(|s| s.parse::<f32>().ok())
                            .map(|v| v / 12700.0)
                            .unwrap_or(72.0);
                        let alt = extract_tag_attr(p_xml, "<wp:docPr", "name").unwrap_or_default();
                        doc.blocks.push(Block::Image {
                            media_id,
                            width_pt: cx,
                            height_pt: cy,
                            alt,
                        });
                    }
                } else if p_xml.contains("<w:sectPr") && extract_plain_text(p_xml).is_empty() {
                    if let Some(sect_xml) = extract_tag_inner(p_xml, "<w:sectPr", "</w:sectPr>") {
                        doc.blocks.push(Block::SectionBreak(parse_sect_pr(sect_xml)));
                    }
                } else if p_xml.contains("<w:br w:type=\"page\"") && extract_plain_text(p_xml).is_empty() {
                    doc.blocks.push(Block::PageBreak);
                } else {
                    doc.blocks.push(Block::Para(parse_paragraph(p_xml, &rel_targets)));
                }
                pos = abs + end;
            } else {
                break;
            }
        } else if let Some((end, t_xml)) = find_balanced_tag(&body[abs..], "<w:tbl", "</w:tbl>") {
            doc.blocks.push(Block::Table(parse_table(t_xml, &rel_targets)));
            pos = abs + end;
        } else {
            break;
        }
    }

    if let Some(hxml) = header_xml {
        if let Some(wm) = extract_tag_attr(&hxml, "<v:textpath", "string") {
            if !wm.is_empty() {
                doc.section.watermark = Some(wm);
            }
        }
        let ht = extract_plain_text(&hxml).trim().to_string();
        if !ht.is_empty() {
            doc.section.header_text = Some(ht);
        }
    }
    if let Some(fxml) = footer_xml {
        if fxml.contains("PAGE") {
            doc.section.page_numbers = true;
        }
        let ft = extract_plain_text(&fxml)
            .replace("Page", "")
            .replace('|', "")
            .trim()
            .to_string();
        if !ft.is_empty() {
            doc.section.footer_text = Some(ft);
        }
    }
    if let Some(cxml) = comments_xml {
        let mut cpos = 0usize;
        while let Some(off) = cxml[cpos..].find("<w:comment ") {
            let abs = cpos + off;
            if let Some(end) = cxml[abs..].find("</w:comment>") {
                let block = &cxml[abs..abs + end + 12];
                let id = extract_attr(block, "w:id").and_then(|s| s.parse().ok()).unwrap_or(1);
                let author = extract_attr(block, "w:author").unwrap_or_else(|| "Author".to_string());
                let date = extract_attr(block, "w:date").unwrap_or_default();
                let text = extract_plain_text(block);
                doc.comments.push(crate::model::Comment {
                    id,
                    block_index: 0,
                    author,
                    date,
                    text,
                    resolved: false,
                });
                cpos = abs + end + 12;
            } else {
                break;
            }
        }
    }
    if let Some(fnxml) = footnotes_xml {
        let mut fpos = 0usize;
        while let Some(off) = fnxml[fpos..].find("<w:footnote ") {
            let abs = fpos + off;
            if let Some(end) = fnxml[abs..].find("</w:footnote>") {
                let block = &fnxml[abs..abs + end + 13];
                let id = extract_attr(block, "w:id").and_then(|s| s.parse().ok()).unwrap_or(1);
                let text = extract_plain_text(block);
                if id > 0 && !text.is_empty() {
                    doc.footnotes.push(crate::model::Footnote {
                        id,
                        block_index: 0,
                        text,
                    });
                }
                fpos = abs + end + 13;
            } else {
                break;
            }
        }
    }
    if let Some(enxml) = endnotes_xml {
        let mut epos = 0usize;
        while let Some(off) = enxml[epos..].find("<w:endnote ") {
            let abs = epos + off;
            if let Some(end) = enxml[abs..].find("</w:endnote>") {
                let block = &enxml[abs..abs + end + 12];
                let id = extract_attr(block, "w:id").and_then(|s| s.parse().ok()).unwrap_or(1);
                let text = extract_plain_text(block);
                if id > 0 && !text.is_empty() {
                    doc.endnotes.push(crate::model::Endnote {
                        id,
                        block_index: 0,
                        text,
                    });
                }
                epos = abs + end + 12;
            } else {
                break;
            }
        }
    }

    Ok(doc)
}

fn read_zip_entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut f = archive.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

fn parse_rels_map(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut pos = 0usize;
    while let Some(off) = xml[pos..].find("<Relationship ") {
        let abs = pos + off;
        if let Some(end) = xml[abs..].find('>') {
            let tag = &xml[abs..abs + end + 1];
            if let (Some(id), Some(target)) = (extract_attr(tag, "Id"), extract_attr(tag, "Target")) {
                map.insert(id, target);
            }
            pos = abs + end + 1;
        } else {
            break;
        }
    }
    map
}

fn parse_sect_pr(xml: &str) -> SectionProps {
    let mut sec = SectionProps::default();
    if let Some(w) = extract_attr(xml, "w:w").and_then(|v| v.parse::<f32>().ok()) {
        sec.page_width_pt = twips_to_pt(w);
    }
    if let Some(h) = extract_attr(xml, "w:h").and_then(|v| v.parse::<f32>().ok()) {
        sec.page_height_pt = twips_to_pt(h);
    }
    if extract_attr(xml, "w:orient").as_deref() == Some("landscape") {
        sec.orientation = PageOrientation::Landscape;
    }
    if let Some(v) = extract_attr(xml, "w:top").and_then(|v| v.parse::<f32>().ok()) {
        sec.margin_top_pt = twips_to_pt(v);
    }
    if let Some(v) = extract_attr(xml, "w:bottom").and_then(|v| v.parse::<f32>().ok()) {
        sec.margin_bottom_pt = twips_to_pt(v);
    }
    if let Some(v) = extract_attr(xml, "w:left").and_then(|v| v.parse::<f32>().ok()) {
        sec.margin_left_pt = twips_to_pt(v);
    }
    if let Some(v) = extract_attr(xml, "w:right").and_then(|v| v.parse::<f32>().ok()) {
        sec.margin_right_pt = twips_to_pt(v);
    }
    if let Some(c) = extract_attr(xml, "w:num").and_then(|v| v.parse::<u16>().ok()) {
        sec.columns = c.max(1);
    }
    if xml.contains("<w:lnNumType") {
        sec.line_numbering = true;
    }
    if let Some(bc) = extract_tag_attr(xml, "<w:top", "w:color").filter(|_| xml.contains("<w:pgBorders")) {
        sec.page_border_color = Some(format!("#{bc}"));
    }
    if let Some(bt) = extract_tag_attr(xml, "<w:type", "w:val") {
        sec.break_type = match bt.as_str() {
            "continuous" => SectionBreakType::Continuous,
            "evenPage" => SectionBreakType::EvenPage,
            "oddPage" => SectionBreakType::OddPage,
            _ => SectionBreakType::NextPage,
        };
    }
    if xml.contains("<w:titlePg") {
        sec.different_first_page = true;
    }
    sec
}

fn parse_paragraph(xml: &str, rels: &HashMap<String, String>) -> Paragraph {
    let mut props = ParaProps::default();
    if let Some(ppr) = extract_tag_inner(xml, "<w:pPr", "</w:pPr>") {
        if let Some(st) = extract_tag_attr(ppr, "<w:pStyle", "w:val") {
            props.style_id = Some(st);
        }
        if let Some(jc) = extract_tag_attr(ppr, "<w:jc", "w:val") {
            props.align = match jc.as_str() {
                "center" => Align::Center,
                "right" => Align::Right,
                "both" | "justify" => Align::Justify,
                _ => Align::Left,
            };
        }
        if ppr.contains("<w:keepNext") {
            props.keep_with_next = true;
        }
        if ppr.contains("<w:pageBreakBefore") {
            props.page_break_before = true;
        }
        if ppr.contains("<w:bidi") {
            props.bidi = true;
        }
        if ppr.contains("w:dropCap=\"drop\"") {
            props.drop_cap = true;
        }
        if let Some(num_id) = extract_tag_attr(ppr, "<w:numId", "w:val") {
            props.list_kind = Some(if num_id == "1" {
                ListKind::Bullet
            } else {
                ListKind::Numbered
            });
        }
        if let Some(lvl) = extract_tag_attr(ppr, "<w:ilvl", "w:val").and_then(|s| s.parse().ok()) {
            props.list_level = lvl;
        }
        if ppr.contains("<w:pBdr>") && ppr.contains("<w:bottom") {
            props.border_bottom = true;
        }
        if let Some(sh) = extract_tag_attr(ppr, "<w:shd", "w:fill").filter(|s| s != "auto") {
            props.shading = Some(format!("#{sh}"));
        }
        if let Some(before) = extract_tag_attr(ppr, "<w:spacing", "w:before").and_then(|s| s.parse::<f32>().ok()) {
            props.space_before_pt = Some(twips_to_pt(before));
        }
        if let Some(after) = extract_tag_attr(ppr, "<w:spacing", "w:after").and_then(|s| s.parse::<f32>().ok()) {
            props.space_after_pt = Some(twips_to_pt(after));
        }
        if let Some(line) = extract_tag_attr(ppr, "<w:spacing", "w:line").and_then(|s| s.parse::<f32>().ok()) {
            props.line_spacing = Some(line / 240.0);
        }
        if let Some(left) = extract_tag_attr(ppr, "<w:ind", "w:left").and_then(|s| s.parse::<f32>().ok()) {
            props.indent_left_pt = Some(twips_to_pt(left));
        }
        if let Some(first) = extract_tag_attr(ppr, "<w:ind", "w:firstLine").and_then(|s| s.parse::<f32>().ok()) {
            props.indent_first_pt = Some(twips_to_pt(first));
        }
    }

    let mut runs = Vec::new();
    let mut pos = 0usize;
    while pos < xml.len() {
        let next_ins = xml[pos..].find("<w:ins");
        let next_del = xml[pos..].find("<w:del").filter(|&i| {
            let after = xml[pos + i + 6..].chars().next();
            matches!(after, Some('>') | Some(' '))
        });
        let next_hl = xml[pos..].find("<w:hyperlink");
        let next_r = xml[pos..].find("<w:r").filter(|&i| {
            let after = xml[pos + i + 4..].chars().next();
            matches!(after, Some('>') | Some(' '))
        });
        let min_off = [next_ins, next_del, next_hl, next_r].into_iter().flatten().min();
        let Some(off) = min_off else {
            break;
        };
        let abs = pos + off;
        if Some(off) == next_ins {
            if let Some((end, ins_xml)) = find_balanced_tag(&xml[abs..], "<w:ins", "</w:ins>") {
                let author = extract_attr(ins_xml, "w:author").unwrap_or_else(|| "Author".to_string());
                let date = extract_attr(ins_xml, "w:date").unwrap_or_default();
                let mut rpos = 0usize;
                while let Some(roff) = ins_xml[rpos..].find("<w:r") {
                    let rabs = rpos + roff;
                    if let Some((rend, rxml)) = find_balanced_tag(&ins_xml[rabs..], "<w:r", "</w:r>") {
                        let mut run = parse_run(rxml);
                        run.revision = Some(RevisionInfo {
                            kind: RevisionKind::Insert,
                            author: author.clone(),
                            date: date.clone(),
                        });
                        if !run.text.is_empty() {
                            runs.push(run);
                        }
                        rpos = rabs + rend;
                    } else {
                        break;
                    }
                }
                pos = abs + end;
            } else {
                break;
            }
        } else if Some(off) == next_del {
            if let Some((end, del_xml)) = find_balanced_tag(&xml[abs..], "<w:del", "</w:del>") {
                let author = extract_attr(del_xml, "w:author").unwrap_or_else(|| "Author".to_string());
                let date = extract_attr(del_xml, "w:date").unwrap_or_default();
                let text = extract_tag_inner(del_xml, "<w:delText", "</w:delText>")
                    .map(xml_unescape)
                    .unwrap_or_default();
                if !text.is_empty() {
                    runs.push(Run {
                        text,
                        props: CharProps::default(),
                        hyperlink: None,
                        revision: Some(RevisionInfo {
                            kind: RevisionKind::Delete,
                            author,
                            date,
                        }),
                    });
                }
                pos = abs + end;
            } else {
                break;
            }
        } else if Some(off) == next_hl {
            if let Some((end, hl_xml)) = find_balanced_tag(&xml[abs..], "<w:hyperlink", "</w:hyperlink>") {
                let url = extract_attr(hl_xml, "r:id").and_then(|id| rels.get(&id).cloned());
                let mut rpos = 0usize;
                while let Some(roff) = hl_xml[rpos..].find("<w:r") {
                    let rabs = rpos + roff;
                    if let Some((rend, rxml)) = find_balanced_tag(&hl_xml[rabs..], "<w:r", "</w:r>") {
                        let mut run = parse_run(rxml);
                        run.hyperlink = url.clone();
                        if !run.text.is_empty() {
                            runs.push(run);
                        }
                        rpos = rabs + rend;
                    } else {
                        break;
                    }
                }
                pos = abs + end;
            } else {
                break;
            }
        } else if let Some((end, rxml)) = find_balanced_tag(&xml[abs..], "<w:r", "</w:r>") {
            let run = parse_run(rxml);
            if !run.text.is_empty() {
                runs.push(run);
            }
            pos = abs + end;
        } else {
            break;
        }
    }
    if runs.is_empty() {
        runs.push(Run::plain(""));
    }

    let bookmark = extract_tag_attr(xml, "<w:bookmarkStart", "w:name");
    Paragraph {
        props,
        runs,
        bookmark,
    }
}

fn parse_run(xml: &str) -> Run {
    let mut cp = CharProps::default();
    if let Some(rpr) = extract_tag_inner(xml, "<w:rPr", "</w:rPr>") {
        cp.bold = rpr.contains("<w:b/>") || rpr.contains("<w:b ");
        cp.italic = rpr.contains("<w:i/>") || rpr.contains("<w:i ");
        cp.underline = rpr.contains("<w:u ");
        cp.strike = rpr.contains("<w:strike");
        if let Some(c) = extract_tag_attr(rpr, "<w:color", "w:val") {
            cp.color = Some(format!("#{c}"));
        }
        if let Some(sz) = extract_tag_attr(rpr, "<w:sz", "w:val").and_then(|s| s.parse::<f32>().ok()) {
            cp.font_size_pt = Some(sz / 2.0);
        }
        if let Some(ff) = extract_tag_attr(rpr, "<w:rFonts", "w:ascii") {
            cp.font_family = Some(ff);
        }
    }
    let text = extract_plain_text(xml);
    Run {
        text,
        props: cp,
        hyperlink: None,
        revision: None,
    }
}

fn parse_table(xml: &str, rels: &HashMap<String, String>) -> Table {
    let mut rows = Vec::new();
    let mut pos = 0usize;
    while let Some(off) = xml[pos..].find("<w:tr") {
        let abs = pos + off;
        if let Some((end, tr_xml)) = find_balanced_tag(&xml[abs..], "<w:tr", "</w:tr>") {
            let is_header = tr_xml.contains("<w:tblHeader");
            let mut cells = Vec::new();
            let mut cpos = 0usize;
            while let Some(coff) = tr_xml[cpos..].find("<w:tc") {
                let cabs = cpos + coff;
                let after = tr_xml[cabs + 5..].chars().next();
                if !matches!(after, Some('>') | Some(' ')) {
                    cpos = cabs + 5;
                    continue;
                }
                if let Some((cend, tc_xml)) = find_balanced_tag(&tr_xml[cabs..], "<w:tc", "</w:tc>") {
                    let span = extract_tag_attr(tc_xml, "<w:gridSpan", "w:val")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(1);
                    let v_merge = if tc_xml.contains("<w:vMerge w:val=\"restart\"") {
                        Some(VMerge::Restart)
                    } else if tc_xml.contains("<w:vMerge") {
                        Some(VMerge::Continue)
                    } else {
                        None
                    };
                    let shading = extract_tag_attr(tc_xml, "<w:shd", "w:fill")
                        .filter(|s| s != "auto")
                        .map(|s| format!("#{s}"));
                    let border_color = extract_tag_inner(tc_xml, "<w:tcBorders", "</w:tcBorders>")
                        .and_then(|b| extract_tag_attr(b, "<w:top", "w:color"))
                        .map(|c| format!("#{c}"));
                    let padding_pt = extract_tag_inner(tc_xml, "<w:tcMar", "</w:tcMar>")
                        .and_then(|m| extract_tag_attr(m, "<w:top", "w:w"))
                        .and_then(|w| w.parse::<f32>().ok())
                        .map(twips_to_pt);
                    let mut cell_blocks = Vec::new();
                    let mut ppos = 0usize;
                    while let Some(poff) = tc_xml[ppos..].find("<w:p") {
                        let pabs = ppos + poff;
                        let pafter = tc_xml[pabs + 4..].chars().next();
                        if !matches!(pafter, Some('>') | Some(' ')) {
                            ppos = pabs + 4;
                            continue;
                        }
                        if let Some((pend, pxml)) = find_balanced_tag(&tc_xml[pabs..], "<w:p", "</w:p>") {
                            cell_blocks.push(Block::Para(parse_paragraph(pxml, rels)));
                            ppos = pabs + pend;
                        } else {
                            break;
                        }
                    }
                    if cell_blocks.is_empty() {
                        cell_blocks.push(Block::Para(Paragraph::with_text("")));
                    }
                    cells.push(TableCell {
                        blocks: cell_blocks,
                        span,
                        v_merge,
                        width_pt: None,
                        shading,
                        padding_pt,
                        border_color,
                    });
                    cpos = cabs + cend;
                } else {
                    break;
                }
            }
            rows.push(TableRow {
                cells,
                is_header,
                cant_split: tr_xml.contains("<w:cantSplit"),
            });
            pos = abs + end;
        } else {
            break;
        }
    }
    Table {
        col_widths_pt: Vec::new(),
        rows,
        style_name: Some("TableGrid".to_string()),
        banded_rows: true,
        border_color: None,
    }
}

fn find_balanced_tag<'a>(s: &'a str, open_prefix: &str, close_tag: &str) -> Option<(usize, &'a str)> {
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < s.len() {
        if s[i..].starts_with(open_prefix) {
            let after = s[i + open_prefix.len()..].chars().next();
            if matches!(after, Some('>') | Some(' ')) {
                if let Some(gt) = s[i..].find('>') {
                    if gt > 0 && s.as_bytes()[i + gt - 1] == b'/' {
                        if depth == 0 {
                            return Some((i + gt + 1, &s[..i + gt + 1]));
                        }
                    } else {
                        depth += 1;
                    }
                    i += gt + 1;
                    continue;
                }
            }
        }
        if s[i..].starts_with(close_tag) {
            if depth > 0 {
                depth -= 1;
            }
            if depth == 0 {
                let end = i + close_tag.len();
                return Some((end, &s[..end]));
            }
            i += close_tag.len();
            continue;
        }
        let ch_len = s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += ch_len;
    }
    None
}

fn extract_tag_inner<'a>(xml: &'a str, start_prefix: &str, end_tag: &str) -> Option<&'a str> {
    let s = xml.find(start_prefix)?;
    let gt = xml[s..].find('>')?;
    let content_start = s + gt + 1;
    let e = xml[content_start..].find(end_tag)?;
    Some(&xml[content_start..content_start + e])
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let pat = format!("{attr}=\"");
    let idx = tag.find(&pat)?;
    let rest = &tag[idx + pat.len()..];
    let end = rest.find('"')?;
    Some(xml_unescape(&rest[..end]))
}

fn extract_tag_attr(xml: &str, tag_prefix: &str, attr: &str) -> Option<String> {
    let idx = xml.find(tag_prefix)?;
    let end = xml[idx..].find('>')?;
    extract_attr(&xml[idx..idx + end + 1], attr)
}

fn extract_plain_text(xml: &str) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    while let Some(off) = xml[pos..].find("<w:t") {
        let abs = pos + off;
        let after = xml[abs + 4..].chars().next();
        if !matches!(after, Some('>') | Some(' ')) {
            pos = abs + 4;
            continue;
        }
        let Some(gt) = xml[abs..].find('>') else {
            break;
        };
        let content_start = abs + gt + 1;
        let Some(end) = xml[content_start..].find("</w:t>") else {
            break;
        };
        out.push_str(&xml_unescape(&xml[content_start..content_start + end]));
        pos = content_start + end + 6;
    }
    out
}

fn build_chart_xml(
    title: &str,
    chart_kind: WordChartKind,
    categories: &[String],
    series: &[WordChartSeries],
) -> String {
    let tag = match chart_kind {
        WordChartKind::Bar => "c:barChart",
        WordChartKind::Line => "c:lineChart",
        WordChartKind::Pie => "c:pieChart",
    };
    let cat_pts: String = categories
        .iter()
        .enumerate()
        .map(|(i, c)| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", xml_escape(c)))
        .collect();
    let mut ser_xml = String::new();
    for (si, s) in series.iter().enumerate() {
        let val_pts: String = s
            .values
            .iter()
            .enumerate()
            .map(|(vi, v)| format!("<c:pt idx=\"{vi}\"><c:v>{v}</c:v></c:pt>"))
            .collect();
        ser_xml.push_str(&format!(
            "<c:ser><c:idx val=\"{si}\"/><c:order val=\"{si}\"/><c:tx><c:v>{}</c:v></c:tx>\
<c:cat><c:strLit><c:ptCount val=\"{}\"/>{cat_pts}</c:strLit></c:cat>\
<c:val><c:numLit><c:ptCount val=\"{}\"/>{val_pts}</c:numLit></c:val></c:ser>",
            xml_escape(&s.name),
            categories.len(),
            s.values.len()
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{}</a:t></a:r></a:p></c:rich></c:tx></c:title>\
<c:plotArea><{tag}>{ser_xml}</{tag}></c:plotArea></c:chart></c:chartSpace>",
        xml_escape(title)
    )
}

fn parse_chart_xml(xml: &str) -> Block {
    let title = extract_tag_inner(xml, "<a:t>", "</a:t>")
        .map(xml_unescape)
        .unwrap_or_else(|| "Chart".to_string());
    let chart_kind = if xml.contains("<c:lineChart") {
        WordChartKind::Line
    } else if xml.contains("<c:pieChart") {
        WordChartKind::Pie
    } else {
        WordChartKind::Bar
    };
    let mut categories = Vec::new();
    if let Some(cat_block) = extract_tag_inner(xml, "<c:cat>", "</c:cat>") {
        let mut pos = 0usize;
        while let Some(off) = cat_block[pos..].find("<c:v>") {
            let abs = pos + off + 5;
            if let Some(end) = cat_block[abs..].find("</c:v>") {
                categories.push(xml_unescape(&cat_block[abs..abs + end]));
                pos = abs + end + 6;
            } else {
                break;
            }
        }
    }
    let mut series = Vec::new();
    let mut spos = 0usize;
    while let Some(off) = xml[spos..].find("<c:ser>") {
        let abs = spos + off;
        if let Some(end) = xml[abs..].find("</c:ser>") {
            let sxml = &xml[abs..abs + end + 8];
            let name = extract_tag_inner(sxml, "<c:tx><c:v>", "</c:v>")
                .map(xml_unescape)
                .unwrap_or_default();
            let mut values = Vec::new();
            if let Some(vblock) = extract_tag_inner(sxml, "<c:val>", "</c:val>") {
                let mut vpos = 0usize;
                while let Some(voff) = vblock[vpos..].find("<c:v>") {
                    let vabs = vpos + voff + 5;
                    if let Some(vend) = vblock[vabs..].find("</c:v>") {
                        if let Ok(num) = vblock[vabs..vabs + vend].parse::<f64>() {
                            values.push(num);
                        }
                        vpos = vabs + vend + 6;
                    } else {
                        break;
                    }
                }
            }
            series.push(WordChartSeries { name, values });
            spos = abs + end + 8;
        } else {
            break;
        }
    }
    Block::Chart {
        title,
        chart_kind,
        categories,
        series,
    }
}
