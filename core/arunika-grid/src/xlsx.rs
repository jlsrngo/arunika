use crate::addr::CellRef;
use crate::model::GridModel;
use crate::style::{BorderStyle, CellStyle, TextAlign};
use crate::value::GridValue;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write};
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipWriter};

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

struct CompiledStyles {
    styles_xml: String,
    cell_xf: BTreeMap<CellRef, usize>,
}

fn compile_styles(model: &GridModel) -> CompiledStyles {
    let mut num_fmts: Vec<(u32, String)> = Vec::new();
    let mut num_fmt_map: BTreeMap<String, u32> = BTreeMap::new();

    let mut fonts: Vec<(bool, bool, Option<String>)> = vec![(false, false, None)];
    let mut font_map: BTreeMap<(bool, bool, Option<String>), usize> = BTreeMap::new();
    font_map.insert((false, false, None), 0);

    let mut fills: Vec<Option<String>> = vec![None, Some("__gray125__".to_string())];
    let mut fill_map: BTreeMap<String, usize> = BTreeMap::new();

    let mut borders: Vec<Option<(BorderStyle, Option<String>)>> = vec![None];
    let mut border_map: BTreeMap<(BorderStyle, Option<String>), usize> = BTreeMap::new();

    let mut xfs: Vec<(u32, usize, usize, usize, Option<TextAlign>)> = vec![(0, 0, 0, 0, None)];
    let mut xf_map: BTreeMap<CellStyle, usize> = BTreeMap::new();
    let mut cell_xf: BTreeMap<CellRef, usize> = BTreeMap::new();

    for (&addr, style) in &model.styles {
        let xf_idx = if let Some(&idx) = xf_map.get(style) {
            idx
        } else {
            let num_fmt_id = if let Some(ref code) = style.num_fmt {
                if let Some(&id) = num_fmt_map.get(code) {
                    id
                } else {
                    let id = 164 + num_fmts.len() as u32;
                    num_fmts.push((id, code.clone()));
                    num_fmt_map.insert(code.clone(), id);
                    id
                }
            } else {
                0
            };

            let f_key = (style.bold, style.italic, style.font_color_hex.clone());
            let font_id = if let Some(&id) = font_map.get(&f_key) {
                id
            } else {
                let id = fonts.len();
                fonts.push(f_key.clone());
                font_map.insert(f_key, id);
                id
            };

            let fill_id = if let Some(ref hex) = style.fill_hex {
                if let Some(&id) = fill_map.get(hex) {
                    id
                } else {
                    let id = fills.len();
                    fills.push(Some(hex.clone()));
                    fill_map.insert(hex.clone(), id);
                    id
                }
            } else {
                0
            };

            let border_id = if let Some(bs) = style.border {
                let b_key = (bs, style.border_color_hex.clone());
                if let Some(&id) = border_map.get(&b_key) {
                    id
                } else {
                    let id = borders.len();
                    borders.push(Some(b_key.clone()));
                    border_map.insert(b_key, id);
                    id
                }
            } else {
                0
            };

            let idx = xfs.len();
            xfs.push((num_fmt_id, font_id, fill_id, border_id, style.align));
            xf_map.insert(style.clone(), idx);
            idx
        };
        cell_xf.insert(addr, xf_idx);
    }

    let num_fmts_xml = if num_fmts.is_empty() {
        String::new()
    } else {
        let mut s = format!("<numFmts count=\"{}\">", num_fmts.len());
        for (id, code) in &num_fmts {
            s.push_str(&format!(
                "<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>",
                xml_escape(code)
            ));
        }
        s.push_str("</numFmts>");
        s
    };

    let mut fonts_xml = format!("<fonts count=\"{}\">", fonts.len());
    for (bold, italic, color) in &fonts {
        fonts_xml.push_str("<font>");
        if *bold {
            fonts_xml.push_str("<b/>");
        }
        if *italic {
            fonts_xml.push_str("<i/>");
        }
        fonts_xml.push_str("<sz val=\"11\"/><name val=\"Calibri\"/>");
        if let Some(hex) = color {
            fonts_xml.push_str(&format!("<color rgb=\"FF{hex}\"/>"));
        }
        fonts_xml.push_str("</font>");
    }
    fonts_xml.push_str("</fonts>");

    let mut fills_xml = format!("<fills count=\"{}\">", fills.len());
    for fill in &fills {
        match fill.as_deref() {
            None => fills_xml.push_str("<fill><patternFill patternType=\"none\"/></fill>"),
            Some("__gray125__") => {
                fills_xml.push_str("<fill><patternFill patternType=\"gray125\"/></fill>")
            }
            Some(hex) => fills_xml.push_str(&format!(
                "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{hex}\"/></patternFill></fill>"
            )),
        }
    }
    fills_xml.push_str("</fills>");

    let mut borders_xml = format!("<borders count=\"{}\">", borders.len());
    for border in &borders {
        match border {
            None => borders_xml.push_str("<border><left/><right/><top/><bottom/><diagonal/></border>"),
            Some((bs, color_hex)) => {
                let st = match bs {
                    BorderStyle::Thin => "thin",
                    BorderStyle::Medium => "medium",
                };
                let color_el = match color_hex {
                    Some(hex) => format!("<color rgb=\"FF{hex}\"/>"),
                    None => "<color rgb=\"FF000000\"/>".to_string(),
                };
                borders_xml.push_str(&format!(
                    "<border><left style=\"{st}\">{color_el}</left><right style=\"{st}\">{color_el}</right><top style=\"{st}\">{color_el}</top><bottom style=\"{st}\">{color_el}</bottom><diagonal/></border>"
                ));
            }
        }
    }
    borders_xml.push_str("</borders>");

    let mut xfs_xml = format!("<cellXfs count=\"{}\">", xfs.len());
    for (num_fmt_id, font_id, fill_id, border_id, align) in &xfs {
        let apply_num = if *num_fmt_id > 0 { " applyNumberFormat=\"1\"" } else { "" };
        let apply_font = if *font_id > 0 { " applyFont=\"1\"" } else { "" };
        let apply_fill = if *fill_id > 0 { " applyFill=\"1\"" } else { "" };
        let apply_border = if *border_id > 0 { " applyBorder=\"1\"" } else { "" };
        let apply_align = if align.is_some() { " applyAlignment=\"1\"" } else { "" };
        if let Some(al) = align {
            let h = match al {
                TextAlign::Left => "left",
                TextAlign::Center => "center",
                TextAlign::Right => "right",
            };
            xfs_xml.push_str(&format!(
                "<xf numFmtId=\"{num_fmt_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_num}{apply_font}{apply_fill}{apply_border}{apply_align}><alignment horizontal=\"{h}\"/></xf>"
            ));
        } else {
            xfs_xml.push_str(&format!(
                "<xf numFmtId=\"{num_fmt_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_num}{apply_font}{apply_fill}{apply_border}/>"
            ));
        }
    }
    xfs_xml.push_str("</cellXfs>");

    let styles_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
{num_fmts_xml}{fonts_xml}{fills_xml}{borders_xml}\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
{xfs_xml}</styleSheet>"
    );

    CompiledStyles {
        styles_xml,
        cell_xf,
    }
}

fn build_sheet_xml(model: &GridModel, cell_xf: &BTreeMap<CellRef, usize>) -> String {
    let mut coords: BTreeSet<CellRef> = BTreeSet::new();
    for (cell, val) in model.cells.iter() {
        if !val.is_empty() {
            coords.insert(cell);
        }
    }
    for &cell in cell_xf.keys() {
        coords.insert(cell);
    }

    let mut rows_map: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for cell in coords {
        rows_map.entry(cell.row).or_default().push(cell.col);
    }

    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
    );

    if let Some(pane) = model.freeze_panes {
        let mut attrs = String::new();
        if pane.col > 0 {
            attrs.push_str(&format!(" xSplit=\"{}\"", pane.col));
        }
        if pane.row > 0 {
            attrs.push_str(&format!(" ySplit=\"{}\"", pane.row));
        }
        let top_left = pane.a1();
        let active_pane = match (pane.col > 0, pane.row > 0) {
            (true, true) => "bottomRight",
            (false, true) => "bottomLeft",
            (true, false) => "topRight",
            (false, false) => "topLeft",
        };
        xml.push_str(&format!(
            "<sheetViews><sheetView tabSelected=\"1\" workbookViewId=\"0\"><pane{attrs} topLeftCell=\"{top_left}\" activePane=\"{active_pane}\" state=\"frozen\"/></sheetView></sheetViews>"
        ));
    }

    if !model.col_widths.is_empty() {
        xml.push_str("<cols>");
        for (&col_idx, &px) in &model.col_widths {
            let col_num = col_idx + 1;
            let width_chars = (px / 7.5).max(4.0);
            xml.push_str(&format!(
                "<col min=\"{col_num}\" max=\"{col_num}\" width=\"{width_chars:.2}\" customWidth=\"1\"/>"
            ));
        }
        xml.push_str("</cols>");
    }

    xml.push_str("<sheetData>");
    for (r, cols) in rows_map {
        let row_num = r + 1;
        if let Some(&px) = model.row_heights.get(&r) {
            let pt = (px * 0.75).max(12.0);
            xml.push_str(&format!("<row r=\"{row_num}\" ht=\"{pt:.2}\" customHeight=\"1\">"));
        } else {
            xml.push_str(&format!("<row r=\"{row_num}\">"));
        }
        for c in cols {
            let addr = CellRef::new(r, c);
            let a1 = addr.a1();
            let s_attr = cell_xf
                .get(&addr)
                .map(|idx| format!(" s=\"{idx}\""))
                .unwrap_or_default();
            let val = model.get_cell(addr);
            if let Some(formula) = model.formulas.get(&addr) {
                let f_esc = xml_escape(formula);
                match val {
                    GridValue::Number(n) => {
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr}><f>{f_esc}</f><v>{n}</v></c>"
                        ));
                    }
                    GridValue::Bool(b) => {
                        let v = if b { "1" } else { "0" };
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr} t=\"b\"><f>{f_esc}</f><v>{v}</v></c>"
                        ));
                    }
                    _ => {
                        let v_esc = xml_escape(&val.as_display_string());
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr} t=\"str\"><f>{f_esc}</f><v>{v_esc}</v></c>"
                        ));
                    }
                }
            } else {
                match val {
                    GridValue::Empty => {
                        xml.push_str(&format!("<c r=\"{a1}\"{s_attr}/>"));
                    }
                    GridValue::Number(n) => {
                        xml.push_str(&format!("<c r=\"{a1}\"{s_attr}><v>{n}</v></c>"));
                    }
                    GridValue::Bool(b) => {
                        let v = if b { "1" } else { "0" };
                        xml.push_str(&format!("<c r=\"{a1}\"{s_attr} t=\"b\"><v>{v}</v></c>"));
                    }
                    GridValue::Text(t) => {
                        let esc = xml_escape(&t);
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr} t=\"inlineStr\"><is><t>{esc}</t></is></c>"
                        ));
                    }
                }
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData>");

    if !model.merges.is_empty() {
        xml.push_str(&format!("<mergeCells count=\"{}\">", model.merges.len()));
        for m in &model.merges {
            xml.push_str(&format!("<mergeCell ref=\"{}\"/>", m.a1()));
        }
        xml.push_str("</mergeCells>");
    }

    xml.push_str("</worksheet>");
    xml
}

pub fn export_xlsx_bytes(model: &GridModel) -> Result<Vec<u8>, String> {
    export_workbook_xlsx_bytes(&[model])
}

pub fn export_workbook_xlsx_bytes(sheets: &[&GridModel]) -> Result<Vec<u8>, String> {
    if sheets.is_empty() {
        return Err("[CHECK] cannot export empty workbook".to_string());
    }
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = FileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut content_types = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.main+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>",
        );
        for i in 1..=sheets.len() {
            content_types.push_str(&format!(
                "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
            ));
        }
        content_types.push_str("</Types>");

        let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>";

        let mut workbook = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>",
        );
        let mut wb_rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        );

        for (idx, sheet) in sheets.iter().enumerate() {
            let id = idx + 1;
            let sheet_name = xml_escape(&sheet.name);
            workbook.push_str(&format!(
                "<sheet name=\"{sheet_name}\" sheetId=\"{id}\" r:id=\"rId{id}\"/>"
            ));
            wb_rels.push_str(&format!(
                "<Relationship Id=\"rId{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{id}.xml\"/>"
            ));
        }
        let styles_rid = sheets.len() + 1;
        workbook.push_str("</sheets></workbook>");
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{styles_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>"
        ));

        let compiled = compile_styles(sheets[0]);

        zip.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
        zip.write_all(content_types.as_bytes()).map_err(|e| e.to_string())?;
        zip.start_file("_rels/.rels", opts).map_err(|e| e.to_string())?;
        zip.write_all(rels.as_bytes()).map_err(|e| e.to_string())?;
        zip.start_file("xl/workbook.xml", opts).map_err(|e| e.to_string())?;
        zip.write_all(workbook.as_bytes()).map_err(|e| e.to_string())?;
        zip.start_file("xl/_rels/workbook.xml.rels", opts).map_err(|e| e.to_string())?;
        zip.write_all(wb_rels.as_bytes()).map_err(|e| e.to_string())?;
        zip.start_file("xl/styles.xml", opts).map_err(|e| e.to_string())?;
        zip.write_all(compiled.styles_xml.as_bytes()).map_err(|e| e.to_string())?;

        for (idx, sheet) in sheets.iter().enumerate() {
            let id = idx + 1;
            let sheet_xml = if idx == 0 {
                build_sheet_xml(sheet, &compiled.cell_xf)
            } else {
                let empty_xf = BTreeMap::new();
                build_sheet_xml(sheet, &empty_xf)
            };
            zip.start_file(format!("xl/worksheets/sheet{id}.xml"), opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(sheet_xml.as_bytes()).map_err(|e| e.to_string())?;
        }

        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}
