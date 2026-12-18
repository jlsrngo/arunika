use crate::model::{Block, WordDocument};
use std::io::{Cursor, Write};
use zip::write::FileOptions;
use zip::CompressionMethod;
use zip::ZipWriter;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn export_odt_bytes(doc: &WordDocument) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let stored = FileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = FileOptions::default().compression_method(CompressionMethod::Deflated);

        zip.start_file("mimetype", stored).map_err(|e| e.to_string())?;
        zip.write_all(b"application/vnd.oasis.opendocument.text")
            .map_err(|e| e.to_string())?;

        let manifest = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">\
<manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.2\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>\
<manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
</manifest:manifest>";
        zip.start_file("META-INF/manifest.xml", deflated)
            .map_err(|e| e.to_string())?;
        zip.write_all(manifest.as_bytes())
            .map_err(|e| e.to_string())?;

        let mut body = String::new();
        for b in &doc.blocks {
            match b {
                Block::Para(p) => {
                    let txt = xml_escape(&p.text());
                    let lvl = match p.props.style_id.as_deref() {
                        Some("Title") | Some("Heading1") => Some(1),
                        Some("Heading2") => Some(2),
                        Some("Heading3") => Some(3),
                        _ => None,
                    };
                    if let Some(lvl) = lvl {
                        body.push_str(&format!(
                            "<text:h text:outline-level=\"{lvl}\">{txt}</text:h>"
                        ));
                    } else {
                        body.push_str(&format!("<text:p>{txt}</text:p>"));
                    }
                }
                Block::Table(t) => {
                    body.push_str("<table:table>");
                    for r in &t.rows {
                        body.push_str("<table:table-row>");
                        for c in &r.cells {
                            body.push_str(&format!(
                                "<table:table-cell><text:p>{}</text:p></table:table-cell>",
                                xml_escape(&c.text())
                            ));
                        }
                        body.push_str("</table:table-row>");
                    }
                    body.push_str("</table:table>");
                }
                Block::Shape { text, .. } => {
                    body.push_str(&format!("<text:p>{}</text:p>", xml_escape(text)));
                }
                Block::Equation { latex } => {
                    body.push_str(&format!("<text:p>{}</text:p>", xml_escape(latex)));
                }
                Block::Field { label, target, .. } => {
                    let txt = if label.is_empty() { target } else { label };
                    body.push_str(&format!("<text:p>{}</text:p>", xml_escape(txt)));
                }
                Block::SmartArt { items, .. } => {
                    body.push_str(&format!("<text:p>{}</text:p>", xml_escape(&items.join(" -> "))));
                }
                Block::Chart { title, .. } => {
                    body.push_str(&format!("<text:p>[Chart: {}]</text:p>", xml_escape(title)));
                }
                Block::Bibliography { title, .. } => {
                    body.push_str(&format!("<text:h text:outline-level=\"1\">{}</text:h>", xml_escape(title)));
                    for c in &doc.citations {
                        body.push_str(&format!(
                            "<text:p>{} ({}). {}. {}</text:p>",
                            xml_escape(&c.author),
                            xml_escape(&c.year),
                            xml_escape(&c.title),
                            xml_escape(&c.publisher)
                        ));
                    }
                }
                Block::Toc { title } => {
                    body.push_str(&format!("<text:h text:outline-level=\"1\">{}</text:h>", xml_escape(title)));
                }
                Block::ContentControl { value, .. } => {
                    body.push_str(&format!("<text:p>{}</text:p>", xml_escape(value)));
                }
                Block::PageBreak | Block::SectionBreak(_) | Block::Image { .. } => {}
            }
        }

        let content_xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
office:version=\"1.2\">\
<office:body><office:text>{body}</office:text></office:body>\
</office:document-content>"
        );
        zip.start_file("content.xml", deflated)
            .map_err(|e| e.to_string())?;
        zip.write_all(content_xml.as_bytes())
            .map_err(|e| e.to_string())?;
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}
