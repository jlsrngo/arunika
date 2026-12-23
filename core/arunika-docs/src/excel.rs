use crate::util::{extract_attr, find_tag_blocks, find_tag_blocks_with_open, json_escape, xml_unescape};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use zip::ZipArchive;

pub fn parse_cell_ref(cell_ref: &str) -> Option<(usize, usize)> {
    let mut col: usize = 0;
    let mut row_str = String::new();
    for ch in cell_ref.chars() {
        if ch.is_ascii_alphabetic() {
            col = col * 26 + ((ch.to_ascii_uppercase() as u8 - b'A') as usize + 1);
        } else if ch.is_ascii_digit() {
            row_str.push(ch);
        }
    }
    if col == 0 || row_str.is_empty() {
        return None;
    }
    let row = row_str.parse::<usize>().ok()?;
    if row == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

pub fn encode_col(mut col: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

pub fn encode_cell_ref(row: usize, col: usize) -> String {
    format!("{}{}", encode_col(col), row + 1)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            fields.push(cur.clone());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

pub fn build_csv_excel_map(file_path: &str, content: &str) -> String {
    let mut min_row = usize::MAX;
    let mut max_row = 0usize;
    let mut min_col = usize::MAX;
    let mut max_col = 0usize;
    let mut has_cells = false;
    let mut cells_json = Vec::new();

    for (r, line) in content.lines().enumerate() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() {
            continue;
        }
        for (c, val) in parse_csv_line(trimmed).into_iter().enumerate() {
            let v = val.trim();
            if v.is_empty() {
                continue;
            }
            has_cells = true;
            if r < min_row {
                min_row = r;
            }
            if r > max_row {
                max_row = r;
            }
            if c < min_col {
                min_col = c;
            }
            if c > max_col {
                max_col = c;
            }
            let cell_ref = encode_cell_ref(r, c);
            let (val_json, text_json, effective_type) = if let Ok(num) = v.parse::<f64>() {
                (v.to_string(), json_escape(&num.to_string()), "n")
            } else {
                let esc = json_escape(v);
                (esc.clone(), esc, "s")
            };
            cells_json.push(format!(
                "{{\"ref\":{},\"value\":{},\"text\":{},\"type\":{},\"formula\":null}}",
                json_escape(&cell_ref),
                val_json,
                text_json,
                json_escape(effective_type)
            ));
        }
    }

    let (range_json, row_count, col_count) = if has_cells {
        let r_str = format!(
            "{}:{}",
            encode_cell_ref(min_row, min_col),
            encode_cell_ref(max_row, max_col)
        );
        (
            json_escape(&r_str),
            max_row - min_row + 1,
            max_col - min_col + 1,
        )
    } else {
        ("null".to_string(), 0, 0)
    };

    format!(
        "{{\"format\":\"excel\",\"filePath\":{},\"sheets\":[{{\"name\":\"Sheet1\",\"range\":{},\"rowCount\":{},\"colCount\":{},\"cells\":[{}],\"merges\":[]}}]}}",
        json_escape(file_path),
        range_json,
        row_count,
        col_count,
        cells_json.join(",")
    )
}

pub fn build_excel_map(file_path: &str) -> Result<String, String> {
    if file_path.to_ascii_lowercase().ends_with(".csv") {
        let text = fs::read_to_string(file_path).map_err(|e| e.to_string())?;
        return Ok(build_csv_excel_map(file_path, &text));
    }

    let mut file = File::open(file_path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    build_excel_map_from_bytes(file_path, &bytes)
}

fn is_builtin_date_numfmt(id: u32) -> bool {
    matches!(id, 14..=17 | 22 | 27..=36 | 45..=47 | 50..=58)
}

fn is_date_format_code(code: &str) -> bool {
    let mut cleaned = String::with_capacity(code.len());
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    let mut in_quotes = false;
    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                in_quotes = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_quotes = true;
            i += 1;
            continue;
        }
        if ch == '\\' {
            i += 2;
            continue;
        }
        if ch == '[' {
            while i < chars.len() && chars[i] != ']' {
                i += 1;
            }
            i += 1;
            continue;
        }
        cleaned.push(ch.to_ascii_lowercase());
        i += 1;
    }
    cleaned.contains('y') || cleaned.contains('d') || (cleaned.contains('m') && (cleaned.contains('/') || cleaned.contains('-')))
}

fn parse_date_style_indices(styles_xml: &str) -> Vec<bool> {
    let mut custom_fmts: HashMap<u32, String> = HashMap::new();
    for (open_tag, _) in find_tag_blocks_with_open(styles_xml, "<numFmt", "</numFmt>") {
        if let (Some(id_str), Some(code)) = (extract_attr(open_tag, "numFmtId"), extract_attr(open_tag, "formatCode")) {
            if let Ok(id) = id_str.parse::<u32>() {
                custom_fmts.insert(id, xml_unescape(&code));
            }
        }
    }
    let mut date_styles = Vec::new();
    if let Some((_, _, xfs_content)) = find_tag_blocks(styles_xml, "<cellXfs", "</cellXfs>").first() {
        for (open_tag, _) in find_tag_blocks_with_open(xfs_content, "<xf", "</xf>") {
            let fmt_id = extract_attr(open_tag, "numFmtId")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            let is_date = is_builtin_date_numfmt(fmt_id)
                || custom_fmts
                    .get(&fmt_id)
                    .map(|c| is_date_format_code(c))
                    .unwrap_or(false);
            date_styles.push(is_date);
        }
    }
    date_styles
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

pub fn excel_serial_to_iso_date(serial: f64, date_1904: bool) -> Option<String> {
    if !serial.is_finite() || serial < 1.0 || serial > 2_958_465.0 {
        return None;
    }
    let whole = serial.floor() as i64;
    let (y, m, d) = if date_1904 {
        civil_from_days(days_from_civil(1904, 1, 1) + whole)
    } else if whole == 60 {
        (1900, 2, 29)
    } else if whole < 60 {
        civil_from_days(days_from_civil(1899, 12, 31) + whole)
    } else {
        civil_from_days(days_from_civil(1899, 12, 30) + whole)
    };
    Some(format!("{:04}-{:02}-{:02}", y, m, d))
}

pub fn build_excel_map_from_bytes(file_path: &str, bytes: &[u8]) -> Result<String, String> {
    if file_path.to_ascii_lowercase().ends_with(".csv") || !bytes.starts_with(b"PK\x03\x04") {
        let text = String::from_utf8_lossy(bytes);
        return Ok(build_csv_excel_map(file_path, &text));
    }

    let cursor = std::io::Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|e| e.to_string())?;

    let mut shared_strings: Vec<String> = Vec::new();
    if let Ok(mut sst_file) = archive.by_name("xl/sharedStrings.xml") {
        let mut sst_xml = String::new();
        sst_file.read_to_string(&mut sst_xml).map_err(|e| e.to_string())?;
        for (_, _, si_content) in find_tag_blocks(&sst_xml, "<si", "</si>") {
            let mut parts = Vec::new();
            for (_, _, t_content) in find_tag_blocks(si_content, "<t", "</t>") {
                parts.push(xml_unescape(t_content));
            }
            shared_strings.push(parts.join(""));
        }
    }

    let mut rel_targets: HashMap<String, String> = HashMap::new();
    if let Ok(mut rels_file) = archive.by_name("xl/_rels/workbook.xml.rels") {
        let mut rels_xml = String::new();
        rels_file.read_to_string(&mut rels_xml).map_err(|e| e.to_string())?;
        for (open_tag, _) in find_tag_blocks_with_open(&rels_xml, "<Relationship", "</Relationship>") {
            if let (Some(id), Some(target)) = (extract_attr(open_tag, "Id"), extract_attr(open_tag, "Target")) {
                let normalized = if let Some(stripped) = target.strip_prefix("/xl/") {
                    format!("xl/{}", stripped)
                } else if let Some(stripped) = target.strip_prefix('/') {
                    stripped.to_string()
                } else if target.starts_with("xl/") {
                    target
                } else {
                    format!("xl/{}", target)
                };
                rel_targets.insert(id, normalized);
            }
        }
    }

    let mut date_styles: Vec<bool> = Vec::new();
    if let Ok(mut styles_file) = archive.by_name("xl/styles.xml") {
        let mut styles_xml = String::new();
        if styles_file.read_to_string(&mut styles_xml).is_ok() {
            date_styles = parse_date_style_indices(&styles_xml);
        }
    }

    let mut wb_xml = String::new();
    archive
        .by_name("xl/workbook.xml")
        .map_err(|_| "not an .xlsx (no xl/workbook.xml)".to_string())?
        .read_to_string(&mut wb_xml)
        .map_err(|e| e.to_string())?;

    let date_1904 = find_tag_blocks_with_open(&wb_xml, "<workbookPr", "</workbookPr>")
        .first()
        .and_then(|(open_tag, _)| extract_attr(open_tag, "date1904"))
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut sheet_metas: Vec<(String, String)> = Vec::new();
    for (idx, (open_tag, _)) in find_tag_blocks_with_open(&wb_xml, "<sheet", "</sheet>")
        .into_iter()
        .enumerate()
    {
        if open_tag.starts_with("<sheets") {
            continue;
        }
        let name = extract_attr(open_tag, "name").unwrap_or_else(|| format!("Sheet{}", idx + 1));
        let rid = extract_attr(open_tag, "r:id").unwrap_or_default();
        let target = rel_targets
            .get(&rid)
            .cloned()
            .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", sheet_metas.len() + 1));
        sheet_metas.push((name, target));
    }

    let mut sheets_json = Vec::new();
    for (sheet_name, target_path) in sheet_metas {
        let mut ws_xml = String::new();
        if let Ok(mut ws_file) = archive.by_name(&target_path) {
            ws_file.read_to_string(&mut ws_xml).map_err(|e| e.to_string())?;
        } else {
            continue;
        }

        let mut min_row = usize::MAX;
        let mut max_row = 0usize;
        let mut min_col = usize::MAX;
        let mut max_col = 0usize;
        let mut has_cells = false;
        let mut cells_json = Vec::new();

        for (c_open, c_content) in find_tag_blocks_with_open(&ws_xml, "<c", "</c>") {
            let Some(cell_ref) = extract_attr(c_open, "r") else {
                continue;
            };
            let cell_type = extract_attr(c_open, "t");
            let style_idx = extract_attr(c_open, "s").and_then(|s| s.parse::<usize>().ok());
            let formula = find_tag_blocks(c_content, "<f", "</f>")
                .first()
                .map(|(_, _, f)| xml_unescape(f));
            let raw_v = find_tag_blocks(c_content, "<v", "</v>")
                .first()
                .map(|(_, _, v)| xml_unescape(v));
            let inline_t = find_tag_blocks(c_content, "<is", "</is>")
                .first()
                .and_then(|(_, _, is_c)| {
                    find_tag_blocks(is_c, "<t", "</t>")
                        .first()
                        .map(|(_, _, t)| xml_unescape(t))
                });

            if raw_v.is_none() && inline_t.is_none() && formula.is_none() {
                continue;
            }

            if let Some((r, c)) = parse_cell_ref(&cell_ref) {
                has_cells = true;
                if r < min_row {
                    min_row = r;
                }
                if r > max_row {
                    max_row = r;
                }
                if c < min_col {
                    min_col = c;
                }
                if c > max_col {
                    max_col = c;
                }
            }

            let (val_json, text_json, effective_type) = match cell_type.as_deref() {
                Some("s") => {
                    let idx = raw_v
                        .as_deref()
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(0);
                    let s = shared_strings.get(idx).cloned().unwrap_or_default();
                    let esc = json_escape(&s);
                    (esc.clone(), esc, "s")
                }
                Some("inlineStr") => {
                    let s = inline_t.or(raw_v).unwrap_or_default();
                    let esc = json_escape(&s);
                    (esc.clone(), esc, "s")
                }
                Some("str") => {
                    let s = raw_v.unwrap_or_default();
                    let esc = json_escape(&s);
                    (esc.clone(), esc, "s")
                }
                Some("b") => {
                    let b = raw_v.as_deref() == Some("1") || raw_v.as_deref() == Some("true");
                    (
                        if b { "true".to_string() } else { "false".to_string() },
                        if b { "\"TRUE\"".to_string() } else { "\"FALSE\"".to_string() },
                        "b",
                    )
                }
                _ => {
                    if let Some(v) = raw_v {
                        if let Ok(num) = v.parse::<f64>() {
                            let is_date = style_idx
                                .and_then(|i| date_styles.get(i))
                                .copied()
                                .unwrap_or(false);
                            if is_date {
                                if let Some(iso) = excel_serial_to_iso_date(num, date_1904) {
                                    (v.clone(), json_escape(&iso), "d")
                                } else {
                                    (v.clone(), json_escape(&num.to_string()), "n")
                                }
                            } else {
                                (v.clone(), json_escape(&num.to_string()), "n")
                            }
                        } else {
                            let esc = json_escape(&v);
                            (esc.clone(), esc, "s")
                        }
                    } else {
                        ("null".to_string(), "null".to_string(), "n")
                    }
                }
            };

            let formula_json = match formula {
                Some(f) => json_escape(&f),
                None => "null".to_string(),
            };

            cells_json.push(format!(
                "{{\"ref\":{},\"value\":{},\"text\":{},\"type\":{},\"formula\":{}}}",
                json_escape(&cell_ref),
                val_json,
                text_json,
                json_escape(effective_type),
                formula_json
            ));
        }

        let (range_json, row_count, col_count) = if has_cells {
            let r_str = format!(
                "{}:{}",
                encode_cell_ref(min_row, min_col),
                encode_cell_ref(max_row, max_col)
            );
            (
                json_escape(&r_str),
                max_row - min_row + 1,
                max_col - min_col + 1,
            )
        } else {
            ("null".to_string(), 0, 0)
        };

        let mut merges_json = Vec::new();
        for (m_open, _) in find_tag_blocks_with_open(&ws_xml, "<mergeCell", "</mergeCell>") {
            if m_open.starts_with("<mergeCells") {
                continue;
            }
            if let Some(m_ref) = extract_attr(m_open, "ref") {
                if let Some((anchor, end)) = m_ref.split_once(':') {
                    merges_json.push(format!(
                        "{{\"anchor\":{},\"end\":{}}}",
                        json_escape(anchor),
                        json_escape(end)
                    ));
                }
            }
        }

        sheets_json.push(format!(
            "{{\"name\":{},\"range\":{},\"rowCount\":{},\"colCount\":{},\"cells\":[{}],\"merges\":[{}]}}",
            json_escape(&sheet_name),
            range_json,
            row_count,
            col_count,
            cells_json.join(","),
            merges_json.join(",")
        ));
    }

    Ok(format!(
        "{{\"format\":\"excel\",\"filePath\":{},\"sheets\":[{}]}}",
        json_escape(file_path),
        sheets_json.join(",")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::FileOptions;

    #[test]
    fn converts_excel_serial_dates_accurately() {
        assert_eq!(excel_serial_to_iso_date(46375.0, false).as_deref(), Some("2026-12-19"));
        assert_eq!(excel_serial_to_iso_date(46379.0, false).as_deref(), Some("2026-12-23"));
        assert_eq!(excel_serial_to_iso_date(46385.0, false).as_deref(), Some("2026-12-29"));
        assert_eq!(excel_serial_to_iso_date(1.0, false).as_deref(), Some("1900-01-01"));
        assert_eq!(excel_serial_to_iso_date(60.0, false).as_deref(), Some("1900-02-29"));
        assert_eq!(excel_serial_to_iso_date(61.0, false).as_deref(), Some("1900-03-01"));
    }

    #[test]
    fn formats_date_styled_xlsx_cells_as_iso_text() {
        let mut buf = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = FileOptions::default();
            zip.start_file("xl/workbook.xml", opts).unwrap();
            zip.write_all(br#"<workbook><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#).unwrap();
            zip.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
            zip.write_all(br#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#).unwrap();
            zip.start_file("xl/styles.xml", opts).unwrap();
            zip.write_all(br#"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="dd-mmm-yy"/></numFmts><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="164"/></cellXfs></styleSheet>"#).unwrap();
            zip.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
            zip.write_all(br#"<worksheet><sheetData><row r="1"><c r="X1" s="1"><v>46379</v></c><c r="AD1" s="2"><v>46385</v></c><c r="X2" s="0"><v>150000</v></c></row></sheetData></worksheet>"#).unwrap();
            zip.finish().unwrap();
        }
        let map = build_excel_map_from_bytes("rekap.xlsx", &buf).unwrap();
        assert!(map.contains(r#""ref":"X1","value":46379,"text":"2026-12-23","type":"d""#), "{map}");
        assert!(map.contains(r#""ref":"AD1","value":46385,"text":"2026-12-29","type":"d""#), "{map}");
        assert!(map.contains(r#""ref":"X2","value":150000,"text":"150000","type":"n""#), "{map}");
    }
}
