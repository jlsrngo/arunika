use arunika_grid::{
    export_workbook_xlsx_bytes, import_xlsx_bytes_with_warnings, CellRef, ChartType,
    CondFormatRule, DataValidationKind, GridEngine, GridValue, RangeRef, ThemeColorRef,
};
use std::path::PathBuf;
use std::process::Command;

#[test]
fn xlsx_roundtrip_fidelity_and_col_width_report() {
    let fixtures_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generated");
    if !fixtures_dir.exists() {
        eprintln!("SKIP: generated fixtures not present");
        return;
    }
    let out_dir =
        std::env::temp_dir().join(format!("arunika_rt_audit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();

    for entry in std::fs::read_dir(&fixtures_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("xlsx") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let bytes = std::fs::read(&path).unwrap();
        let (eng, warnings) = import_xlsx_bytes_with_warnings(&bytes).unwrap();
        assert!(
            warnings.is_empty(),
            "unexpected warning for preserved fixture `{stem}`: {warnings:?}"
        );
        match stem {
            "defined_names" => {
                assert_eq!(
                    eng.model.named_ranges.get("MyRange"),
                    Some(&RangeRef::parse("A1:A2").unwrap())
                );
                assert_eq!(eng.get_cell(CellRef::new(0, 1)), GridValue::Number(30.0));
            }
            "comments" => {
                let cm = eng.model.comments.get(&CellRef::new(0, 0)).unwrap();
                assert_eq!(cm.author, "Auditor");
                assert_eq!(cm.text, "Check Q4 accrual");
            }
            "data_validation" => {
                assert_eq!(eng.model.validations.len(), 2);
                assert_eq!(eng.model.validations[0].kind, DataValidationKind::List);
                assert_eq!(eng.model.validations[1].kind, DataValidationKind::Whole);
                assert_eq!(eng.model.validations[1].formula2.as_deref(), Some("100"));
            }
            "table" => {
                assert_eq!(eng.model.tables.len(), 1);
                assert_eq!(eng.model.tables[0].name, "SalesTable");
                assert_eq!(eng.model.tables[0].range, RangeRef::parse("A1:C3").unwrap());
                assert!(eng.model.tables[0].banded_rows);
            }
            "conditional_formatting" => {
                assert_eq!(eng.model.cond_formats.len(), 3);
                assert!(matches!(
                    &eng.model.cond_formats[0].rule,
                    CondFormatRule::CellIs { .. }
                ));
                assert!(matches!(
                    &eng.model.cond_formats[1].rule,
                    CondFormatRule::ColorScale { .. }
                ));
                assert!(matches!(
                    &eng.model.cond_formats[2].rule,
                    CondFormatRule::Expression { .. }
                ));
            }
            "charts" => {
                assert_eq!(eng.model.charts.len(), 2);
                assert_eq!(eng.model.charts[0].title, "Monthly Sales");
                assert_eq!(eng.model.charts[0].chart_type, ChartType::Column);
                assert_eq!(eng.model.charts[1].title, "Monthly Cost");
                assert_eq!(eng.model.charts[1].chart_type, ChartType::Line);
            }
            "array_formula" => {
                assert_eq!(
                    eng.model.array_formulas.get(&CellRef::new(0, 2)),
                    Some(&RangeRef::parse("C1:C2").unwrap())
                );
            }
            "rich_text" => {
                assert!(eng.model.rich_text.contains_key(&CellRef::new(0, 0)));
                assert_eq!(
                    eng.get_cell(CellRef::new(0, 0)).as_display_string(),
                    "Bold and Italic"
                );
            }
            "theme_color_fonts" => {
                assert!(eng.model.theme_xml.is_some());
                let st = eng.model.get_style(CellRef::new(0, 0)).unwrap();
                assert_eq!(st.font_color_hex.as_deref(), Some("4F81BD"));
                assert_eq!(
                    st.font_color_theme,
                    Some(ThemeColorRef {
                        theme: 4,
                        tint: None
                    })
                );
                assert_eq!(st.fill_hex.as_deref(), Some("F7F6F0"));
                assert_eq!(
                    st.fill_theme,
                    Some(ThemeColorRef {
                        theme: 2,
                        tint: Some("0.5".to_string())
                    })
                );
            }
            _ => {}
        }
        let rt_bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
        std::fs::write(out_dir.join(path.file_name().unwrap()), rt_bytes).unwrap();
    }

    let py_bin = ["python3", "python"].into_iter().find(|bin| {
        Command::new(bin)
            .args(["-c", "import openpyxl"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    });
    if let Some(bin) = py_bin {
        let script =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audit_roundtrip.py");
        let output = Command::new(bin)
            .arg(&script)
            .arg(&fixtures_dir)
            .arg(&out_dir)
            .output()
            .unwrap();
        print!("{}", String::from_utf8_lossy(&output.stdout));
        if !output.status.success() {
            eprintln!("{}", String::from_utf8_lossy(&output.stderr));
        }
        assert!(output.status.success());

        let mut w_eng = GridEngine::new("Widths", 3, 5);
        w_eng.resize_column(0, 100.0);
        w_eng.resize_column(1, 210.0);
        w_eng.resize_column(2, 300.0);
        let w_bytes = export_workbook_xlsx_bytes(&w_eng.all_sheets()).unwrap();
        let w_path = out_dir.join("_widths.xlsx");
        std::fs::write(&w_path, w_bytes).unwrap();
        let py = Command::new(bin)
            .args([
                "-c",
                "import sys; from openpyxl import load_workbook; ws=load_workbook(sys.argv[1]).active; print('WIDTHS:', [(c, ws.column_dimensions[c].width) for c in ['A','B','C']])",
            ])
            .arg(&w_path)
            .output()
            .unwrap();
        print!("{}", String::from_utf8_lossy(&py.stdout));
        assert!(py.status.success());
    } else {
        eprintln!("SKIP: python with openpyxl not installed on this machine");
    }

    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn detects_warnings_for_unpreserved_ooxml_parts() {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default();
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><sheets><sheet name=\"S1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>").unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        z.write_all(b"<worksheet><sheetData/></worksheet>").unwrap();
        z.start_file("xl/pivotTables/pivotTable1.xml", opts).unwrap();
        z.write_all(b"<pivotTableDefinition/>").unwrap();
        z.start_file("xl/vbaProject.bin", opts).unwrap();
        z.write_all(b"stub").unwrap();
        z.finish().unwrap();
    }
    let (_, warnings) = import_xlsx_bytes_with_warnings(&buf.into_inner()).unwrap();
    assert!(warnings.iter().any(|w| w.contains("Pivot tables")));
}

#[test]
fn indexed_colors_resolve_standard_and_custom_palette() {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default();
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><sheets><sheet name=\"S1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>").unwrap();
        z.start_file("xl/styles.xml", opts).unwrap();
        z.write_all(
            br#"<styleSheet>
<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><sz val="11"/><name val="Calibri"/><color indexed="10"/></font></fonts>
<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor indexed="12"/></patternFill></fill></fills>
<borders count="1"><border><left/><right/><top/><bottom/></border></borders>
<cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="0"/></cellXfs>
<colors><indexedColors>
<rgbColor rgb="00000000"/><rgbColor rgb="00FFFFFF"/><rgbColor rgb="00FF0000"/><rgbColor rgb="0000FF00"/>
<rgbColor rgb="000000FF"/><rgbColor rgb="00FFFF00"/><rgbColor rgb="00FF00FF"/><rgbColor rgb="0000FFFF"/>
<rgbColor rgb="00000000"/><rgbColor rgb="00FFFFFF"/><rgbColor rgb="00AA1122"/><rgbColor rgb="0000FF00"/>
<rgbColor rgb="001122CC"/>
</indexedColors></colors>
</styleSheet>"#,
        )
        .unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        z.write_all(br#"<worksheet><sheetData><row r="1"><c r="A1" s="1"><v>42</v></c></row></sheetData></worksheet>"#)
            .unwrap();
        z.finish().unwrap();
    }
    let (eng, warnings) = import_xlsx_bytes_with_warnings(&buf.into_inner()).unwrap();
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let st = eng.model.get_style(CellRef::new(0, 0)).unwrap();
    assert_eq!(st.font_color_hex.as_deref(), Some("AA1122"));
    assert_eq!(st.fill_hex.as_deref(), Some("1122CC"));

    let mut buf2 = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf2);
        let opts = zip::write::FileOptions::default();
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><sheets><sheet name=\"S1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>").unwrap();
        z.start_file("xl/styles.xml", opts).unwrap();
        z.write_all(
            br#"<styleSheet>
<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><sz val="11"/><name val="Calibri"/><color indexed="10"/></font></fonts>
<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
<borders count="1"><border><left/><right/><top/><bottom/></border></borders>
<cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0"/></cellXfs>
</styleSheet>"#,
        )
        .unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        z.write_all(br#"<worksheet><sheetData><row r="1"><c r="A1" s="1"><v>7</v></c></row></sheetData></worksheet>"#)
            .unwrap();
        z.finish().unwrap();
    }
    let (eng2, w2) = import_xlsx_bytes_with_warnings(&buf2.into_inner()).unwrap();
    assert!(w2.is_empty());
    let st2 = eng2.model.get_style(CellRef::new(0, 0)).unwrap();
    assert_eq!(st2.font_color_hex.as_deref(), Some("FF0000"));
}

#[test]
fn datatable_formula_passes_through_xlsx_roundtrip() {
    use std::io::{Read, Write};
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default();
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><sheets><sheet name=\"WhatIf\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>").unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        z.write_all(
            br#"<worksheet><sheetData><row r="2"><c r="B2"><f t="dataTable" ref="B2:D5" r1="A1" dt2D="1"/><v>123</v></c></row></sheetData></worksheet>"#,
        )
        .unwrap();
        z.finish().unwrap();
    }
    let (eng, warnings) = import_xlsx_bytes_with_warnings(&buf.into_inner()).unwrap();
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let addr = CellRef::new(1, 1);
    assert_eq!(eng.get_cell(addr), GridValue::Number(123.0));
    assert_eq!(
        eng.model.data_table_formulas.get(&addr).map(String::as_str),
        Some(r#"<f t="dataTable" ref="B2:D5" r1="A1" dt2D="1"/>"#)
    );
    let rt = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut arch = zip::ZipArchive::new(std::io::Cursor::new(rt)).unwrap();
    let mut sheet_xml = String::new();
    arch.by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut sheet_xml)
        .unwrap();
    assert!(sheet_xml.contains(r#"<f t="dataTable" ref="B2:D5" r1="A1" dt2D="1"/><v>123</v>"#));
}

#[test]
fn embedded_image_media_passes_through_xlsx_roundtrip() {
    use std::io::{Read, Write};
    let png_bytes: Vec<u8> = vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82];
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default();
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><sheets><sheet name=\"Logo\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>").unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        z.write_all(b"<worksheet><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Report</t></is></c></row></sheetData><drawing r:id=\"rId1\"/></worksheet>").unwrap();
        z.start_file("xl/worksheets/_rels/sheet1.xml.rels", opts).unwrap();
        z.write_all(b"<Relationships><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing1.xml\"/></Relationships>").unwrap();
        z.start_file("xl/drawings/drawing1.xml", opts).unwrap();
        z.write_all(
            br#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="952500" cy="952500"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="Logo"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId7"/></xdr:blipFill><xdr:spPr/></xdr:pic><xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>"#,
        )
        .unwrap();
        z.start_file("xl/drawings/_rels/drawing1.xml.rels", opts).unwrap();
        z.write_all(b"<Relationships><Relationship Id=\"rId7\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.png\"/></Relationships>").unwrap();
        z.start_file("xl/media/image1.png", opts).unwrap();
        z.write_all(&png_bytes).unwrap();
        z.finish().unwrap();
    }
    let (eng, warnings) = import_xlsx_bytes_with_warnings(&buf.into_inner()).unwrap();
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(eng.model.embedded_images.len(), 1);
    assert_eq!(eng.model.embedded_images[0].media_ext, "png");
    assert_eq!(eng.model.embedded_images[0].bytes.as_ref(), png_bytes.as_slice());

    let rt = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut arch = zip::ZipArchive::new(std::io::Cursor::new(rt)).unwrap();
    let mut rt_png = Vec::new();
    arch.by_name("xl/media/image1.png")
        .unwrap()
        .read_to_end(&mut rt_png)
        .unwrap();
    assert_eq!(rt_png, png_bytes);

    let mut ct = String::new();
    arch.by_name("[Content_Types].xml")
        .unwrap()
        .read_to_string(&mut ct)
        .unwrap();
    assert!(ct.contains("Extension=\"png\" ContentType=\"image/png\""));

    let mut draw_rels = String::new();
    arch.by_name("xl/drawings/_rels/drawing1.xml.rels")
        .unwrap()
        .read_to_string(&mut draw_rels)
        .unwrap();
    assert!(draw_rels.contains("Target=\"../media/image1.png\""));
}

#[test]
fn vba_project_xlsm_passes_through_with_codenames_and_content_types() {
    use std::io::{Read, Write};
    let fake_vba: Vec<u8> = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1MACRO_STUB".to_vec();
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default();
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><workbookPr codeName=\"ThisWorkbook\"/><sheets><sheet name=\"Macros\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>").unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        z.write_all(b"<worksheet><sheetPr codeName=\"Sheet1\"/><sheetData><row r=\"1\"><c r=\"A1\"><v>99</v></c></row></sheetData></worksheet>").unwrap();
        z.start_file("xl/vbaProject.bin", opts).unwrap();
        z.write_all(&fake_vba).unwrap();
        z.finish().unwrap();
    }
    let (eng, warnings) = import_xlsx_bytes_with_warnings(&buf.into_inner()).unwrap();
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(eng.model.vba_project_bin.as_deref(), Some(fake_vba.as_slice()));
    assert_eq!(eng.model.workbook_code_name.as_deref(), Some("ThisWorkbook"));
    assert_eq!(eng.model.sheet_code_name.as_deref(), Some("Sheet1"));

    let rt = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut arch = zip::ZipArchive::new(std::io::Cursor::new(rt)).unwrap();
    let mut rt_vba = Vec::new();
    arch.by_name("xl/vbaProject.bin")
        .unwrap()
        .read_to_end(&mut rt_vba)
        .unwrap();
    assert_eq!(rt_vba, fake_vba);

    let mut ct = String::new();
    arch.by_name("[Content_Types].xml").unwrap().read_to_string(&mut ct).unwrap();
    assert!(ct.contains("macroEnabled.main+xml"));
    assert!(ct.contains("application/vnd.ms-office.vbaProject"));

    let mut wb = String::new();
    arch.by_name("xl/workbook.xml").unwrap().read_to_string(&mut wb).unwrap();
    assert!(wb.contains("codeName=\"ThisWorkbook\""));

    let mut s1 = String::new();
    arch.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
    assert!(s1.contains("codeName=\"Sheet1\""));

    let mut wb_rels = String::new();
    arch.by_name("xl/_rels/workbook.xml.rels").unwrap().read_to_string(&mut wb_rels).unwrap();
    assert!(wb_rels.contains("relationships/vbaProject"));
}

#[test]
fn pivot_table_and_cache_pass_through_with_refresh_on_load() {
    use std::io::{Read, Write};
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default();
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><sheets><sheet name=\"Summary\" sheetId=\"1\" r:id=\"rId1\"/></sheets><pivotCaches><pivotCache cacheId=\"7\" r:id=\"rId9\"/></pivotCaches></workbook>").unwrap();
        z.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
        z.write_all(b"<Relationships><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition\" Target=\"pivotCache/pivotCacheDefinition1.xml\"/></Relationships>").unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        z.write_all(b"<worksheet><sheetData><row r=\"1\"><c r=\"A1\"><v>10</v></c></row></sheetData></worksheet>").unwrap();
        z.start_file("xl/worksheets/_rels/sheet1.xml.rels", opts).unwrap();
        z.write_all(b"<Relationships><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotTable\" Target=\"../pivotTables/pivotTable1.xml\"/></Relationships>").unwrap();
        z.start_file("xl/pivotTables/pivotTable1.xml", opts).unwrap();
        z.write_all(b"<pivotTableDefinition name=\"SalesPivot\" cacheId=\"7\"/>").unwrap();
        z.start_file("xl/pivotTables/_rels/pivotTable1.xml.rels", opts).unwrap();
        z.write_all(b"<Relationships><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition\" Target=\"../pivotCache/pivotCacheDefinition1.xml\"/></Relationships>").unwrap();
        z.start_file("xl/pivotCache/pivotCacheDefinition1.xml", opts).unwrap();
        z.write_all(b"<pivotCacheDefinition recordCount=\"1\"/>").unwrap();
        z.start_file("xl/pivotCache/pivotCacheRecords1.xml", opts).unwrap();
        z.write_all(b"<pivotCacheRecords count=\"1\"/>").unwrap();
        z.finish().unwrap();
    }
    let (eng, warnings) = import_xlsx_bytes_with_warnings(&buf.into_inner()).unwrap();
    assert!(warnings.iter().any(|w| w.contains("pass-through XML") && w.contains("refreshOnLoad=1")));
    assert_eq!(eng.model.pivot_package.as_ref().unwrap().parts.len(), 4);

    let rt = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut arch = zip::ZipArchive::new(std::io::Cursor::new(rt)).unwrap();
    let mut pcd = String::new();
    arch.by_name("xl/pivotCache/pivotCacheDefinition1.xml").unwrap().read_to_string(&mut pcd).unwrap();
    assert!(pcd.contains("refreshOnLoad=\"1\""));

    let mut pt = String::new();
    arch.by_name("xl/pivotTables/pivotTable1.xml").unwrap().read_to_string(&mut pt).unwrap();
    assert!(pt.contains("name=\"SalesPivot\""));

    let mut ct = String::new();
    arch.by_name("[Content_Types].xml").unwrap().read_to_string(&mut ct).unwrap();
    assert!(ct.contains("spreadsheetml.pivotTable+xml"));
    assert!(ct.contains("spreadsheetml.pivotCacheDefinition+xml"));
    assert!(ct.contains("spreadsheetml.pivotCacheRecords+xml"));

    let mut wb = String::new();
    arch.by_name("xl/workbook.xml").unwrap().read_to_string(&mut wb).unwrap();
    assert!(wb.contains("<pivotCaches>"));
    let mut wb_rels = String::new();
    arch.by_name("xl/_rels/workbook.xml.rels").unwrap().read_to_string(&mut wb_rels).unwrap();
    assert!(wb_rels.contains("pivotCache/pivotCacheDefinition1.xml"));
    let new_rid = wb_rels
        .split("Relationship ")
        .find(|s| s.contains("pivotCacheDefinition1.xml"))
        .and_then(|s| s.split("Id=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .unwrap();
    assert!(wb.contains(&format!("r:id=\"{new_rid}\"")));

    let mut s1_rels = String::new();
    arch.by_name("xl/worksheets/_rels/sheet1.xml.rels").unwrap().read_to_string(&mut s1_rels).unwrap();
    assert!(s1_rels.contains("relationships/pivotTable"));
}

#[test]
fn arc_heavy_blobs_share_allocations_on_clone_and_zip_bomb_is_rejected() {
    use std::io::Write;
    let mut eng = GridEngine::new("Heavy", 5, 3);
    eng.model.vba_project_bin = Some(std::sync::Arc::from(vec![1u8; 4096]));
    eng.model.theme_xml = Some(std::sync::Arc::from("<a:theme/>"));
    let cloned = eng.model.clone();
    assert!(std::sync::Arc::ptr_eq(
        eng.model.vba_project_bin.as_ref().unwrap(),
        cloned.vba_project_bin.as_ref().unwrap()
    ));
    assert!(std::sync::Arc::ptr_eq(
        eng.model.theme_xml.as_ref().unwrap(),
        cloned.theme_xml.as_ref().unwrap()
    ));

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        z.start_file("xl/workbook.xml", opts).unwrap();
        z.write_all(b"<workbook><sheets><sheet name=\"S1\" sheetId=\"1\"/></sheets></workbook>").unwrap();
        z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        let chunk = vec![b' '; 1024 * 1024];
        for _ in 0..65 {
            z.write_all(&chunk).unwrap();
        }
        z.finish().unwrap();
    }
    let err = import_xlsx_bytes_with_warnings(&buf.into_inner()).unwrap_err();
    assert!(err.contains("exceeds safe size limit"), "got: {err}");
}
