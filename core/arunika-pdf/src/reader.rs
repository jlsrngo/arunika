use crate::model::{PdfDocument, PdfElement, PdfPage};
use flate2::read::ZlibDecoder;
use std::io::Read;

pub fn import_pdf_bytes(bytes: &[u8]) -> Result<PdfDocument, String> {
    if !bytes.starts_with(b"%PDF-") {
        return Err("[CHECK] Not a valid PDF file (missing %PDF- header)".to_string());
    }
    let raw = String::from_utf8_lossy(bytes);
    let title = extract_info_field(&raw, "/Title").unwrap_or_else(|| "Imported PDF".to_string());
    let author = extract_info_field(&raw, "/Author").unwrap_or_else(|| "Arunika".to_string());

    let mut pages = Vec::new();
    let mut pos = 0usize;
    while let Some(stream_idx) = find_bytes(&bytes[pos..], b"stream") {
        let abs_stream = pos + stream_idx;
        let dict_start = abs_stream.saturating_sub(256);
        let dict_slice = String::from_utf8_lossy(&bytes[dict_start..abs_stream]);
        let mut data_start = abs_stream + 6;
        if bytes.get(data_start) == Some(&b'\r') {
            data_start += 1;
        }
        if bytes.get(data_start) == Some(&b'\n') {
            data_start += 1;
        }
        let Some(end_off) = find_bytes(&bytes[data_start..], b"endstream") else {
            break;
        };
        let stream_bytes = &bytes[data_start..data_start + end_off];
        pos = data_start + end_off + 9;

        let decoded = if dict_slice.contains("/FlateDecode") {
            let mut dec = ZlibDecoder::new(stream_bytes);
            let mut s = String::new();
            if dec.read_to_string(&mut s).is_ok() {
                s
            } else {
                String::new()
            }
        } else {
            String::from_utf8_lossy(stream_bytes).into_owned()
        };

        let text = extract_text_from_content_stream(&decoded);
        if !text.is_empty() {
            let mut page = PdfPage::default();
            let mut y = 56.0f32;
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                page.elements.push(PdfElement::Text {
                    text: trimmed.to_string(),
                    x_pt: 54.0,
                    y_pt: y,
                    font_size_pt: 11.0,
                    bold: false,
                    italic: false,
                    color: None,
                    max_width_pt: Some(485.0),
                });
                y += 16.0;
            }
            pages.push(page);
        }
    }

    if pages.is_empty() {
        pages.push(PdfPage::default());
    }

    Ok(PdfDocument {
        title,
        author,
        subject: String::new(),
        pages,
        bookmarks: Vec::new(),
    })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn extract_info_field(raw: &str, key: &str) -> Option<String> {
    let idx = raw.find(key)?;
    let rest = &raw[idx + key.len()..];
    let open = rest.find('(')?;
    let after = &rest[open + 1..];
    let close = after.find(')')?;
    let val = after[..close]
        .replace("\\(", "(")
        .replace("\\)", ")")
        .replace("\\\\", "\\");
    if val.trim().is_empty() {
        None
    } else {
        Some(val)
    }
}

fn extract_text_from_content_stream(stream_str: &str) -> String {
    let mut out = String::new();
    let bytes = stream_str.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            i += 1;
            let mut literal = String::new();
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                let b = bytes[i];
                if b == b'\\' && i + 1 < bytes.len() {
                    let next = bytes[i + 1];
                    match next {
                        b'n' => literal.push('\n'),
                        b'r' => literal.push('\r'),
                        b't' => literal.push('\t'),
                        b'(' => literal.push('('),
                        b')' => literal.push(')'),
                        b'\\' => literal.push('\\'),
                        _ => literal.push(next as char),
                    }
                    i += 2;
                    continue;
                }
                if b == b'(' {
                    depth += 1;
                    literal.push('(');
                } else if b == b')' {
                    depth -= 1;
                    if depth > 0 {
                        literal.push(')');
                    }
                } else if (0x20..=0x7E).contains(&b) {
                    literal.push(b as char);
                }
                i += 1;
            }
            if !literal.trim().is_empty() {
                if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push_str(&literal);
            }
            continue;
        }
        if i + 2 <= bytes.len() && (&bytes[i..i + 2] == b"ET" || &bytes[i..i + 2] == b"T*") {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
        }
        i += 1;
    }
    out.trim().to_string()
}
