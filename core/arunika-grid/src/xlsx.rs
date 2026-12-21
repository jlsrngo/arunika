use crate::addr::{CellRef, RangeRef};
use crate::engine::GridEngine;
use crate::model::{
    CellComment, ChartType, DataValidation, DataValidationKind, EmbeddedImage, GridChart,
    GridModel, GridTable, PageOrientation, PageSetup, PivotPackage, RawZipPart,
};
use crate::style::{
    BorderStyle, CellStyle, CondFormat, CondFormatRule, CondOperator, TextAlign, ThemeColorRef,
};
use crate::value::GridValue;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_ZIP_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

fn validate_zip_uncompressed_limit(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<(), String> {
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("[CHECK] invalid xlsx entry: {e}"))?;
        let sz = entry.size();
        if sz > MAX_ZIP_ENTRY_BYTES {
            return Err(format!(
                "[CHECK] xlsx entry `{}` exceeds safe size limit ({} bytes)",
                entry.name(),
                MAX_ZIP_ENTRY_BYTES
            ));
        }
        total = total.saturating_add(sz);
        if total > MAX_ZIP_TOTAL_BYTES {
            return Err(format!(
                "[CHECK] xlsx archive exceeds safe uncompressed size limit ({} bytes)",
                MAX_ZIP_TOTAL_BYTES
            ));
        }
    }
    Ok(())
}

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
    cell_xf_per_sheet: Vec<BTreeMap<CellRef, usize>>,
    dxf_ids_per_sheet: Vec<BTreeMap<usize, usize>>,
}

fn format_color_tag(
    tag: &str,
    hex: Option<&str>,
    theme_ref: Option<&ThemeColorRef>,
    default_rgb: Option<&str>,
) -> String {
    if let Some(tr) = theme_ref {
        let tint_attr = tr
            .tint
            .as_deref()
            .map(|t| format!(" tint=\"{}\"", xml_escape(t)))
            .unwrap_or_default();
        return format!("<{tag} theme=\"{}\"{tint_attr}/>", tr.theme);
    }
    if let Some(h) = hex {
        return format!("<{tag} rgb=\"FF{h}\"/>");
    }
    if let Some(def) = default_rgb {
        return format!("<{tag} rgb=\"{def}\"/>");
    }
    String::new()
}

fn compile_styles(sheets: &[&GridModel]) -> CompiledStyles {
    let mut num_fmts: Vec<(u32, String)> = Vec::new();
    let mut num_fmt_map: BTreeMap<String, u32> = BTreeMap::new();

    type FontKey = (
        bool,
        bool,
        bool,
        Option<String>,
        Option<u16>,
        Option<String>,
        Option<ThemeColorRef>,
    );
    let mut fonts: Vec<FontKey> = vec![(false, false, false, None, None, None, None)];
    let mut font_map: BTreeMap<FontKey, usize> = BTreeMap::new();
    font_map.insert((false, false, false, None, None, None, None), 0);

    type FillKey = (Option<String>, Option<ThemeColorRef>);
    let mut fills: Vec<FillKey> = vec![
        (None, None),
        (Some("__gray125__".to_string()), None),
    ];
    let mut fill_map: BTreeMap<FillKey, usize> = BTreeMap::new();

    type BorderKey = (BorderStyle, Option<String>, Option<ThemeColorRef>);
    let mut borders: Vec<Option<BorderKey>> = vec![None];
    let mut border_map: BTreeMap<BorderKey, usize> = BTreeMap::new();

    let mut xfs: Vec<(u32, usize, usize, usize, Option<TextAlign>, bool, u8)> =
        vec![(0, 0, 0, 0, None, false, 0)];
    let mut xf_map: BTreeMap<CellStyle, usize> = BTreeMap::new();
    let mut cell_xf_per_sheet: Vec<BTreeMap<CellRef, usize>> = Vec::with_capacity(sheets.len());

    for model in sheets {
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

                let f_key = (
                    style.bold,
                    style.italic,
                    style.underline,
                    style.font_family.clone(),
                    style.font_size,
                    style.font_color_hex.clone(),
                    style.font_color_theme.clone(),
                );
                let font_id = if let Some(&id) = font_map.get(&f_key) {
                    id
                } else {
                    let id = fonts.len();
                    fonts.push(f_key.clone());
                    font_map.insert(f_key, id);
                    id
                };

                let fill_id = if style.fill_hex.is_some() || style.fill_theme.is_some() {
                    let fl_key = (style.fill_hex.clone(), style.fill_theme.clone());
                    if let Some(&id) = fill_map.get(&fl_key) {
                        id
                    } else {
                        let id = fills.len();
                        fills.push(fl_key.clone());
                        fill_map.insert(fl_key, id);
                        id
                    }
                } else {
                    0
                };

                let border_id = if let Some(bs) = style.border {
                    let b_key = (
                        bs,
                        style.border_color_hex.clone(),
                        style.border_color_theme.clone(),
                    );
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
                xfs.push((
                    num_fmt_id,
                    font_id,
                    fill_id,
                    border_id,
                    style.align,
                    style.wrap_text,
                    style.indent,
                ));
                xf_map.insert(style.clone(), idx);
                idx
            };
            cell_xf.insert(addr, xf_idx);
        }
        cell_xf_per_sheet.push(cell_xf);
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
    for (bold, italic, underline, family, size, color, color_theme) in &fonts {
        fonts_xml.push_str("<font>");
        if *bold {
            fonts_xml.push_str("<b/>");
        }
        if *italic {
            fonts_xml.push_str("<i/>");
        }
        if *underline {
            fonts_xml.push_str("<u/>");
        }
        let sz = size.unwrap_or(11);
        let fam = family.as_deref().unwrap_or("Calibri");
        fonts_xml.push_str(&format!(
            "<sz val=\"{sz}\"/><name val=\"{}\"/>",
            xml_escape(fam)
        ));
        fonts_xml.push_str(&format_color_tag(
            "color",
            color.as_deref(),
            color_theme.as_ref(),
            None,
        ));
        fonts_xml.push_str("</font>");
    }
    fonts_xml.push_str("</fonts>");

    let mut fills_xml = format!("<fills count=\"{}\">", fills.len());
    for (fill_hex, fill_theme) in &fills {
        if fill_hex.as_deref() == Some("__gray125__") {
            fills_xml.push_str("<fill><patternFill patternType=\"gray125\"/></fill>");
        } else if fill_hex.is_none() && fill_theme.is_none() {
            fills_xml.push_str("<fill><patternFill patternType=\"none\"/></fill>");
        } else {
            let fg = format_color_tag(
                "fgColor",
                fill_hex.as_deref(),
                fill_theme.as_ref(),
                None,
            );
            fills_xml.push_str(&format!(
                "<fill><patternFill patternType=\"solid\">{fg}</patternFill></fill>"
            ));
        }
    }
    fills_xml.push_str("</fills>");

    let mut borders_xml = format!("<borders count=\"{}\">", borders.len());
    for border in &borders {
        match border {
            None => borders_xml.push_str("<border><left/><right/><top/><bottom/><diagonal/></border>"),
            Some((bs, color_hex, color_theme)) => {
                let st = match bs {
                    BorderStyle::Thin => "thin",
                    BorderStyle::Medium => "medium",
                    BorderStyle::Double => "double",
                };
                let color_el = format_color_tag(
                    "color",
                    color_hex.as_deref(),
                    color_theme.as_ref(),
                    Some("FF000000"),
                );
                borders_xml.push_str(&format!(
                    "<border><left style=\"{st}\">{color_el}</left><right style=\"{st}\">{color_el}</right><top style=\"{st}\">{color_el}</top><bottom style=\"{st}\">{color_el}</bottom><diagonal/></border>"
                ));
            }
        }
    }
    borders_xml.push_str("</borders>");

    let mut xfs_xml = format!("<cellXfs count=\"{}\">", xfs.len());
    for (num_fmt_id, font_id, fill_id, border_id, align, wrap_text, indent) in &xfs {
        let apply_num = if *num_fmt_id > 0 { " applyNumberFormat=\"1\"" } else { "" };
        let apply_font = if *font_id > 0 { " applyFont=\"1\"" } else { "" };
        let apply_fill = if *fill_id > 0 { " applyFill=\"1\"" } else { "" };
        let apply_border = if *border_id > 0 { " applyBorder=\"1\"" } else { "" };
        let has_align = align.is_some() || *wrap_text || *indent > 0;
        let apply_align = if has_align { " applyAlignment=\"1\"" } else { "" };
        if has_align {
            let mut al_attrs = String::new();
            if let Some(al) = align {
                let h = match al {
                    TextAlign::Left => "left",
                    TextAlign::Center => "center",
                    TextAlign::Right => "right",
                };
                al_attrs.push_str(&format!(" horizontal=\"{h}\""));
            }
            if *wrap_text {
                al_attrs.push_str(" wrapText=\"1\"");
            }
            if *indent > 0 {
                al_attrs.push_str(&format!(" indent=\"{indent}\""));
            }
            xfs_xml.push_str(&format!(
                "<xf numFmtId=\"{num_fmt_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_num}{apply_font}{apply_fill}{apply_border}{apply_align}><alignment{al_attrs}/></xf>"
            ));
        } else {
            xfs_xml.push_str(&format!(
                "<xf numFmtId=\"{num_fmt_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\"{apply_num}{apply_font}{apply_fill}{apply_border}/>"
            ));
        }
    }
    xfs_xml.push_str("</cellXfs>");

    let mut dxfs_xml = String::new();
    let mut dxf_items: Vec<String> = Vec::new();
    let mut dxf_ids_per_sheet: Vec<BTreeMap<usize, usize>> = Vec::with_capacity(sheets.len());
    for model in sheets {
        let mut dxf_ids: BTreeMap<usize, usize> = BTreeMap::new();
        for (cf_idx, cf) in model.cond_formats.iter().enumerate() {
            let dxf_fields = match &cf.rule {
                CondFormatRule::CellIs {
                    fill_hex,
                    font_color_hex,
                    bold,
                    ..
                }
                | CondFormatRule::Expression {
                    fill_hex,
                    font_color_hex,
                    bold,
                    ..
                } => Some((fill_hex, font_color_hex, *bold)),
                _ => None,
            };
            if let Some((fill_hex, font_color_hex, bold)) = dxf_fields {
                let mut dxf = String::from("<dxf>");
                if bold || font_color_hex.is_some() {
                    dxf.push_str("<font>");
                    if bold {
                        dxf.push_str("<b/>");
                    }
                    if let Some(hex) = font_color_hex {
                        dxf.push_str(&format!("<color rgb=\"FF{hex}\"/>"));
                    }
                    dxf.push_str("</font>");
                }
                if let Some(hex) = fill_hex {
                    dxf.push_str(&format!(
                        "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{hex}\"/><bgColor rgb=\"FF{hex}\"/></patternFill></fill>"
                    ));
                }
                dxf.push_str("</dxf>");
                let id = dxf_items.len();
                dxf_items.push(dxf);
                dxf_ids.insert(cf_idx, id);
            }
        }
        dxf_ids_per_sheet.push(dxf_ids);
    }
    if !dxf_items.is_empty() {
        dxfs_xml.push_str(&format!("<dxfs count=\"{}\">", dxf_items.len()));
        for item in &dxf_items {
            dxfs_xml.push_str(item);
        }
        dxfs_xml.push_str("</dxfs>");
    }

    let styles_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
{num_fmts_xml}{fonts_xml}{fills_xml}{borders_xml}\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
{xfs_xml}{dxfs_xml}</styleSheet>"
    );

    CompiledStyles {
        styles_xml,
        cell_xf_per_sheet,
        dxf_ids_per_sheet,
    }
}

fn build_sheet_xml(
    model: &GridModel,
    cell_xf: &BTreeMap<CellRef, usize>,
    dxf_ids: &BTreeMap<usize, usize>,
) -> String {
    let mut coords: BTreeSet<CellRef> = BTreeSet::new();
    for (cell, val) in model.cells.iter() {
        if !val.is_empty() {
            coords.insert(cell);
        }
    }
    for &cell in cell_xf.keys() {
        coords.insert(cell);
    }
    for &cell in model.formulas.keys() {
        coords.insert(cell);
    }
    for &cell in model.data_table_formulas.keys() {
        coords.insert(cell);
    }

    let mut rows_map: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for cell in coords {
        rows_map.entry(cell.row).or_default().push(cell.col);
    }
    for &hr in &model.hidden_rows {
        rows_map.entry(hr).or_default();
    }

    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
    );

    if !model.hyperlinks.is_empty() {
        let has_drawing = !model.charts.is_empty() || !model.embedded_images.is_empty();
        let hl_base = model.tables.len()
            + if has_drawing { 1 } else { 0 }
            + if model.comments.is_empty() { 0 } else { 1 };
        xml.push_str("<hyperlinks>");
        for (hl_idx, cell) in model.hyperlinks.keys().enumerate() {
            let rid = hl_base + hl_idx + 1;
            xml.push_str(&format!(
                "<hyperlink ref=\"{}\" r:id=\"rId{rid}\"/>",
                cell.a1()
            ));
        }
        xml.push_str("</hyperlinks>");
    }

    let has_fit = model
        .page_setup
        .as_ref()
        .is_some_and(|ps| ps.fit_to_width.is_some() || ps.fit_to_height.is_some());
    if has_fit || model.sheet_code_name.is_some() {
        let cn_attr = model
            .sheet_code_name
            .as_deref()
            .map(|cn| format!(" codeName=\"{}\"", xml_escape(cn)))
            .unwrap_or_default();
        if has_fit {
            xml.push_str(&format!(
                "<sheetPr{cn_attr}><pageSetUpPr fitToPage=\"1\"/></sheetPr>"
            ));
        } else {
            xml.push_str(&format!("<sheetPr{cn_attr}/>"));
        }
    }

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

    if !model.col_widths.is_empty() || !model.hidden_cols.is_empty() {
        let mut col_indices: BTreeSet<u32> = model.col_widths.keys().copied().collect();
        col_indices.extend(model.hidden_cols.iter().copied());
        xml.push_str("<cols>");
        for col_idx in col_indices {
            let col_num = col_idx + 1;
            let hidden_attr = if model.hidden_cols.contains(&col_idx) {
                " hidden=\"1\""
            } else {
                ""
            };
            if let Some(&px) = model.col_widths.get(&col_idx) {
                let width_chars = (((px - 5.0) / 7.0).max(1.0) * 100.0 + 0.5).floor() / 100.0;
                xml.push_str(&format!(
                    "<col min=\"{col_num}\" max=\"{col_num}\" width=\"{width_chars:.2}\" customWidth=\"1\"{hidden_attr}/>"
                ));
            } else {
                xml.push_str(&format!(
                    "<col min=\"{col_num}\" max=\"{col_num}\" width=\"9.14\"{hidden_attr}/>"
                ));
            }
        }
        xml.push_str("</cols>");
    }

    xml.push_str("<sheetData>");
    for (r, cols) in rows_map {
        let row_num = r + 1;
        let hidden_attr = if model.hidden_rows.contains(&r) {
            " hidden=\"1\""
        } else {
            ""
        };
        if let Some(&px) = model.row_heights.get(&r) {
            let pt = (px * 0.75).max(12.0);
            xml.push_str(&format!(
                "<row r=\"{row_num}\" ht=\"{pt:.2}\" customHeight=\"1\"{hidden_attr}>"
            ));
        } else {
            xml.push_str(&format!("<row r=\"{row_num}\"{hidden_attr}>"));
        }
        for c in cols {
            let addr = CellRef::new(r, c);
            let a1 = addr.a1();
            let s_attr = cell_xf
                .get(&addr)
                .map(|idx| format!(" s=\"{idx}\""))
                .unwrap_or_default();
            let val = model.get_cell(addr);
            if let Some(dt_tag) = model.data_table_formulas.get(&addr) {
                match val {
                    GridValue::Number(n) => {
                        xml.push_str(&format!("<c r=\"{a1}\"{s_attr}>{dt_tag}<v>{n}</v></c>"));
                    }
                    GridValue::Bool(b) => {
                        let v = if b { "1" } else { "0" };
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr} t=\"b\">{dt_tag}<v>{v}</v></c>"
                        ));
                    }
                    GridValue::Empty => {
                        xml.push_str(&format!("<c r=\"{a1}\"{s_attr}>{dt_tag}<v></v></c>"));
                    }
                    _ => {
                        let v_esc = xml_escape(&val.as_display_string());
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr} t=\"str\">{dt_tag}<v>{v_esc}</v></c>"
                        ));
                    }
                }
            } else if let Some(formula) = model.formulas.get(&addr) {
                let f_esc = xml_escape(formula);
                let f_tag = if let Some(arr_ref) = model.array_formulas.get(&addr) {
                    format!("<f t=\"array\" ref=\"{}\">{f_esc}</f>", arr_ref.a1())
                } else {
                    format!("<f>{f_esc}</f>")
                };
                match val {
                    GridValue::Number(n) => {
                        xml.push_str(&format!("<c r=\"{a1}\"{s_attr}>{f_tag}<v>{n}</v></c>"));
                    }
                    GridValue::Bool(b) => {
                        let v = if b { "1" } else { "0" };
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr} t=\"b\">{f_tag}<v>{v}</v></c>"
                        ));
                    }
                    GridValue::Empty => {
                        xml.push_str(&format!("<c r=\"{a1}\"{s_attr}>{f_tag}<v></v></c>"));
                    }
                    _ => {
                        let v_esc = xml_escape(&val.as_display_string());
                        xml.push_str(&format!(
                            "<c r=\"{a1}\"{s_attr} t=\"str\">{f_tag}<v>{v_esc}</v></c>"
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
                        if let Some(runs_xml) = model.rich_text.get(&addr) {
                            xml.push_str(&format!(
                                "<c r=\"{a1}\"{s_attr} t=\"inlineStr\"><is>{runs_xml}</is></c>"
                            ));
                        } else {
                            let esc = xml_escape(&t);
                            xml.push_str(&format!(
                                "<c r=\"{a1}\"{s_attr} t=\"inlineStr\"><is><t>{esc}</t></is></c>"
                            ));
                        }
                    }
                }
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData>");

    if let Some(prot) = &model.sheet_protection_xml {
        xml.push_str(prot);
    }

    if let Some(af) = model.auto_filter {
        xml.push_str(&format!("<autoFilter ref=\"{}\"/>", af.a1()));
    }

    if !model.merges.is_empty() {
        xml.push_str(&format!("<mergeCells count=\"{}\">", model.merges.len()));
        for m in &model.merges {
            xml.push_str(&format!("<mergeCell ref=\"{}\"/>", m.a1()));
        }
        xml.push_str("</mergeCells>");
    }

    let mut cf_groups: Vec<(RangeRef, Vec<(usize, &CondFormatRule)>)> = Vec::new();
    for (cf_idx, cf) in model.cond_formats.iter().enumerate() {
        if let Some((_, rules)) = cf_groups.iter_mut().find(|(r, _)| *r == cf.range) {
            rules.push((cf_idx, &cf.rule));
        } else {
            cf_groups.push((cf.range, vec![(cf_idx, &cf.rule)]));
        }
    }
    let mut priority = 1usize;
    for (range, rules) in cf_groups {
        xml.push_str(&format!("<conditionalFormatting sqref=\"{}\">", range.a1()));
        for (cf_idx, rule) in rules {
            match rule {
                CondFormatRule::CellIs {
                    operator, formula, ..
                } => {
                    let op_str = match operator {
                        CondOperator::Gt => "greaterThan",
                        CondOperator::Lt => "lessThan",
                        CondOperator::Ge => "greaterThanOrEqual",
                        CondOperator::Le => "lessThanOrEqual",
                        CondOperator::Eq => "equal",
                        CondOperator::Ne => "notEqual",
                    };
                    let dxf_id = dxf_ids.get(&cf_idx).copied().unwrap_or(0);
                    let f_esc = xml_escape(formula);
                    xml.push_str(&format!(
                        "<cfRule type=\"cellIs\" dxfId=\"{dxf_id}\" priority=\"{priority}\" operator=\"{op_str}\"><formula>{f_esc}</formula></cfRule>"
                    ));
                }
                CondFormatRule::Expression { formula, .. } => {
                    let dxf_id = dxf_ids.get(&cf_idx).copied().unwrap_or(0);
                    let f_esc = xml_escape(formula);
                    xml.push_str(&format!(
                        "<cfRule type=\"expression\" dxfId=\"{dxf_id}\" priority=\"{priority}\"><formula>{f_esc}</formula></cfRule>"
                    ));
                }
                CondFormatRule::DataBar { color_hex } => {
                    xml.push_str(&format!(
                        "<cfRule type=\"dataBar\" priority=\"{priority}\"><dataBar><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF{color_hex}\"/></dataBar></cfRule>"
                    ));
                }
                CondFormatRule::ColorScale {
                    min_hex,
                    mid_hex,
                    max_hex,
                } => {
                    xml.push_str(&format!(
                        "<cfRule type=\"colorScale\" priority=\"{priority}\"><colorScale><cfvo type=\"min\"/>"
                    ));
                    if mid_hex.is_some() {
                        xml.push_str("<cfvo type=\"percentile\" val=\"50\"/>");
                    }
                    xml.push_str(&format!(
                        "<cfvo type=\"max\"/><color rgb=\"FF{min_hex}\"/>"
                    ));
                    if let Some(mid) = mid_hex {
                        xml.push_str(&format!("<color rgb=\"FF{mid}\"/>"));
                    }
                    xml.push_str(&format!(
                        "<color rgb=\"FF{max_hex}\"/></colorScale></cfRule>"
                    ));
                }
            }
            priority += 1;
        }
        xml.push_str("</conditionalFormatting>");
    }

    if !model.validations.is_empty() {
        xml.push_str(&format!(
            "<dataValidations count=\"{}\">",
            model.validations.len()
        ));
        for dv in &model.validations {
            let sqref = dv.range.a1();
            let f1 = xml_escape(&dv.formula1);
            match dv.kind {
                DataValidationKind::List => {
                    xml.push_str(&format!(
                        "<dataValidation type=\"list\" allowBlank=\"1\" sqref=\"{sqref}\"><formula1>{f1}</formula1></dataValidation>"
                    ));
                }
                DataValidationKind::Whole | DataValidationKind::Decimal => {
                    let t = if matches!(dv.kind, DataValidationKind::Whole) {
                        "whole"
                    } else {
                        "decimal"
                    };
                    if let Some(f2_raw) = &dv.formula2 {
                        let f2 = xml_escape(f2_raw);
                        xml.push_str(&format!(
                            "<dataValidation type=\"{t}\" operator=\"between\" allowBlank=\"1\" sqref=\"{sqref}\"><formula1>{f1}</formula1><formula2>{f2}</formula2></dataValidation>"
                        ));
                    } else {
                        xml.push_str(&format!(
                            "<dataValidation type=\"{t}\" operator=\"greaterThanOrEqual\" allowBlank=\"1\" sqref=\"{sqref}\"><formula1>{f1}</formula1></dataValidation>"
                        ));
                    }
                }
            }
        }
        xml.push_str("</dataValidations>");
    }

    if !model.hyperlinks.is_empty() {
        let has_drawing = !model.charts.is_empty() || !model.embedded_images.is_empty();
        let hl_base = model.tables.len()
            + if has_drawing { 1 } else { 0 }
            + if model.comments.is_empty() { 0 } else { 1 };
        xml.push_str("<hyperlinks>");
        for (hl_idx, cell) in model.hyperlinks.keys().enumerate() {
            let rid = hl_base + hl_idx + 1;
            xml.push_str(&format!(
                "<hyperlink ref=\"{}\" r:id=\"rId{rid}\"/>",
                cell.a1()
            ));
        }
        xml.push_str("</hyperlinks>");
    }

    if let Some(ps) = &model.page_setup {
        let orient = match ps.orientation {
            PageOrientation::Portrait => "portrait",
            PageOrientation::Landscape => "landscape",
        };
        let paper = ps.paper_size.unwrap_or(9);
        let fw = ps
            .fit_to_width
            .map(|v| format!(" fitToWidth=\"{v}\""))
            .unwrap_or_default();
        let fh = ps
            .fit_to_height
            .map(|v| format!(" fitToHeight=\"{v}\""))
            .unwrap_or_default();
        xml.push_str(&format!(
            "<pageSetup paperSize=\"{paper}\" orientation=\"{orient}\"{fw}{fh}/>"
        ));
    }

    if !model.charts.is_empty() || !model.embedded_images.is_empty() {
        let drawing_rid = model.tables.len() + 1;
        xml.push_str(&format!("<drawing r:id=\"rId{drawing_rid}\"/>"));
    }

    if !model.tables.is_empty() {
        xml.push_str(&format!("<tableParts count=\"{}\">", model.tables.len()));
        for idx in 0..model.tables.len() {
            let rid = idx + 1;
            xml.push_str(&format!("<tablePart r:id=\"rId{rid}\"/>"));
        }
        xml.push_str("</tableParts>");
    }

    xml.push_str("</worksheet>");
    xml
}

fn build_chart_xml(sheet_name: &str, chart: &GridChart) -> String {
    let title_esc = xml_escape(&chart.title);
    let safe_sheet = sheet_name.replace('\'', "''");
    let cat_ref = format!("'{safe_sheet}'!{}", chart.categories_range.a1());
    let val_ref = format!("'{safe_sheet}'!{}", chart.values_range.a1());

    let plot_body = match chart.chart_type {
        ChartType::Column | ChartType::Bar => {
            let dir = if matches!(chart.chart_type, ChartType::Bar) {
                "bar"
            } else {
                "col"
            };
            format!(
                "<c:barChart><c:barDir val=\"{dir}\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>\
<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
<c:cat><c:strRef><c:f>{cat_ref}</c:f></c:strRef></c:cat>\
<c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser>\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"1\"/></c:valAx>"
            )
        }
        ChartType::Line => format!(
            "<c:lineChart><c:grouping val=\"standard\"/><c:varyColors val=\"0\"/>\
<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
<c:cat><c:strRef><c:f>{cat_ref}</c:f></c:strRef></c:cat>\
<c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser>\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:lineChart>\
<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"2\"/></c:catAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"1\"/></c:valAx>"
        ),
        ChartType::Pie => format!(
            "<c:pieChart><c:varyColors val=\"1\"/>\
<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
<c:cat><c:strRef><c:f>{cat_ref}</c:f></c:strRef></c:cat>\
<c:val><c:numRef><c:f>{val_ref}</c:f></c:numRef></c:val></c:ser></c:pieChart>"
        ),
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
<c:chart>\
<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{title_esc}</a:t></a:r></a:p></c:rich></c:tx></c:title>\
<c:plotArea><c:layout/>{plot_body}</c:plotArea>\
<c:legend><c:legendPos val=\"b\"/></c:legend>\
</c:chart></c:chartSpace>"
    )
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

        let vba_bin = sheets.iter().find_map(|s| s.vba_project_bin.as_deref());
        let wb_main_ct = if vba_bin.is_some() {
            "application/vnd.ms-excel.sheet.macroEnabled.main+xml"
        } else {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"
        };
        let mut content_types = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"{wb_main_ct}\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>"
        );
        for i in 1..=sheets.len() {
            content_types.push_str(&format!(
                "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
            ));
        }
        let total_tables: usize = sheets.iter().map(|s| s.tables.len()).sum();
        for t_id in 1..=total_tables {
            content_types.push_str(&format!(
                "<Override PartName=\"/xl/tables/table{t_id}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml\"/>"
            ));
        }
        let total_drawings = sheets
            .iter()
            .filter(|s| !s.charts.is_empty() || !s.embedded_images.is_empty())
            .count();
        for d_id in 1..=total_drawings {
            content_types.push_str(&format!(
                "<Override PartName=\"/xl/drawings/drawing{d_id}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>"
            ));
        }
        let mut media_exts: BTreeSet<String> = BTreeSet::new();
        for sheet in sheets {
            for img in &sheet.embedded_images {
                let ext = img.media_ext.to_ascii_lowercase();
                if !ext.is_empty() && ext != "xml" && ext != "rels" {
                    media_exts.insert(ext);
                }
            }
        }
        for ext in media_exts {
            let mime = match ext.as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "bmp" => "image/bmp",
                "webp" => "image/webp",
                "svg" => "image/svg+xml",
                _ => "application/octet-stream",
            };
            content_types.push_str(&format!(
                "<Default Extension=\"{ext}\" ContentType=\"{mime}\"/>"
            ));
        }
        let total_charts: usize = sheets.iter().map(|s| s.charts.len()).sum();
        for c_id in 1..=total_charts {
            content_types.push_str(&format!(
                "<Override PartName=\"/xl/charts/chart{c_id}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
            ));
        }
        let total_comment_sheets = sheets.iter().filter(|s| !s.comments.is_empty()).count();
        for cm_id in 1..=total_comment_sheets {
            content_types.push_str(&format!(
                "<Override PartName=\"/xl/comments{cm_id}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>"
            ));
        }
        let theme_xml = sheets.iter().find_map(|s| s.theme_xml.as_deref());
        if theme_xml.is_some() {
            content_types.push_str(
                "<Override PartName=\"/xl/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>",
            );
        }
        if vba_bin.is_some() {
            content_types.push_str(
                "<Override PartName=\"/xl/vbaProject.bin\" ContentType=\"application/vnd.ms-office.vbaProject\"/>",
            );
        }
        let pivot_pkg = sheets.iter().find_map(|s| s.pivot_package.as_ref());
        if let Some(pkg) = pivot_pkg {
            for part in &pkg.parts {
                if part.path.ends_with(".rels") {
                    continue;
                }
                let ct = if part.path.starts_with("xl/pivotTables/") {
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml"
                } else if part.path.contains("pivotCacheDefinition") {
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml"
                } else if part.path.contains("pivotCacheRecords") {
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml"
                } else {
                    continue;
                };
                content_types.push_str(&format!(
                    "<Override PartName=\"/{}\" ContentType=\"{ct}\"/>",
                    xml_escape(&part.path)
                ));
            }
        }
        content_types.push_str("</Types>");

        let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>";

        let wb_code_name = sheets
            .iter()
            .find_map(|s| s.workbook_code_name.as_deref());
        let mut workbook = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
        );
        if let Some(cn) = wb_code_name {
            workbook.push_str(&format!("<workbookPr codeName=\"{}\"/>", xml_escape(cn)));
        }
        workbook.push_str("<sheets>");
        let mut wb_rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        );

        for (idx, sheet) in sheets.iter().enumerate() {
            let id = idx + 1;
            let sheet_name = xml_escape(&sheet.name);
            let state_attr = if sheet.hidden { " state=\"hidden\"" } else { "" };
            workbook.push_str(&format!(
                "<sheet name=\"{sheet_name}\" sheetId=\"{id}\"{state_attr} r:id=\"rId{id}\"/>"
            ));
            wb_rels.push_str(&format!(
                "<Relationship Id=\"rId{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{id}.xml\"/>"
            ));
        }
        let styles_rid = sheets.len() + 1;
        workbook.push_str("</sheets>");
        let mut defined_names_xml = String::new();
        for (idx, sheet) in sheets.iter().enumerate() {
            let safe_sheet = xml_escape(&sheet.name.replace('\'', "''"));
            for (name, range) in &sheet.named_ranges {
                let n_esc = xml_escape(name);
                let ref_str = format!("'{safe_sheet}'!{}", range.a1());
                defined_names_xml.push_str(&format!(
                    "<definedName name=\"{n_esc}\">{ref_str}</definedName>"
                ));
            }
            if let Some(pa) = &sheet.print_area {
                defined_names_xml.push_str(&format!(
                    "<definedName name=\"_xlnm.Print_Area\" localSheetId=\"{idx}\">{}</definedName>",
                    xml_escape(pa)
                ));
            }
            if let Some(pt) = &sheet.print_titles {
                defined_names_xml.push_str(&format!(
                    "<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{idx}\">{}</definedName>",
                    xml_escape(pt)
                ));
            }
        }
        if !defined_names_xml.is_empty() {
            workbook.push_str(&format!("<definedNames>{defined_names_xml}</definedNames>"));
        }
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{styles_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>"
        ));
        let mut next_wb_rid = styles_rid + 1;
        if theme_xml.is_some() {
            let theme_rid = next_wb_rid;
            next_wb_rid += 1;
            wb_rels.push_str(&format!(
                "<Relationship Id=\"rId{theme_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>"
            ));
        }
        if vba_bin.is_some() {
            let vba_rid = next_wb_rid;
            next_wb_rid += 1;
            wb_rels.push_str(&format!(
                "<Relationship Id=\"rId{vba_rid}\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/>"
            ));
        }
        if let Some(pkg) = pivot_pkg {
            let mut caches_xml = pkg.workbook_pivot_caches_xml.clone();
            let mut rid_map: Vec<(String, String)> = Vec::new();
            for (old_rid, target) in &pkg.workbook_rels {
                let new_rid = format!("rId{next_wb_rid}");
                next_wb_rid += 1;
                wb_rels.push_str(&format!(
                    "<Relationship Id=\"{new_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition\" Target=\"{}\"/>",
                    xml_escape(target)
                ));
                rid_map.push((old_rid.clone(), new_rid));
            }
            if let Some(ref mut cx) = caches_xml {
                let mut tmp = cx.clone();
                for (i, (old_rid, _)) in rid_map.iter().enumerate() {
                    tmp = tmp.replace(
                        &format!("r:id=\"{old_rid}\""),
                        &format!("r:id=\"__ARUNIKA_PVT_RID_{i}__\""),
                    );
                }
                for (i, (_, new_rid)) in rid_map.iter().enumerate() {
                    tmp = tmp.replace(
                        &format!("r:id=\"__ARUNIKA_PVT_RID_{i}__\""),
                        &format!("r:id=\"{new_rid}\""),
                    );
                }
                workbook.push_str(&tmp);
            }
        }
        workbook.push_str("</workbook>");
        wb_rels.push_str("</Relationships>");

        let compiled = compile_styles(sheets);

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
        if let Some(txml) = theme_xml {
            zip.start_file("xl/theme/theme1.xml", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(txml.as_bytes()).map_err(|e| e.to_string())?;
        }
        if let Some(vba) = vba_bin {
            zip.start_file("xl/vbaProject.bin", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(vba).map_err(|e| e.to_string())?;
        }
        if let Some(pkg) = pivot_pkg {
            for part in &pkg.parts {
                zip.start_file(&part.path, opts)
                    .map_err(|e| e.to_string())?;
                zip.write_all(&part.bytes).map_err(|e| e.to_string())?;
            }
        }

        let mut next_table_id = 1usize;
        let mut next_drawing_id = 1usize;
        let mut next_chart_id = 1usize;
        let mut next_comment_id = 1usize;
        let mut next_media_id = 1usize;
        for (idx, sheet) in sheets.iter().enumerate() {
            let id = idx + 1;
            let sheet_xml = build_sheet_xml(
                sheet,
                &compiled.cell_xf_per_sheet[idx],
                &compiled.dxf_ids_per_sheet[idx],
            );
            zip.start_file(format!("xl/worksheets/sheet{id}.xml"), opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(sheet_xml.as_bytes()).map_err(|e| e.to_string())?;

            let sheet_pivots = pivot_pkg
                .and_then(|pkg| pkg.sheet_rels.get(&idx))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let has_drawing = !sheet.charts.is_empty() || !sheet.embedded_images.is_empty();
            if !sheet.tables.is_empty()
                || has_drawing
                || !sheet.comments.is_empty()
                || !sheet.hyperlinks.is_empty()
                || !sheet_pivots.is_empty()
            {
                let mut sheet_rels = String::from(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
                );
                for (t_idx, table) in sheet.tables.iter().enumerate() {
                    let tid = next_table_id;
                    next_table_id += 1;
                    let rid = t_idx + 1;
                    sheet_rels.push_str(&format!(
                        "<Relationship Id=\"rId{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/table\" Target=\"../tables/table{tid}.xml\"/>"
                    ));

                    let ref_a1 = table.range.a1();
                    let t_name = xml_escape(&table.name);
                    let style_name = xml_escape(&table.style_name);
                    let totals_attr = if table.totals_row {
                        " totalsRowCount=\"1\""
                    } else {
                        ""
                    };
                    let banded = if table.banded_rows { "1" } else { "0" };
                    let col_count = table.range.width();
                    let mut cols_xml = format!("<tableColumns count=\"{col_count}\">");
                    for c_off in 0..col_count {
                        let col_id = c_off + 1;
                        let header_val = sheet
                            .get_cell(CellRef::new(
                                table.range.start.row,
                                table.range.start.col + c_off,
                            ))
                            .as_display_string();
                        let col_name = if header_val.trim().is_empty() {
                            format!("Column{col_id}")
                        } else {
                            xml_escape(header_val.trim())
                        };
                        cols_xml.push_str(&format!(
                            "<tableColumn id=\"{col_id}\" name=\"{col_name}\"/>"
                        ));
                    }
                    cols_xml.push_str("</tableColumns>");

                    let table_xml = format!(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"{tid}\" name=\"{t_name}\" displayName=\"{t_name}\" ref=\"{ref_a1}\"{totals_attr}>\
<autoFilter ref=\"{ref_a1}\"/>{cols_xml}\
<tableStyleInfo name=\"{style_name}\" showFirstColumn=\"0\" showLastColumn=\"0\" showRowStripes=\"{banded}\" showColumnStripes=\"0\"/>\
</table>"
                    );
                    zip.start_file(format!("xl/tables/table{tid}.xml"), opts)
                        .map_err(|e| e.to_string())?;
                    zip.write_all(table_xml.as_bytes()).map_err(|e| e.to_string())?;
                }

                if has_drawing {
                    let did = next_drawing_id;
                    next_drawing_id += 1;
                    let drawing_rid = sheet.tables.len() + 1;
                    sheet_rels.push_str(&format!(
                        "<Relationship Id=\"rId{drawing_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing{did}.xml\"/>"
                    ));

                    let mut drawing_xml = String::from(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
                    );
                    let mut drawing_rels = String::from(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
                    );

                    for (c_idx, chart) in sheet.charts.iter().enumerate() {
                        let cid = next_chart_id;
                        next_chart_id += 1;
                        let crid = c_idx + 1;
                        drawing_rels.push_str(&format!(
                            "<Relationship Id=\"rId{crid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart{cid}.xml\"/>"
                        ));

                        let fc = chart.anchor_cell.col;
                        let fr = chart.anchor_cell.row;
                        let tc = fc + 8;
                        let tr = fr + 15;
                        drawing_xml.push_str(&format!(
                            "<xdr:twoCellAnchor>\
<xdr:from><xdr:col>{fc}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{fr}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>\
<xdr:to><xdr:col>{tc}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{tr}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>\
<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{cid}\" name=\"Chart {cid}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>\
<xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
<c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"rId{crid}\"/>\
</a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>"
                        ));

                        let chart_xml = build_chart_xml(&sheet.name, chart);
                        zip.start_file(format!("xl/charts/chart{cid}.xml"), opts)
                            .map_err(|e| e.to_string())?;
                        zip.write_all(chart_xml.as_bytes()).map_err(|e| e.to_string())?;
                    }
                    let img_rid_base = sheet.charts.len();
                    for (i_idx, img) in sheet.embedded_images.iter().enumerate() {
                        let mid = next_media_id;
                        next_media_id += 1;
                        let irid = img_rid_base + i_idx + 1;
                        let ext = if img.media_ext.trim().is_empty() {
                            "png"
                        } else {
                            img.media_ext.trim()
                        };
                        drawing_rels.push_str(&format!(
                            "<Relationship Id=\"rId{irid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image{mid}.{ext}\"/>"
                        ));
                        let anchor = img
                            .anchor_xml
                            .replace("__ARUNIKA_IMG_RID__", &format!("rId{irid}"));
                        drawing_xml.push_str(&anchor);
                        zip.start_file(format!("xl/media/image{mid}.{ext}"), opts)
                            .map_err(|e| e.to_string())?;
                        zip.write_all(&img.bytes).map_err(|e| e.to_string())?;
                    }
                    drawing_xml.push_str("</xdr:wsDr>");
                    drawing_rels.push_str("</Relationships>");

                    zip.start_file(format!("xl/drawings/drawing{did}.xml"), opts)
                        .map_err(|e| e.to_string())?;
                    zip.write_all(drawing_xml.as_bytes()).map_err(|e| e.to_string())?;
                    zip.start_file(format!("xl/drawings/_rels/drawing{did}.xml.rels"), opts)
                        .map_err(|e| e.to_string())?;
                    zip.write_all(drawing_rels.as_bytes()).map_err(|e| e.to_string())?;
                }

                if !sheet.comments.is_empty() {
                    let cm_id = next_comment_id;
                    next_comment_id += 1;
                    let cm_rid =
                        sheet.tables.len() + if sheet.charts.is_empty() { 0 } else { 1 } + 1;
                    sheet_rels.push_str(&format!(
                        "<Relationship Id=\"rId{cm_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments\" Target=\"../comments{cm_id}.xml\"/>"
                    ));

                    let mut authors: Vec<String> = Vec::new();
                    let mut author_idx: BTreeMap<String, usize> = BTreeMap::new();
                    for cm in sheet.comments.values() {
                        if !author_idx.contains_key(&cm.author) {
                            let i = authors.len();
                            authors.push(cm.author.clone());
                            author_idx.insert(cm.author.clone(), i);
                        }
                    }

                    let mut cm_xml = String::from(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>",
                    );
                    for a in &authors {
                        cm_xml.push_str(&format!("<author>{}</author>", xml_escape(a)));
                    }
                    cm_xml.push_str("</authors><commentList>");
                    for (cell, cm) in &sheet.comments {
                        let a_id = author_idx.get(&cm.author).copied().unwrap_or(0);
                        let t_esc = xml_escape(&cm.text);
                        cm_xml.push_str(&format!(
                            "<comment ref=\"{}\" authorId=\"{a_id}\"><text><t>{t_esc}</t></text></comment>",
                            cell.a1()
                        ));
                    }
                    cm_xml.push_str("</commentList></comments>");

                    zip.start_file(format!("xl/comments{cm_id}.xml"), opts)
                        .map_err(|e| e.to_string())?;
                    zip.write_all(cm_xml.as_bytes()).map_err(|e| e.to_string())?;
                }

                if !sheet.hyperlinks.is_empty() {
                    let hl_base = sheet.tables.len()
                        + if has_drawing { 1 } else { 0 }
                        + if sheet.comments.is_empty() { 0 } else { 1 };
                    for (hl_idx, url) in sheet.hyperlinks.values().enumerate() {
                        let rid = hl_base + hl_idx + 1;
                        let u_esc = xml_escape(url);
                        sheet_rels.push_str(&format!(
                            "<Relationship Id=\"rId{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{u_esc}\" TargetMode=\"External\"/>"
                        ));
                    }
                }
                if !sheet_pivots.is_empty() {
                    let pv_base = sheet.tables.len()
                        + if has_drawing { 1 } else { 0 }
                        + if sheet.comments.is_empty() { 0 } else { 1 }
                        + sheet.hyperlinks.len();
                    for (pv_idx, target) in sheet_pivots.iter().enumerate() {
                        let rid = pv_base + pv_idx + 1;
                        sheet_rels.push_str(&format!(
                            "<Relationship Id=\"rId{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotTable\" Target=\"{}\"/>",
                            xml_escape(target)
                        ));
                    }
                }

                sheet_rels.push_str("</Relationships>");
                zip.start_file(format!("xl/worksheets/_rels/sheet{id}.xml.rels"), opts)
                    .map_err(|e| e.to_string())?;
                zip.write_all(sheet_rels.as_bytes()).map_err(|e| e.to_string())?;
            }
        }

        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn extract_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle_dq = format!("{name}=\"");
    if let Some(pos) = tag.find(&needle_dq) {
        let rest = &tag[pos + needle_dq.len()..];
        if let Some(end) = rest.find('"') {
            return Some(&rest[..end]);
        }
    }
    let needle_sq = format!("{name}='");
    if let Some(pos) = tag.find(&needle_sq) {
        let rest = &tag[pos + needle_sq.len()..];
        if let Some(end) = rest.find('\'') {
            return Some(&rest[..end]);
        }
    }
    None
}

fn extract_tag_inner<'a>(xml: &'a str, tag_name: &str) -> Option<&'a str> {
    let open_prefix = format!("<{tag_name}");
    let start_tag = xml.find(&open_prefix)?;
    let gt = xml[start_tag..].find('>')?;
    let body_start = start_tag + gt + 1;
    let close_tag = format!("</{tag_name}>");
    let body_end = xml[body_start..].find(&close_tag)?;
    Some(&xml[body_start..body_start + body_end])
}

fn read_zip_text(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let file = archive.by_name(name).ok()?;
    let mut s = String::new();
    let n = file.take(MAX_ZIP_ENTRY_BYTES + 1).read_to_string(&mut s).ok()?;
    if n as u64 > MAX_ZIP_ENTRY_BYTES {
        return None;
    }
    Some(s)
}

fn parse_shared_strings(xml: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(si_start) = rest.find("<si") {
        let after_si = &rest[si_start..];
        let Some(gt_si) = after_si.find('>') else {
            break;
        };
        let Some(si_end) = after_si[gt_si + 1..].find("</si>") else {
            break;
        };
        let si_body = &after_si[gt_si + 1..gt_si + 1 + si_end];
        let combined = extract_all_t_runs(si_body);
        let rich = if si_body.contains("<rPr") {
            Some(si_body.to_string())
        } else {
            None
        };
        out.push((combined, rich));
        rest = &after_si[gt_si + 1 + si_end + 5..];
    }
    out
}

fn parse_sheet_entries(workbook_xml: &str) -> Vec<(String, bool)> {
    let mut entries = Vec::new();
    let mut rest = workbook_xml;
    while let Some(pos) = rest.find("<sheet ") {
        let after = &rest[pos..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..end];
        if let Some(name) = extract_attr(tag, "name") {
            let state = extract_attr(tag, "state").unwrap_or("visible");
            let hidden = state == "hidden" || state == "veryHidden";
            entries.push((xml_unescape(name), hidden));
        }
        rest = &after[end + 1..];
    }
    if entries.is_empty() {
        entries.push(("Sheet1".to_string(), false));
    }
    entries
}

fn parse_print_defined_names(workbook_xml: &str) -> BTreeMap<usize, (Option<String>, Option<String>)> {
    let mut out: BTreeMap<usize, (Option<String>, Option<String>)> = BTreeMap::new();
    let Some(sec) = extract_tag_inner(workbook_xml, "definedNames") else {
        return out;
    };
    for block in split_top_blocks(sec, "definedName") {
        let Some(name) = extract_attr(block, "name") else {
            continue;
        };
        let Some(local_idx) = extract_attr(block, "localSheetId").and_then(|s| s.parse::<usize>().ok()) else {
            continue;
        };
        let Some(gt) = block.find('>') else {
            continue;
        };
        let Some(close) = block[gt + 1..].find("</definedName>") else {
            continue;
        };
        let val = xml_unescape(block[gt + 1..gt + 1 + close].trim());
        let entry = out.entry(local_idx).or_insert((None, None));
        if name == "_xlnm.Print_Area" {
            entry.0 = Some(val);
        } else if name == "_xlnm.Print_Titles" {
            entry.1 = Some(val);
        }
    }
    out
}

#[derive(Default)]
struct SheetRels {
    hyperlinks: BTreeMap<String, String>,
    comments: Vec<String>,
    tables: Vec<String>,
    drawings: Vec<String>,
    pivot_tables: Vec<String>,
}

fn resolve_rel_target(base_dir: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn parse_sheet_rels(rels_xml: &str) -> SheetRels {
    let mut out = SheetRels::default();
    for block in split_top_blocks(rels_xml, "Relationship") {
        let (Some(rel_type), Some(target)) =
            (extract_attr(block, "Type"), extract_attr(block, "Target"))
        else {
            continue;
        };
        let target_unesc = xml_unescape(target);
        if rel_type.ends_with("/hyperlink") {
            if let Some(id) = extract_attr(block, "Id") {
                out.hyperlinks.insert(id.to_string(), target_unesc);
            }
        } else if rel_type.ends_with("/comments") {
            out.comments
                .push(resolve_rel_target("xl/worksheets", &target_unesc));
        } else if rel_type.ends_with("/table") {
            out.tables
                .push(resolve_rel_target("xl/worksheets", &target_unesc));
        } else if rel_type.ends_with("/drawing") {
            out.drawings
                .push(resolve_rel_target("xl/worksheets", &target_unesc));
        } else if rel_type.ends_with("/pivotTable") {
            out.pivot_tables.push(target_unesc);
        }
    }
    out
}

fn parse_sheet_qualified_range(raw: &str, sheet_entries: &[(String, bool)]) -> Option<(usize, RangeRef)> {
    let trimmed = raw.trim();
    let (sheet_part, range_part) = if let Some(excl) = trimmed.rfind('!') {
        (Some(&trimmed[..excl]), &trimmed[excl + 1..])
    } else {
        (None, trimmed)
    };
    let sheet_idx = if let Some(sp) = sheet_part {
        let unquoted = sp
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .map(|s| s.replace("''", "'"))
            .unwrap_or_else(|| sp.to_string());
        sheet_entries
            .iter()
            .position(|(n, _)| n == &unquoted)
            .or_else(|| sheet_entries.iter().position(|(n, _)| n.eq_ignore_ascii_case(&unquoted)))?
    } else {
        0
    };
    let clean_range = range_part.replace('$', "");
    let range = RangeRef::parse(&clean_range)?;
    Some((sheet_idx, range))
}

fn parse_user_defined_names(
    workbook_xml: &str,
    sheet_entries: &[(String, bool)],
) -> BTreeMap<usize, Vec<(String, RangeRef)>> {
    let mut out: BTreeMap<usize, Vec<(String, RangeRef)>> = BTreeMap::new();
    let Some(sec) = extract_tag_inner(workbook_xml, "definedNames") else {
        return out;
    };
    for block in split_top_blocks(sec, "definedName") {
        let Some(name) = extract_attr(block, "name") else {
            continue;
        };
        if name.starts_with("_xlnm.") {
            continue;
        }
        let Some(gt) = block.find('>') else {
            continue;
        };
        let Some(close) = block[gt + 1..].find("</definedName>") else {
            continue;
        };
        let val = xml_unescape(block[gt + 1..gt + 1 + close].trim());
        let local_idx = extract_attr(block, "localSheetId").and_then(|s| s.parse::<usize>().ok());
        if let Some((parsed_idx, range)) = parse_sheet_qualified_range(&val, sheet_entries) {
            let target_idx = if val.contains('!') {
                parsed_idx
            } else {
                local_idx.unwrap_or(parsed_idx)
            };
            out.entry(target_idx)
                .or_default()
                .push((xml_unescape(name), range));
        }
    }
    out
}

fn parse_comments_xml(xml: &str) -> BTreeMap<CellRef, CellComment> {
    let mut authors = Vec::new();
    if let Some(sec) = extract_tag_inner(xml, "authors") {
        for block in split_top_blocks(sec, "author") {
            if let Some(gt) = block.find('>') {
                if let Some(close) = block[gt + 1..].find("</author>") {
                    authors.push(xml_unescape(&block[gt + 1..gt + 1 + close]));
                }
            }
        }
    }
    let mut out = BTreeMap::new();
    if let Some(sec) = extract_tag_inner(xml, "commentList") {
        for block in split_top_blocks(sec, "comment") {
            let Some(cell_ref) = extract_attr(block, "ref").and_then(CellRef::parse) else {
                continue;
            };
            let author_id = extract_attr(block, "authorId")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let author = authors.get(author_id).cloned().unwrap_or_default();
            let text = extract_tag_inner(block, "text")
                .map(extract_all_t_runs)
                .unwrap_or_default();
            out.insert(cell_ref, CellComment { author, text });
        }
    }
    out
}

fn parse_data_validations_xml(sheet_xml: &str) -> Vec<DataValidation> {
    let mut out = Vec::new();
    let Some(sec) = extract_tag_inner(sheet_xml, "dataValidations") else {
        return out;
    };
    for block in split_top_blocks(sec, "dataValidation") {
        let kind = match extract_attr(block, "type").unwrap_or("") {
            "list" => DataValidationKind::List,
            "whole" => DataValidationKind::Whole,
            "decimal" => DataValidationKind::Decimal,
            _ => continue,
        };
        let Some(sqref) = extract_attr(block, "sqref") else {
            continue;
        };
        let formula1 = extract_tag_inner(block, "formula1")
            .map(xml_unescape)
            .unwrap_or_default();
        let formula2 = extract_tag_inner(block, "formula2").map(xml_unescape);
        for token in sqref.split_whitespace() {
            if let Some(range) = RangeRef::parse(token) {
                out.push(DataValidation {
                    range,
                    kind,
                    formula1: formula1.clone(),
                    formula2: formula2.clone(),
                });
            }
        }
    }
    out
}

#[derive(Clone, Default)]
struct ParsedDxf {
    fill_hex: Option<String>,
    font_color_hex: Option<String>,
    bold: bool,
}

fn parse_dxfs_xml(styles_xml: &str) -> Vec<ParsedDxf> {
    let mut out = Vec::new();
    let Some(sec) = extract_tag_inner(styles_xml, "dxfs") else {
        return out;
    };
    for block in split_top_blocks(sec, "dxf") {
        let mut dxf = ParsedDxf::default();
        if let Some(font) = extract_tag_inner(block, "font") {
            dxf.bold = font.contains("<b/") || font.contains("<b>") || font.contains("<b ");
            dxf.font_color_hex = font.find("<color ").and_then(|pos| {
                let tail = &font[pos..];
                let end = tail.find('>')?;
                extract_attr(&tail[..end], "rgb").and_then(parse_argb_hex)
            });
        }
        if let Some(fill) = extract_tag_inner(block, "fill") {
            let fg = fill.find("<fgColor ").and_then(|pos| {
                let tail = &fill[pos..];
                let end = tail.find('>')?;
                extract_attr(&tail[..end], "rgb").and_then(parse_argb_hex)
            });
            let bg = fill.find("<bgColor ").and_then(|pos| {
                let tail = &fill[pos..];
                let end = tail.find('>')?;
                extract_attr(&tail[..end], "rgb").and_then(parse_argb_hex)
            });
            dxf.fill_hex = fg.or(bg);
        }
        out.push(dxf);
    }
    out
}

fn parse_cond_formats_xml(sheet_xml: &str, dxfs: &[ParsedDxf]) -> Vec<CondFormat> {
    let mut out = Vec::new();
    for cf_block in split_top_blocks(sheet_xml, "conditionalFormatting") {
        let Some(sqref) = extract_attr(cf_block, "sqref") else {
            continue;
        };
        let ranges: Vec<RangeRef> = sqref
            .split_whitespace()
            .filter_map(RangeRef::parse)
            .collect();
        if ranges.is_empty() {
            continue;
        }
        for rule_block in split_top_blocks(cf_block, "cfRule") {
            let rtype = extract_attr(rule_block, "type").unwrap_or("");
            let dxf = extract_attr(rule_block, "dxfId")
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|i| dxfs.get(i));
            let rule = match rtype {
                "cellIs" => {
                    let operator = match extract_attr(rule_block, "operator").unwrap_or("") {
                        "greaterThan" => CondOperator::Gt,
                        "lessThan" => CondOperator::Lt,
                        "greaterThanOrEqual" => CondOperator::Ge,
                        "lessThanOrEqual" => CondOperator::Le,
                        "equal" => CondOperator::Eq,
                        "notEqual" => CondOperator::Ne,
                        _ => continue,
                    };
                    let formula = extract_tag_inner(rule_block, "formula")
                        .map(xml_unescape)
                        .unwrap_or_default();
                    CondFormatRule::CellIs {
                        operator,
                        formula,
                        fill_hex: dxf.and_then(|d| d.fill_hex.clone()),
                        font_color_hex: dxf.and_then(|d| d.font_color_hex.clone()),
                        bold: dxf.map(|d| d.bold).unwrap_or(false),
                    }
                }
                "expression" => {
                    let formula = extract_tag_inner(rule_block, "formula")
                        .map(xml_unescape)
                        .unwrap_or_default();
                    CondFormatRule::Expression {
                        formula,
                        fill_hex: dxf.and_then(|d| d.fill_hex.clone()),
                        font_color_hex: dxf.and_then(|d| d.font_color_hex.clone()),
                        bold: dxf.map(|d| d.bold).unwrap_or(false),
                    }
                }
                "dataBar" => {
                    let color_hex = rule_block
                        .find("<color ")
                        .and_then(|pos| {
                            let tail = &rule_block[pos..];
                            let end = tail.find('>')?;
                            extract_attr(&tail[..end], "rgb").and_then(parse_argb_hex)
                        })
                        .unwrap_or_else(|| "638EC6".to_string());
                    CondFormatRule::DataBar { color_hex }
                }
                "colorScale" => {
                    let mut colors = Vec::new();
                    let mut crest = rule_block;
                    while let Some(pos) = crest.find("<color ") {
                        let tail = &crest[pos..];
                        let Some(end) = tail.find('>') else {
                            break;
                        };
                        if let Some(hex) =
                            extract_attr(&tail[..end], "rgb").and_then(parse_argb_hex)
                        {
                            colors.push(hex);
                        }
                        crest = &tail[end + 1..];
                    }
                    if colors.len() >= 3 {
                        CondFormatRule::ColorScale {
                            min_hex: colors[0].clone(),
                            mid_hex: Some(colors[1].clone()),
                            max_hex: colors[2].clone(),
                        }
                    } else if colors.len() == 2 {
                        CondFormatRule::ColorScale {
                            min_hex: colors[0].clone(),
                            mid_hex: None,
                            max_hex: colors[1].clone(),
                        }
                    } else {
                        continue;
                    }
                }
                _ => continue,
            };
            for range in &ranges {
                out.push(CondFormat {
                    range: *range,
                    rule: rule.clone(),
                });
            }
        }
    }
    out
}

fn extract_local_tag_inner<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    for prefix in ["", "c:", "xdr:", "a:"] {
        let full = format!("{prefix}{tag}");
        if let Some(inner) = extract_tag_inner(xml, &full) {
            return Some(inner);
        }
    }
    None
}

fn split_local_blocks<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    for prefix in ["", "xdr:", "c:"] {
        let full = format!("{prefix}{tag}");
        let blocks = split_top_blocks(xml, &full);
        if !blocks.is_empty() {
            out.extend(blocks);
        }
    }
    out
}

fn parse_drawing_rels(rels_xml: &str, drawing_dir: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for block in split_top_blocks(rels_xml, "Relationship") {
        let is_chart = extract_attr(block, "Type")
            .map(|t| t.ends_with("/chart"))
            .unwrap_or(false);
        if !is_chart {
            continue;
        }
        if let (Some(id), Some(target)) = (extract_attr(block, "Id"), extract_attr(block, "Target"))
        {
            out.insert(
                id.to_string(),
                resolve_rel_target(drawing_dir, &xml_unescape(target)),
            );
        }
    }
    out
}

fn parse_chart_anchors(drawing_xml: &str) -> Vec<(String, CellRef)> {
    let mut out = Vec::new();
    for tag in ["oneCellAnchor", "twoCellAnchor"] {
        for block in split_local_blocks(drawing_xml, tag) {
            let anchor_cell = extract_local_tag_inner(block, "from")
                .map(|from| {
                    let col = extract_local_tag_inner(from, "col")
                        .and_then(|s| s.trim().parse::<u32>().ok())
                        .unwrap_or(0);
                    let row = extract_local_tag_inner(from, "row")
                        .and_then(|s| s.trim().parse::<u32>().ok())
                        .unwrap_or(0);
                    CellRef::new(row, col)
                })
                .unwrap_or_else(|| CellRef::new(0, 4));
            let chart_rid = block
                .find("<c:chart ")
                .or_else(|| block.find("<chart "))
                .and_then(|pos| {
                    let tail = &block[pos..];
                    let end = tail.find('>')?;
                    extract_attr(&tail[..end], "r:id").map(|s| s.to_string())
                });
            if let Some(rid) = chart_rid {
                out.push((rid, anchor_cell));
            }
        }
    }
    out
}

fn parse_chart_xml(
    chart_xml: &str,
    anchor_cell: CellRef,
    sheet_entries: &[(String, bool)],
) -> Option<GridChart> {
    let title = extract_local_tag_inner(chart_xml, "title")
        .map(extract_all_t_runs)
        .unwrap_or_default();
    let title = if title.is_empty() {
        extract_local_tag_inner(chart_xml, "title")
            .map(|t| {
                let mut combined = String::new();
                let mut rest = t;
                while let Some(pos) = rest.find("<a:t") {
                    let after = &rest[pos..];
                    let Some(gt) = after.find('>') else {
                        break;
                    };
                    let content = &after[gt + 1..];
                    let Some(end) = content.find("</a:t>") else {
                        break;
                    };
                    combined.push_str(&xml_unescape(&content[..end]));
                    rest = &content[end + 6..];
                }
                combined
            })
            .unwrap_or_default()
    } else {
        title
    };

    let (chart_type, plot_body) = if let Some(b) = extract_local_tag_inner(chart_xml, "barChart") {
        let is_bar = b
            .find("barDir")
            .and_then(|pos| {
                let tail = &b[pos..];
                let end = tail.find('>')?;
                extract_attr(&tail[..end], "val")
            })
            .map(|v| v == "bar")
            .unwrap_or(false);
        (
            if is_bar {
                ChartType::Bar
            } else {
                ChartType::Column
            },
            b,
        )
    } else if let Some(l) = extract_local_tag_inner(chart_xml, "lineChart") {
        (ChartType::Line, l)
    } else if let Some(p) = extract_local_tag_inner(chart_xml, "pieChart") {
        (ChartType::Pie, p)
    } else {
        return None;
    };

    let val_range = extract_local_tag_inner(plot_body, "val")
        .and_then(|v| extract_local_tag_inner(v, "f"))
        .map(xml_unescape)
        .and_then(|f| parse_sheet_qualified_range(&f, sheet_entries))
        .map(|(_, r)| r)?;

    let cat_range = extract_local_tag_inner(plot_body, "cat")
        .and_then(|c| extract_local_tag_inner(c, "f"))
        .map(xml_unescape)
        .and_then(|f| parse_sheet_qualified_range(&f, sheet_entries))
        .map(|(_, r)| r)
        .unwrap_or(val_range);

    Some(GridChart {
        title,
        chart_type,
        categories_range: cat_range,
        values_range: val_range,
        anchor_cell,
    })
}

fn read_zip_bytes(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let file = archive.by_name(name).ok()?;
    let mut buf = Vec::new();
    let n = file.take(MAX_ZIP_ENTRY_BYTES + 1).read_to_end(&mut buf).ok()?;
    if n as u64 > MAX_ZIP_ENTRY_BYTES {
        return None;
    }
    Some(buf)
}

fn parse_drawing_image_rels(rels_xml: &str, drawing_dir: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for block in split_top_blocks(rels_xml, "Relationship") {
        let is_img = extract_attr(block, "Type")
            .map(|t| t.ends_with("/image"))
            .unwrap_or(false);
        if !is_img {
            continue;
        }
        if let (Some(id), Some(target)) = (extract_attr(block, "Id"), extract_attr(block, "Target"))
        {
            out.insert(
                id.to_string(),
                resolve_rel_target(drawing_dir, &xml_unescape(target)),
            );
        }
    }
    out
}

fn load_images_from_drawings(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    drawing_paths: &[String],
) -> Vec<EmbeddedImage> {
    let mut images = Vec::new();
    for draw_path in drawing_paths {
        let Some(draw_xml) = read_zip_text(archive, draw_path) else {
            continue;
        };
        let (draw_dir, draw_file) = match draw_path.rfind('/') {
            Some(pos) => (&draw_path[..pos], &draw_path[pos + 1..]),
            None => ("", draw_path.as_str()),
        };
        let rels_path = if draw_dir.is_empty() {
            format!("_rels/{draw_file}.rels")
        } else {
            format!("{draw_dir}/_rels/{draw_file}.rels")
        };
        let img_rels = read_zip_text(archive, &rels_path)
            .map(|s| parse_drawing_image_rels(&s, draw_dir))
            .unwrap_or_default();
        if img_rels.is_empty() {
            continue;
        }
        for tag in ["oneCellAnchor", "twoCellAnchor"] {
            for block in split_local_blocks(&draw_xml, tag) {
                if !block.contains("<xdr:pic") && !block.contains("<pic") {
                    continue;
                }
                let Some(rid) = block.find("blip ").and_then(|pos| {
                    let tail = &block[pos..];
                    let end = tail.find('>')?;
                    extract_attr(&tail[..end], "r:embed").map(String::from)
                }) else {
                    continue;
                };
                let Some(media_path) = img_rels.get(&rid) else {
                    continue;
                };
                let Some(bytes) = read_zip_bytes(archive, media_path) else {
                    continue;
                };
                let media_ext = media_path
                    .rsplit('.')
                    .next()
                    .map(|s| s.to_ascii_lowercase())
                    .filter(|s| !s.is_empty() && s.len() <= 8)
                    .unwrap_or_else(|| "png".to_string());
                let replaced = block
                    .replace(&format!("r:embed=\"{rid}\""), "r:embed=\"__ARUNIKA_IMG_RID__\"")
                    .replace(&format!("r:embed='{rid}'"), "r:embed=\"__ARUNIKA_IMG_RID__\"");
                let anchor_xml = if (replaced.starts_with("<oneCellAnchor")
                    || replaced.starts_with("<twoCellAnchor"))
                    && !replaced[..replaced.find('>').unwrap_or(replaced.len())].contains("xmlns=")
                {
                    let ins = replaced.find(' ').or_else(|| replaced.find('>')).unwrap_or(0);
                    format!(
                        "{} xmlns=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"{}",
                        &replaced[..ins],
                        &replaced[ins..]
                    )
                } else {
                    replaced
                };
                images.push(EmbeddedImage {
                    anchor_xml,
                    media_ext,
                    bytes: Arc::from(bytes),
                });
            }
        }
    }
    images
}

fn load_charts_from_drawings(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    drawing_paths: &[String],
    sheet_entries: &[(String, bool)],
) -> Vec<GridChart> {
    let mut charts = Vec::new();
    for draw_path in drawing_paths {
        let Some(draw_xml) = read_zip_text(archive, draw_path) else {
            continue;
        };
        let (draw_dir, draw_file) = match draw_path.rfind('/') {
            Some(pos) => (&draw_path[..pos], &draw_path[pos + 1..]),
            None => ("", draw_path.as_str()),
        };
        let rels_path = if draw_dir.is_empty() {
            format!("_rels/{draw_file}.rels")
        } else {
            format!("{draw_dir}/_rels/{draw_file}.rels")
        };
        let chart_rels = read_zip_text(archive, &rels_path)
            .map(|s| parse_drawing_rels(&s, draw_dir))
            .unwrap_or_default();
        for (rid, anchor) in parse_chart_anchors(&draw_xml) {
            let Some(chart_path) = chart_rels.get(&rid) else {
                continue;
            };
            let Some(chart_xml) = read_zip_text(archive, chart_path) else {
                continue;
            };
            if let Some(chart) = parse_chart_xml(&chart_xml, anchor, sheet_entries) {
                charts.push(chart);
            }
        }
    }
    charts
}

fn parse_table_xml(xml: &str) -> Option<GridTable> {
    let start = xml.find("<table ")?;
    let after = &xml[start..];
    let gt = after.find('>')?;
    let open = &after[..gt];
    let name = extract_attr(open, "displayName")
        .or_else(|| extract_attr(open, "name"))
        .map(xml_unescape)?;
    let range = extract_attr(open, "ref").and_then(RangeRef::parse)?;
    let totals_row = extract_attr(open, "totalsRowCount")
        .and_then(|s| s.parse::<u32>().ok())
        .map(|n| n > 0)
        .unwrap_or(false);
    let (style_name, banded_rows) = if let Some(sp) = after.find("<tableStyleInfo ") {
        let stail = &after[sp..];
        let send = stail.find('>').unwrap_or(stail.len());
        let stag = &stail[..send];
        let sname = extract_attr(stag, "name")
            .map(xml_unescape)
            .unwrap_or_else(|| "TableStyleMedium2".to_string());
        let banded = matches!(
            extract_attr(stag, "showRowStripes"),
            Some("1") | Some("true")
        );
        (sname, banded)
    } else {
        ("TableStyleMedium2".to_string(), true)
    };
    Some(GridTable {
        name,
        range,
        style_name,
        banded_rows,
        totals_row,
    })
}

fn extract_all_t_runs(xml: &str) -> String {
    let mut combined = String::new();
    let mut t_rest = xml;
    while let Some(t_start) = t_rest.find("<t") {
        let after_t = &t_rest[t_start..];
        let next_b = after_t.as_bytes().get(2).copied();
        if !matches!(next_b, Some(b'>') | Some(b' ')) {
            t_rest = &after_t[2..];
            continue;
        }
        let Some(gt) = after_t.find('>') else {
            break;
        };
        let content = &after_t[gt + 1..];
        let Some(t_end) = content.find("</t>") else {
            break;
        };
        combined.push_str(&xml_unescape(&content[..t_end]));
        t_rest = &content[t_end + 4..];
    }
    combined
}

fn parse_argb_hex(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#');
    let six = if trimmed.len() == 8 {
        &trimmed[2..8]
    } else if trimmed.len() == 6 {
        trimmed
    } else {
        return None;
    };
    crate::style::normalize_hex_rgb(six)
}

fn builtin_num_fmt(id: u32) -> Option<String> {
    let code = match id {
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        14 => "yyyy-mm-dd",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yy h:mm",
        37 => "#,##0 ;(#,##0)",
        38 => "#,##0 ;[Red](#,##0)",
        39 => "#,##0.00_);(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        44 => "$#,##0.00",
        _ => return None,
    };
    Some(code.to_string())
}

fn split_top_blocks<'a>(section: &'a str, tag: &str) -> Vec<&'a str> {
    let open_prefix = format!("<{tag}");
    let close_tag = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = section;
    while let Some(start) = rest.find(&open_prefix) {
        let after = &rest[start..];
        let next_char = after.as_bytes().get(open_prefix.len()).copied();
        if !matches!(next_char, Some(b' ') | Some(b'>') | Some(b'/')) {
            rest = &after[open_prefix.len()..];
            continue;
        }
        let Some(gt) = after.find('>') else {
            break;
        };
        if after[..gt].ends_with('/') {
            out.push(&after[..gt + 1]);
            rest = &after[gt + 1..];
        } else if let Some(close) = after[gt + 1..].find(&close_tag) {
            let end = gt + 1 + close + close_tag.len();
            out.push(&after[..end]);
            rest = &after[end..];
        } else {
            break;
        }
    }
    out
}

#[derive(Clone, Default)]
struct ParsedFont {
    bold: bool,
    italic: bool,
    underline: bool,
    font_family: Option<String>,
    font_size: Option<u16>,
    color_hex: Option<String>,
    color_theme: Option<ThemeColorRef>,
}

fn default_office_theme_palette() -> [String; 12] {
    [
        "FFFFFF".to_string(),
        "000000".to_string(),
        "EEECE1".to_string(),
        "1F497D".to_string(),
        "4F81BD".to_string(),
        "C0504D".to_string(),
        "9BBB59".to_string(),
        "8064A2".to_string(),
        "4BACC6".to_string(),
        "F79646".to_string(),
        "0000FF".to_string(),
        "800080".to_string(),
    ]
}

fn parse_theme_palette(theme_xml: Option<&str>) -> [String; 12] {
    let mut palette = default_office_theme_palette();
    let Some(xml) = theme_xml else {
        return palette;
    };
    let Some(scheme) = extract_tag_inner(xml, "a:clrScheme")
        .or_else(|| extract_tag_inner(xml, "clrScheme"))
    else {
        return palette;
    };
    let slots = [
        ("lt1", 0usize),
        ("dk1", 1),
        ("lt2", 2),
        ("dk2", 3),
        ("accent1", 4),
        ("accent2", 5),
        ("accent3", 6),
        ("accent4", 7),
        ("accent5", 8),
        ("accent6", 9),
        ("hlink", 10),
        ("folHlink", 11),
    ];
    for (tag, idx) in slots {
        let block = extract_tag_inner(scheme, &format!("a:{tag}"))
            .or_else(|| extract_tag_inner(scheme, tag));
        if let Some(body) = block {
            let hex = body
                .find("srgbClr")
                .and_then(|pos| {
                    let tail = &body[pos..];
                    let end = tail.find('>')?;
                    extract_attr(&tail[..end], "val").and_then(parse_argb_hex)
                })
                .or_else(|| {
                    body.find("sysClr").and_then(|pos| {
                        let tail = &body[pos..];
                        let end = tail.find('>')?;
                        extract_attr(&tail[..end], "lastClr").and_then(parse_argb_hex)
                    })
                });
            if let Some(h) = hex {
                palette[idx] = h;
            }
        }
    }
    palette
}

fn apply_ooxml_tint(hex: &str, tint: f64) -> String {
    if tint.abs() < 1e-9 || hex.len() != 6 {
        return hex.to_string();
    }
    let Ok(r_u) = u8::from_str_radix(&hex[0..2], 16) else {
        return hex.to_string();
    };
    let Ok(g_u) = u8::from_str_radix(&hex[2..4], 16) else {
        return hex.to_string();
    };
    let Ok(b_u) = u8::from_str_radix(&hex[4..6], 16) else {
        return hex.to_string();
    };
    let r = r_u as f64 / 255.0;
    let g = g_u as f64 / 255.0;
    let b = b_u as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut l = (max + min) * 0.5;
    let (h, s) = if d.abs() < 1e-12 {
        (0.0, 0.0)
    } else {
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let mut h = if (max - r).abs() < 1e-12 {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if (max - g).abs() < 1e-12 {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h /= 6.0;
        (h, s)
    };
    let t = tint.clamp(-1.0, 1.0);
    l = if t < 0.0 {
        l * (1.0 + t)
    } else {
        l * (1.0 - t) + t
    };
    l = l.clamp(0.0, 1.0);
    let hue_to_rgb = |p: f64, q: f64, mut tt: f64| -> f64 {
        if tt < 0.0 {
            tt += 1.0;
        }
        if tt > 1.0 {
            tt -= 1.0;
        }
        if tt < 1.0 / 6.0 {
            p + (q - p) * 6.0 * tt
        } else if tt < 0.5 {
            q
        } else if tt < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - tt) * 6.0
        } else {
            p
        }
    };
    let (nr, ng, nb) = if s.abs() < 1e-12 {
        (l, l, l)
    } else {
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        (
            hue_to_rgb(p, q, h + 1.0 / 3.0),
            hue_to_rgb(p, q, h),
            hue_to_rgb(p, q, h - 1.0 / 3.0),
        )
    };
    let rb = (nr * 255.0).round().clamp(0.0, 255.0) as u8;
    let gb = (ng * 255.0).round().clamp(0.0, 255.0) as u8;
    let bb = (nb * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("{rb:02X}{gb:02X}{bb:02X}")
}

fn default_indexed_palette() -> Vec<String> {
    [
        "000000", "FFFFFF", "FF0000", "00FF00", "0000FF", "FFFF00", "FF00FF", "00FFFF",
        "000000", "FFFFFF", "FF0000", "00FF00", "0000FF", "FFFF00", "FF00FF", "00FFFF",
        "800000", "008000", "000080", "808000", "800080", "008080", "C0C0C0", "808080",
        "9999FF", "993366", "FFFFCC", "CCFFFF", "660066", "FF8080", "0066CC", "CCCCFF",
        "000080", "FF00FF", "FFFF00", "00FFFF", "800080", "800000", "008080", "0000FF",
        "00CCFF", "CCFFFF", "CCFFCC", "FFFF99", "99CCFF", "FF99CC", "CC99FF", "FFCC99",
        "3366FF", "33CCCC", "99CC00", "FFCC00", "FF9900", "FF6600", "666699", "969696",
        "003366", "339966", "003300", "333300", "993300", "993366", "333399", "333333",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

fn parse_indexed_palette(styles_xml: &str) -> Vec<String> {
    let mut palette = default_indexed_palette();
    if let Some(sec) = extract_tag_inner(styles_xml, "indexedColors") {
        let mut custom = Vec::new();
        for block in split_top_blocks(sec, "rgbColor") {
            if let Some(hex) = extract_attr(block, "rgb").and_then(parse_argb_hex) {
                custom.push(hex);
            }
        }
        if !custom.is_empty() {
            for (i, hex) in custom.into_iter().enumerate() {
                if i < palette.len() {
                    palette[i] = hex;
                } else {
                    palette.push(hex);
                }
            }
        }
    }
    palette
}

fn resolve_ooxml_color_full(
    attrs: &str,
    theme_palette: &[String; 12],
    indexed_palette: &[String],
) -> (Option<String>, Option<ThemeColorRef>) {
    if let Some(rgb) = extract_attr(attrs, "rgb").and_then(parse_argb_hex) {
        return (Some(rgb), None);
    }
    if let Some(idx) = extract_attr(attrs, "theme").and_then(|s| s.parse::<u16>().ok()) {
        let tint_raw = extract_attr(attrs, "tint").map(|s| s.to_string());
        let tint_f = tint_raw
            .as_deref()
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let hex = theme_palette
            .get(idx as usize)
            .map(|base| apply_ooxml_tint(base, tint_f));
        return (
            hex,
            Some(ThemeColorRef {
                theme: idx,
                tint: tint_raw,
            }),
        );
    }
    if let Some(idx) = extract_attr(attrs, "indexed").and_then(|s| s.parse::<usize>().ok()) {
        let tint_f = extract_attr(attrs, "tint")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let base = indexed_palette.get(idx).map(String::as_str).or(match idx {
            64 => Some("000000"),
            65 => Some("FFFFFF"),
            _ => None,
        });
        if let Some(b) = base {
            return (Some(apply_ooxml_tint(b, tint_f)), None);
        }
    }
    (None, None)
}

fn parse_styles_xml(xml: &str, theme_palette: &[String; 12]) -> Vec<CellStyle> {
    let indexed_palette = parse_indexed_palette(xml);
    let mut custom_num_fmts: BTreeMap<u32, String> = BTreeMap::new();
    if let Some(sec) = extract_tag_inner(xml, "numFmts") {
        for block in split_top_blocks(sec, "numFmt") {
            if let (Some(id_s), Some(code)) =
                (extract_attr(block, "numFmtId"), extract_attr(block, "formatCode"))
            {
                if let Ok(id) = id_s.parse::<u32>() {
                    custom_num_fmts.insert(id, xml_unescape(code));
                }
            }
        }
    }

    let mut fonts: Vec<ParsedFont> = Vec::new();
    if let Some(sec) = extract_tag_inner(xml, "fonts") {
        for block in split_top_blocks(sec, "font") {
            let bold = block.contains("<b/") || block.contains("<b>") || block.contains("<b ");
            let italic = block.contains("<i/") || block.contains("<i>") || block.contains("<i ");
            let underline = block.contains("<u/") || block.contains("<u>") || block.contains("<u ");
            let font_family = block.find("<name ").and_then(|pos| {
                let tail = &block[pos..];
                let end = tail.find('>')?;
                extract_attr(&tail[..end], "val").map(|s| xml_unescape(s))
            });
            let font_size = block.find("<sz ").and_then(|pos| {
                let tail = &block[pos..];
                let end = tail.find('>')?;
                extract_attr(&tail[..end], "val")
                    .and_then(|s| s.parse::<f32>().ok())
                    .map(|v| v.round() as u16)
            });
            let (color_hex, color_theme) = block
                .find("<color ")
                .and_then(|pos| {
                    let tail = &block[pos..];
                    let end = tail.find('>')?;
                    Some(resolve_ooxml_color_full(&tail[..end], theme_palette, &indexed_palette))
                })
                .unwrap_or((None, None));
            fonts.push(ParsedFont {
                bold,
                italic,
                underline,
                font_family,
                font_size,
                color_hex,
                color_theme,
            });
        }
    }

    let mut fills: Vec<(Option<String>, Option<ThemeColorRef>)> = Vec::new();
    if let Some(sec) = extract_tag_inner(xml, "fills") {
        for block in split_top_blocks(sec, "fill") {
            let pair = if block.contains("patternType=\"solid\"") || block.contains("patternType='solid'") {
                block
                    .find("<fgColor ")
                    .and_then(|pos| {
                        let tail = &block[pos..];
                        let end = tail.find('>')?;
                        Some(resolve_ooxml_color_full(&tail[..end], theme_palette, &indexed_palette))
                    })
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };
            fills.push(pair);
        }
    }

    let mut borders: Vec<(Option<BorderStyle>, Option<String>, Option<ThemeColorRef>)> = Vec::new();
    if let Some(sec) = extract_tag_inner(xml, "borders") {
        for block in split_top_blocks(sec, "border") {
            let mut bstyle = None;
            let mut bcolor = None;
            let mut btheme = None;
            for side in ["<left ", "<right ", "<top ", "<bottom "] {
                if let Some(pos) = block.find(side) {
                    let tail = &block[pos..];
                    if let Some(gt) = tail.find('>') {
                        let open = &tail[..gt];
                        if let Some(st) = extract_attr(open, "style") {
                            bstyle = match st {
                                "medium" | "thick" => Some(BorderStyle::Medium),
                                "double" => Some(BorderStyle::Double),
                                "none" => None,
                                _ => Some(BorderStyle::Thin),
                            };
                            if let Some(cpos) = tail.find("<color ") {
                                let ctail = &tail[cpos..];
                                if let Some(cend) = ctail.find('>') {
                                    let (h, t) =
                                        resolve_ooxml_color_full(&ctail[..cend], theme_palette, &indexed_palette);
                                    bcolor = h;
                                    btheme = t;
                                }
                            }
                            if bstyle.is_some() {
                                break;
                            }
                        }
                    }
                }
            }
            borders.push((bstyle, bcolor, btheme));
        }
    }

    let mut out = Vec::new();
    if let Some(sec) = extract_tag_inner(xml, "cellXfs") {
        for block in split_top_blocks(sec, "xf") {
            let mut style = CellStyle::default();
            if let Some(nf_s) = extract_attr(block, "numFmtId") {
                if let Ok(nf_id) = nf_s.parse::<u32>() {
                    style.num_fmt = custom_num_fmts
                        .get(&nf_id)
                        .cloned()
                        .or_else(|| builtin_num_fmt(nf_id));
                }
            }
            if let Some(f_s) = extract_attr(block, "fontId") {
                if let Ok(f_id) = f_s.parse::<usize>() {
                    if let Some(font) = fonts.get(f_id) {
                        style.bold = font.bold;
                        style.italic = font.italic;
                        style.underline = font.underline;
                        style.font_family = font.font_family.clone();
                        style.font_size = font.font_size;
                        style.font_color_hex = font.color_hex.clone();
                        style.font_color_theme = font.color_theme.clone();
                    }
                }
            }
            if let Some(fill_s) = extract_attr(block, "fillId") {
                if let Ok(fill_id) = fill_s.parse::<usize>() {
                    if let Some((hex, th)) = fills.get(fill_id) {
                        style.fill_hex = hex.clone();
                        style.fill_theme = th.clone();
                    }
                }
            }
            if let Some(b_s) = extract_attr(block, "borderId") {
                if let Ok(b_id) = b_s.parse::<usize>() {
                    if let Some((bs, bc, bt)) = borders.get(b_id) {
                        style.border = *bs;
                        style.border_color_hex = bc.clone();
                        style.border_color_theme = bt.clone();
                    }
                }
            }
            if let Some(pos) = block.find("<alignment ") {
                let tail = &block[pos..];
                if let Some(end) = tail.find('>') {
                    let attrs = &tail[..end];
                    if let Some(h) = extract_attr(attrs, "horizontal") {
                        style.align = match h {
                            "center" => Some(TextAlign::Center),
                            "right" => Some(TextAlign::Right),
                            "left" => Some(TextAlign::Left),
                            _ => None,
                        };
                    }
                    style.wrap_text =
                        matches!(extract_attr(attrs, "wrapText"), Some("1") | Some("true"));
                    if let Some(ind) =
                        extract_attr(attrs, "indent").and_then(|s| s.parse::<u8>().ok())
                    {
                        style.indent = ind;
                    }
                }
            }
            out.push(style);
        }
    }
    out
}

fn populate_sheet_from_xml(
    model: &mut GridModel,
    xml: &str,
    shared: &[(String, Option<String>)],
    styles: &[CellStyle],
    hl_rels: &BTreeMap<String, String>,
) {
    if let Some(spr_pos) = xml.find("<sheetPr") {
        let after = &xml[spr_pos..];
        let next_b = after.as_bytes().get(8).copied();
        if matches!(next_b, Some(b' ') | Some(b'>') | Some(b'/')) {
            if let Some(end) = after.find('>') {
                if let Some(cn) = extract_attr(&after[..end], "codeName") {
                    model.sheet_code_name = Some(xml_unescape(cn));
                }
            }
        }
    }
    if let Some(ps_pos) = xml.find("<pageSetup ") {
        let after = &xml[ps_pos..];
        if let Some(end) = after.find('>') {
            let tag = &after[..end];
            let orientation = match extract_attr(tag, "orientation") {
                Some("landscape") => PageOrientation::Landscape,
                _ => PageOrientation::Portrait,
            };
            let paper_size = extract_attr(tag, "paperSize").and_then(|s| s.parse::<u32>().ok());
            let fit_to_width = extract_attr(tag, "fitToWidth").and_then(|s| s.parse::<u32>().ok());
            let fit_to_height = extract_attr(tag, "fitToHeight").and_then(|s| s.parse::<u32>().ok());
            model.page_setup = Some(PageSetup {
                orientation,
                fit_to_width,
                fit_to_height,
                paper_size,
            });
        }
    }

    if let Some(prot_pos) = xml.find("<sheetProtection ") {
        let after = &xml[prot_pos..];
        if let Some(end) = after.find("/>") {
            model.sheet_protection_xml = Some(after[..end + 2].to_string());
        } else if let Some(end) = after.find('>') {
            let mut tag = after[..end].to_string();
            tag.push_str("/>");
            model.sheet_protection_xml = Some(tag);
        }
    }

    if let Some(hl_sec) = extract_tag_inner(xml, "hyperlinks") {
        for block in split_top_blocks(hl_sec, "hyperlink") {
            if let (Some(r_str), Some(rid)) =
                (extract_attr(block, "ref"), extract_attr(block, "r:id"))
            {
                if let (Some(addr), Some(url)) = (CellRef::parse(r_str), hl_rels.get(rid)) {
                    model.hyperlinks.insert(addr, url.clone());
                }
            }
        }
    }
    let parsed_dvs = parse_data_validations_xml(xml);
    if !parsed_dvs.is_empty() {
        model.validations.extend(parsed_dvs);
    }
    if let Some(pane_pos) = xml.find("<pane ") {
        let after = &xml[pane_pos..];
        if let Some(end) = after.find('>') {
            let tag = &after[..end];
            let x = extract_attr(tag, "xSplit")
                .and_then(|s| s.parse::<f32>().ok())
                .map(|v| v.round() as u32)
                .unwrap_or(0);
            let y = extract_attr(tag, "ySplit")
                .and_then(|s| s.parse::<f32>().ok())
                .map(|v| v.round() as u32)
                .unwrap_or(0);
            if x > 0 || y > 0 {
                model.freeze_panes = Some(CellRef::new(y, x));
            }
        }
    }

    let mut merge_rest = xml;
    while let Some(pos) = merge_rest.find("<mergeCell ") {
        let after = &merge_rest[pos..];
        let Some(end) = after.find('>') else {
            break;
        };
        if let Some(r_str) = extract_attr(&after[..end], "ref") {
            if let Some(r) = RangeRef::parse(r_str) {
                model.merge_cells(r);
            }
        }
        merge_rest = &after[end + 1..];
    }

    let mut col_rest = xml;
    while let Some(pos) = col_rest.find("<col ") {
        let after = &col_rest[pos..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..end];
        if let Some(min_s) = extract_attr(tag, "min") {
            if let Ok(min_c) = min_s.parse::<u32>() {
                let max_c = extract_attr(tag, "max")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(min_c)
                    .min(min_c + 64);
                let is_hidden = matches!(extract_attr(tag, "hidden"), Some("1") | Some("true"));
                let width_px = extract_attr(tag, "width")
                    .and_then(|s| s.parse::<f32>().ok())
                    .map(|w| w * 7.0 + 5.0);
                for c in min_c..=max_c {
                    if c >= 1 {
                        if let Some(px) = width_px {
                            model.resize_column(c - 1, px);
                        }
                        if is_hidden {
                            model.hidden_cols.insert(c - 1);
                        }
                    }
                }
            }
        }
        col_rest = &after[end + 1..];
    }

    let mut row_rest = xml;
    while let Some(pos) = row_rest.find("<row ") {
        let after = &row_rest[pos..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..end];
        if let Some(r_s) = extract_attr(tag, "r") {
            if let Ok(r_num) = r_s.parse::<u32>() {
                if r_num >= 1 {
                    if let Some(ht) = extract_attr(tag, "ht").and_then(|s| s.parse::<f32>().ok()) {
                        model.resize_row(r_num - 1, ht * 1.333);
                    }
                    if matches!(extract_attr(tag, "hidden"), Some("1") | Some("true")) {
                        model.hidden_rows.insert(r_num - 1);
                    }
                }
            }
        }
        row_rest = &after[end + 1..];
    }

    let mut cell_rest = xml;
    let default_style = CellStyle::default();
    while let Some(pos) = cell_rest.find("<c ") {
        let after = &cell_rest[pos..];
        let Some(gt) = after.find('>') else {
            break;
        };
        let open_tag = &after[..gt + 1];
        let is_self_closing = open_tag.ends_with("/>");
        let (cell_body, advance) = if is_self_closing {
            ("", gt + 1)
        } else if let Some(close) = after[gt + 1..].find("</c>") {
            (&after[gt + 1..gt + 1 + close], gt + 1 + close + 4)
        } else {
            ("", gt + 1)
        };

        if let Some(r_str) = extract_attr(open_tag, "r") {
            if let Some(addr) = CellRef::parse(r_str) {
                if let Some(s_str) = extract_attr(open_tag, "s") {
                    if let Ok(s_idx) = s_str.parse::<usize>() {
                        if let Some(style) = styles.get(s_idx) {
                            if style != &default_style {
                                model.set_style(RangeRef::new(addr, addr), style.clone());
                            }
                        }
                    }
                }
                let cell_type = extract_attr(open_tag, "t").unwrap_or("");
                let data_table_tag = cell_body.find("<f").and_then(|pos| {
                    let after_f = &cell_body[pos..];
                    let next_b = after_f.as_bytes().get(2).copied();
                    if !matches!(next_b, Some(b' ') | Some(b'>') | Some(b'/')) {
                        return None;
                    }
                    let gt_f = after_f.find('>')?;
                    let f_open = &after_f[..gt_f + 1];
                    if extract_attr(f_open, "t") != Some("dataTable") {
                        return None;
                    }
                    if f_open.ends_with("/>") {
                        Some(f_open.to_string())
                    } else if let Some(close) = after_f[gt_f + 1..].find("</f>") {
                        Some(after_f[..gt_f + 1 + close + 4].to_string())
                    } else {
                        Some(f_open.to_string())
                    }
                });
                if let Some(dt_tag) = data_table_tag {
                    model.data_table_formulas.insert(addr, dt_tag);
                    if let Some(v_body) = extract_tag_inner(cell_body, "v") {
                        let v_unesc = xml_unescape(v_body);
                        if !v_unesc.is_empty() {
                            model.cells.set(addr, GridValue::from_input(&v_unesc));
                        }
                    }
                } else if let Some(formula) = extract_tag_inner(cell_body, "f") {
                    let array_ref = cell_body.find("<f").and_then(|pos| {
                        let after_f = &cell_body[pos..];
                        let gt_f = after_f.find('>')?;
                        let f_open = &after_f[..gt_f];
                        if extract_attr(f_open, "t") == Some("array") {
                            Some(
                                extract_attr(f_open, "ref")
                                    .and_then(RangeRef::parse)
                                    .unwrap_or_else(|| RangeRef::new(addr, addr)),
                            )
                        } else {
                            None
                        }
                    });
                    let f_unesc = xml_unescape(formula);
                    model.set_cell(addr, GridValue::from_input(&format!("={f_unesc}")));
                    if let Some(arr_ref) = array_ref {
                        model.array_formulas.insert(addr, arr_ref);
                    }
                    let cur = model.get_cell(addr);
                    let failed = matches!(&cur, GridValue::Empty)
                        || matches!(&cur, GridValue::Text(s) if s.starts_with('#'));
                    if failed {
                        if let Some(v_body) = extract_tag_inner(cell_body, "v") {
                            let v_unesc = xml_unescape(v_body);
                            if !v_unesc.is_empty() {
                                model.cells.set(addr, GridValue::from_input(&v_unesc));
                            }
                        }
                    }
                } else if cell_type == "inlineStr" {
                    let is_inner = extract_tag_inner(cell_body, "is");
                    let text = is_inner
                        .map(extract_all_t_runs)
                        .unwrap_or_else(|| extract_all_t_runs(cell_body));
                    model.set_cell(addr, GridValue::from_input(&text));
                    if let Some(runs) = is_inner.filter(|s| s.contains("<rPr")) {
                        model.rich_text.insert(addr, runs.to_string());
                    }
                } else if let Some(v_body) = extract_tag_inner(cell_body, "v") {
                    let v_unesc = xml_unescape(v_body);
                    match cell_type {
                        "s" => {
                            if let Ok(idx) = v_unesc.parse::<usize>() {
                                if let Some((s, rich)) = shared.get(idx) {
                                    model.set_cell(addr, GridValue::from_input(s));
                                    if let Some(runs) = rich {
                                        model.rich_text.insert(addr, runs.clone());
                                    }
                                }
                            }
                        }
                        "b" => {
                            model.set_cell(addr, GridValue::Bool(v_unesc == "1"));
                        }
                        "str" => {
                            model.set_cell(addr, GridValue::from_input(&v_unesc));
                        }
                        _ => {
                            model.set_cell(addr, GridValue::from_input(&v_unesc));
                        }
                    }
                }
            }
        }

        cell_rest = &after[advance..];
    }

    let keys: Vec<CellRef> = model.formulas.keys().copied().collect();
    for addr in keys {
        if let Some(expr) = model.formulas.get(&addr).cloned() {
            let evaluated = crate::calc::eval_formula(model, &expr);
            let ok = !matches!(&evaluated, GridValue::Empty)
                && !matches!(&evaluated, GridValue::Text(s) if s.starts_with('#'));
            if ok {
                model.cells.set(addr, evaluated);
            }
        }
    }
    evaluate_data_tables(model);
}

fn eval_formula_cell_with_substitutions(
    base: &GridModel,
    formula_cell: CellRef,
    subs: &[(CellRef, GridValue)],
) -> Option<GridValue> {
    if !base.formulas.contains_key(&formula_cell) {
        return None;
    }
    let mut tmp = base.clone();
    tmp.data_table_formulas.clear();
    for (addr, val) in subs {
        tmp.formulas.remove(addr);
        tmp.cells.set(*addr, val.clone());
    }
    let keys: Vec<CellRef> = tmp.formulas.keys().copied().collect();
    for _ in 0..4 {
        let mut changed = false;
        for addr in &keys {
            if let Some(expr) = tmp.formulas.get(addr).cloned() {
                let next = crate::calc::eval_formula(&tmp, &expr);
                if tmp.get_cell(*addr) != next {
                    tmp.cells.set(*addr, next);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Some(tmp.get_cell(formula_cell))
}

pub fn evaluate_data_tables(model: &mut GridModel) {
    if model.data_table_formulas.is_empty() {
        return;
    }
    let snapshot = model.clone();
    let entries: Vec<(CellRef, String)> = model
        .data_table_formulas
        .iter()
        .map(|(k, v)| (*k, v.clone()))
        .collect();
    for (_anchor, dt_tag) in entries {
        let Some(dt_ref) = extract_attr(&dt_tag, "ref").and_then(RangeRef::parse) else {
            continue;
        };
        let is_2d = matches!(extract_attr(&dt_tag, "dt2D"), Some("1") | Some("true"));
        let is_row = matches!(extract_attr(&dt_tag, "dtr"), Some("1") | Some("true"));
        let r1 = extract_attr(&dt_tag, "r1")
            .map(|s| s.replace('$', ""))
            .and_then(|s| CellRef::parse(&s));
        let r2 = extract_attr(&dt_tag, "r2")
            .map(|s| s.replace('$', ""))
            .and_then(|s| CellRef::parse(&s));

        if is_2d {
            let (Some(r1_cell), Some(r2_cell)) = (r1, r2) else {
                continue;
            };
            if dt_ref.start.row == 0 || dt_ref.start.col == 0 {
                continue;
            }
            let formula_cell = CellRef::new(dt_ref.start.row - 1, dt_ref.start.col - 1);
            for r in dt_ref.start.row..=dt_ref.end.row {
                let col_in = snapshot.get_cell(CellRef::new(r, dt_ref.start.col - 1));
                for c in dt_ref.start.col..=dt_ref.end.col {
                    let row_in = snapshot.get_cell(CellRef::new(dt_ref.start.row - 1, c));
                    if let Some(val) = eval_formula_cell_with_substitutions(
                        &snapshot,
                        formula_cell,
                        &[(r1_cell, row_in), (r2_cell, col_in.clone())],
                    ) {
                        model.cells.set(CellRef::new(r, c), val);
                    }
                }
            }
        } else if is_row {
            let Some(r1_cell) = r1 else {
                continue;
            };
            if dt_ref.start.row == 0 || dt_ref.start.col == 0 {
                continue;
            }
            let formula_cell = CellRef::new(dt_ref.start.row, dt_ref.start.col - 1);
            for c in dt_ref.start.col..=dt_ref.end.col {
                let row_in = snapshot.get_cell(CellRef::new(dt_ref.start.row - 1, c));
                if let Some(val) = eval_formula_cell_with_substitutions(
                    &snapshot,
                    formula_cell,
                    &[(r1_cell, row_in)],
                ) {
                    model.cells.set(CellRef::new(dt_ref.start.row, c), val);
                }
            }
        } else {
            let Some(r1_cell) = r1 else {
                continue;
            };
            if dt_ref.start.row == 0 || dt_ref.start.col == 0 {
                continue;
            }
            let formula_cell = CellRef::new(dt_ref.start.row - 1, dt_ref.start.col);
            for r in dt_ref.start.row..=dt_ref.end.row {
                let col_in = snapshot.get_cell(CellRef::new(r, dt_ref.start.col - 1));
                if let Some(val) = eval_formula_cell_with_substitutions(
                    &snapshot,
                    formula_cell,
                    &[(r1_cell, col_in)],
                ) {
                    model.cells.set(CellRef::new(r, dt_ref.start.col), val);
                }
            }
        }
    }
}

fn inject_pivot_refresh_on_load(bytes: Vec<u8>) -> Vec<u8> {
    let Ok(text) = String::from_utf8(bytes.clone()) else {
        return bytes;
    };
    let Some(pos) = text.find("<pivotCacheDefinition") else {
        return bytes;
    };
    let Some(gt_off) = text[pos..].find('>') else {
        return bytes;
    };
    let open = &text[pos..pos + gt_off];
    if open.contains("refreshOnLoad=") {
        return bytes;
    }
    let ins = pos + "<pivotCacheDefinition".len();
    let mut updated = String::with_capacity(text.len() + 20);
    updated.push_str(&text[..ins]);
    updated.push_str(" refreshOnLoad=\"1\"");
    updated.push_str(&text[ins..]);
    updated.into_bytes()
}

fn load_pivot_package(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    workbook_xml: &str,
    sheet_rels_list: &[SheetRels],
) -> Option<PivotPackage> {
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            let n = archive.by_index(i).ok()?.name().to_string();
            if n.starts_with("xl/pivotTables/") || n.starts_with("xl/pivotCache/") {
                Some(n)
            } else {
                None
            }
        })
        .collect();
    if names.is_empty() {
        return None;
    }
    let mut parts = Vec::with_capacity(names.len());
    for path in names {
        if let Some(raw) = read_zip_bytes(archive, &path) {
            let bytes = if path.contains("pivotCacheDefinition") && !path.ends_with(".rels") {
                inject_pivot_refresh_on_load(raw)
            } else {
                raw
            };
            parts.push(RawZipPart {
                path,
                bytes: Arc::from(bytes),
            });
        }
    }
    let workbook_pivot_caches_xml = workbook_xml.find("<pivotCaches").and_then(|start| {
        let after = &workbook_xml[start..];
        let close = after.find("</pivotCaches>")?;
        Some(after[..close + "</pivotCaches>".len()].to_string())
    });
    let workbook_rels = read_zip_text(archive, "xl/_rels/workbook.xml.rels")
        .map(|rels| {
            split_top_blocks(&rels, "Relationship")
                .into_iter()
                .filter_map(|b| {
                    let rt = extract_attr(b, "Type")?;
                    if !rt.ends_with("/pivotCacheDefinition") {
                        return None;
                    }
                    Some((
                        extract_attr(b, "Id")?.to_string(),
                        xml_unescape(extract_attr(b, "Target")?),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut sheet_rels = BTreeMap::new();
    for (idx, sr) in sheet_rels_list.iter().enumerate() {
        if !sr.pivot_tables.is_empty() {
            sheet_rels.insert(idx, sr.pivot_tables.clone());
        }
    }
    Some(PivotPackage {
        workbook_pivot_caches_xml,
        workbook_rels,
        sheet_rels,
        parts,
    })
}

fn detect_xlsx_loss_warnings(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Vec<String> {
    let mut warnings = Vec::new();
    let has_entry = |a: &mut ZipArchive<Cursor<&[u8]>>, prefix: &str| -> bool {
        (0..a.len()).any(|i| {
            a.by_index(i)
                .ok()
                .map(|f| f.name().starts_with(prefix))
                .unwrap_or(false)
        })
    };
    if has_entry(archive, "xl/pivotTables/") {
        warnings.push("Pivot tables are preserved as pass-through XML (refreshOnLoad=1) and are not recalculated by Arunika.".to_string());
    }
    warnings
}

pub fn import_xlsx_bytes_with_warnings(bytes: &[u8]) -> Result<(GridEngine, Vec<String>), String> {
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|e| format!("[CHECK] invalid xlsx zip: {e}"))?;
    validate_zip_uncompressed_limit(&mut archive)?;

    let workbook_xml = read_zip_text(&mut archive, "xl/workbook.xml")
        .ok_or_else(|| "[CHECK] missing xl/workbook.xml".to_string())?;
    let sheet_entries = parse_sheet_entries(&workbook_xml);
    let print_defs = parse_print_defined_names(&workbook_xml);
    let user_defined_names = parse_user_defined_names(&workbook_xml, &sheet_entries);

    let shared_strings_xml = read_zip_text(&mut archive, "xl/sharedStrings.xml");
    let shared_strings = shared_strings_xml
        .as_deref()
        .map(parse_shared_strings)
        .unwrap_or_default();

    let theme_xml = read_zip_text(&mut archive, "xl/theme/theme1.xml");
    let vba_project_bin = read_zip_bytes(&mut archive, "xl/vbaProject.bin");
    let workbook_code_name = workbook_xml.find("<workbookPr").and_then(|pos| {
        let after = &workbook_xml[pos..];
        let end = after.find('>')?;
        extract_attr(&after[..end], "codeName").map(xml_unescape)
    });
    let theme_palette = parse_theme_palette(theme_xml.as_deref());
    let styles_xml = read_zip_text(&mut archive, "xl/styles.xml");
    let styles = styles_xml
        .as_deref()
        .map(|s| parse_styles_xml(s, &theme_palette))
        .unwrap_or_default();
    let dxfs = styles_xml
        .as_deref()
        .map(parse_dxfs_xml)
        .unwrap_or_default();

    let mut sheet_xmls = Vec::with_capacity(sheet_entries.len());
    let mut sheet_rels_list = Vec::with_capacity(sheet_entries.len());
    for idx in 0..sheet_entries.len() {
        let sheet_num = idx + 1;
        let xml = read_zip_text(&mut archive, &format!("xl/worksheets/sheet{sheet_num}.xml"))
            .unwrap_or_default();
        let rels = read_zip_text(
            &mut archive,
            &format!("xl/worksheets/_rels/sheet{sheet_num}.xml.rels"),
        )
        .map(|s| parse_sheet_rels(&s))
        .unwrap_or_default();
        sheet_xmls.push(xml);
        sheet_rels_list.push(rels);
    }

    let warnings = detect_xlsx_loss_warnings(&mut archive);
    let pivot_package = load_pivot_package(&mut archive, &workbook_xml, &sheet_rels_list);

    let mut eng = GridEngine::new(&sheet_entries[0].0, 20, 8);
    eng.model.hidden = sheet_entries[0].1;
    eng.model.theme_xml = theme_xml.map(Arc::from);
    eng.model.vba_project_bin = vba_project_bin.map(Arc::from);
    eng.model.workbook_code_name = workbook_code_name;
    eng.model.pivot_package = pivot_package.map(Arc::new);
    if let Some((pa, pt)) = print_defs.get(&0) {
        eng.model.print_area = pa.clone();
        eng.model.print_titles = pt.clone();
    }
    if let Some(names) = user_defined_names.get(&0) {
        for (k, v) in names {
            eng.model.named_ranges.insert(k.clone(), *v);
        }
    }
    for cm_path in &sheet_rels_list[0].comments {
        if let Some(cm_xml) = read_zip_text(&mut archive, cm_path) {
            eng.model.comments.extend(parse_comments_xml(&cm_xml));
        }
    }
    for tbl_path in &sheet_rels_list[0].tables {
        if let Some(tbl_xml) = read_zip_text(&mut archive, tbl_path) {
            if let Some(tbl) = parse_table_xml(&tbl_xml) {
                eng.model.tables.push(tbl);
            }
        }
    }
    let charts0 = load_charts_from_drawings(&mut archive, &sheet_rels_list[0].drawings, &sheet_entries);
    if !charts0.is_empty() {
        eng.model.charts.extend(charts0);
    }
    let imgs0 = load_images_from_drawings(&mut archive, &sheet_rels_list[0].drawings);
    if !imgs0.is_empty() {
        eng.model.embedded_images.extend(imgs0);
    }
    if !sheet_xmls[0].is_empty() {
        eng.model
            .cond_formats
            .extend(parse_cond_formats_xml(&sheet_xmls[0], &dxfs));
        populate_sheet_from_xml(
            &mut eng.model,
            &sheet_xmls[0],
            &shared_strings,
            &styles,
            &sheet_rels_list[0].hyperlinks,
        );
    }

    for (idx, (name, hidden)) in sheet_entries.iter().enumerate().skip(1) {
        eng.add_sheet(name, 20, 8);
        eng.model.hidden = *hidden;
        if let Some((pa, pt)) = print_defs.get(&idx) {
            eng.model.print_area = pa.clone();
            eng.model.print_titles = pt.clone();
        }
        if let Some(names) = user_defined_names.get(&idx) {
            for (k, v) in names {
                eng.model.named_ranges.insert(k.clone(), *v);
            }
        }
        for cm_path in &sheet_rels_list[idx].comments {
            if let Some(cm_xml) = read_zip_text(&mut archive, cm_path) {
                eng.model.comments.extend(parse_comments_xml(&cm_xml));
            }
        }
        for tbl_path in &sheet_rels_list[idx].tables {
            if let Some(tbl_xml) = read_zip_text(&mut archive, tbl_path) {
                if let Some(tbl) = parse_table_xml(&tbl_xml) {
                    eng.model.tables.push(tbl);
                }
            }
        }
        let charts_i =
            load_charts_from_drawings(&mut archive, &sheet_rels_list[idx].drawings, &sheet_entries);
        if !charts_i.is_empty() {
            eng.model.charts.extend(charts_i);
        }
        let imgs_i = load_images_from_drawings(&mut archive, &sheet_rels_list[idx].drawings);
        if !imgs_i.is_empty() {
            eng.model.embedded_images.extend(imgs_i);
        }
        if !sheet_xmls[idx].is_empty() {
            eng.model
                .cond_formats
                .extend(parse_cond_formats_xml(&sheet_xmls[idx], &dxfs));
            populate_sheet_from_xml(
                &mut eng.model,
                &sheet_xmls[idx],
                &shared_strings,
                &styles,
                &sheet_rels_list[idx].hyperlinks,
            );
        }
    }

    if sheet_entries.len() > 1 {
        let _ = eng.switch_sheet(&sheet_entries[0].0);
    }
    Ok((eng, warnings))
}

pub fn import_xlsx_bytes(bytes: &[u8]) -> Result<GridEngine, String> {
    import_xlsx_bytes_with_warnings(bytes).map(|(eng, _)| eng)
}
