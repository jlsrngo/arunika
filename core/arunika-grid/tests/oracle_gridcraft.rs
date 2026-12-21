use arunika_grid::{
    apply_ir, col_to_letters, export_workbook_xlsx_bytes, letters_to_col, parse_a1_prefix,
    BorderStyle, CellRef, CellStore, ChartType, CondOperator, DataValidationKind, GridEngine,
    GridIrAction, GridValue, PageOrientation, RangeRef, Selection, TextAlign, MAX_COLS, MAX_ROWS,
};

#[test]
fn oracle_address_bounds_and_a1_conversion() {
    assert_eq!(MAX_ROWS, 1_048_576);
    assert_eq!(MAX_COLS, 16_384);

    assert_eq!(col_to_letters(0), "A");
    assert_eq!(col_to_letters(25), "Z");
    assert_eq!(col_to_letters(26), "AA");
    assert_eq!(col_to_letters(701), "ZZ");
    assert_eq!(col_to_letters(702), "AAA");
    assert_eq!(col_to_letters(MAX_COLS - 1), "XFD");

    assert_eq!(letters_to_col("A"), Some(0));
    assert_eq!(letters_to_col("xfd"), Some(MAX_COLS - 1));
    assert_eq!(letters_to_col("XFE"), None);
    assert_eq!(letters_to_col("AAAA"), None);

    let max_cell = CellRef::parse("XFD1048576").unwrap();
    assert_eq!(max_cell, CellRef::new(MAX_ROWS - 1, MAX_COLS - 1));
    assert_eq!(max_cell.a1(), "XFD1048576");
    assert!(max_cell.offset(1, 0).is_none());
    assert!(max_cell.offset(0, 1).is_none());
    assert_eq!(max_cell.offset_clamped(5, 5), max_cell);
    assert!(CellRef::new(0, 0).offset(-1, 0).is_none());
    assert_eq!(CellRef::new(0, 0).offset_clamped(-5, -5), CellRef::new(0, 0));

    assert!(CellRef::parse("XFE1").is_none());
    assert!(CellRef::parse("A1048577").is_none());
    assert!(CellRef::parse("A0").is_none());

    let (col, row, col_abs, row_abs, rest) = parse_a1_prefix("$C$42+1").unwrap();
    assert_eq!((col, row, col_abs, row_abs, rest), (2, 41, true, true, "+1"));
}

#[test]
fn oracle_range_normalization_and_bounds() {
    let reversed = RangeRef::parse("D5:B2").unwrap();
    assert_eq!(reversed.a1(), "B2:D5");
    assert_eq!(reversed.height(), 4);
    assert_eq!(reversed.width(), 3);
    assert_eq!(reversed.count(), 12);

    let all = RangeRef::all();
    assert_eq!(all.height(), MAX_ROWS);
    assert_eq!(all.width(), MAX_COLS);
    assert_eq!(all.count(), MAX_ROWS as u64 * MAX_COLS as u64);
}

#[test]
fn oracle_cow_store_64_row_band_boundary() {
    let mut store = CellStore::new();
    store.set(CellRef::new(63, 2), GridValue::from_input("Band0End"));
    store.set(CellRef::new(64, 2), GridValue::from_input("Band1Start"));
    assert_eq!(store.len(), 2);

    let cloned = store.clone();
    store.set(CellRef::new(63, 2), GridValue::Empty);
    assert_eq!(store.len(), 1);
    assert!(store.get(CellRef::new(63, 2)).is_none());
    assert_eq!(cloned.len(), 2);
    assert_eq!(
        cloned.get(CellRef::new(63, 2)),
        Some(&GridValue::from_input("Band0End"))
    );
}

#[test]
fn oracle_row_col_insert_and_remove_shifts_bands() {
    let mut eng = GridEngine::new("Bands", 150, 10);
    eng.set_cell(CellRef::new(63, 2), GridValue::from_input("Band0End"));
    eng.set_cell(CellRef::new(64, 2), GridValue::from_input("Band1Start"));

    apply_ir(&mut eng, &[GridIrAction::AddRow { at: Some(1) }]).unwrap();
    assert_eq!(eng.model.row_count, 151);
    assert_eq!(eng.get_cell(CellRef::new(64, 2)), GridValue::from_input("Band0End"));
    assert_eq!(eng.get_cell(CellRef::new(65, 2)), GridValue::from_input("Band1Start"));

    apply_ir(&mut eng, &[GridIrAction::RemoveRow { index: 1 }]).unwrap();
    assert_eq!(eng.model.row_count, 150);
    assert_eq!(eng.get_cell(CellRef::new(63, 2)), GridValue::from_input("Band0End"));
    assert_eq!(eng.get_cell(CellRef::new(64, 2)), GridValue::from_input("Band1Start"));

    eng.set_cell(CellRef::new(0, 1), GridValue::from_input("ColB"));
    apply_ir(&mut eng, &[GridIrAction::AddColumn { at: Some(1) }]).unwrap();
    assert_eq!(eng.get_cell(CellRef::new(0, 2)), GridValue::from_input("ColB"));
    apply_ir(&mut eng, &[GridIrAction::RemoveColumn { index: 1 }]).unwrap();
    assert_eq!(eng.get_cell(CellRef::new(0, 1)), GridValue::from_input("ColB"));
}

#[test]
fn oracle_selection_navigation_and_clamping() {
    let mut sel = Selection::at(CellRef::new(0, 0));
    sel.move_by(-5, -5, 150, 10, false);
    assert_eq!(sel.active, CellRef::new(0, 0));
    sel.move_by(2, 2, 150, 10, true);
    assert_eq!(sel.a1(), "A1:C3");

    let row_sel = Selection::select_row(2, 10);
    assert_eq!(row_sel.a1(), "A3:J3");
    let col_sel = Selection::select_col(1, 5);
    assert_eq!(col_sel.a1(), "B1:B5");
}

#[test]
fn oracle_undo_redo_snapshot_isolation() {
    let mut eng = GridEngine::new("Undo", 20, 5);
    eng.set_cell(CellRef::new(0, 0), GridValue::from_input("First"));
    eng.set_cell(CellRef::new(1, 0), GridValue::from_input("Second"));

    assert!(eng.undo());
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::Empty);
    assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::from_input("First"));
    assert!(eng.redo());
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::from_input("Second"));
}

#[test]
fn oracle_formula_evaluation_and_error_codes() {
    let mut eng = GridEngine::new("Calc", 10, 5);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["10".to_string(), "20".to_string()],
                    vec!["30".to_string(), "40".to_string()],
                ],
            },
            GridIrAction::SetCell {
                cell: "C1".to_string(),
                value: "=SUM(A1:B2)".to_string(),
            },
            GridIrAction::SetCell {
                cell: "C2".to_string(),
                value: "=IF(AVERAGE(A1:B2)>=25, UPPER(\"pass\"), \"fail\")".to_string(),
            },
            GridIrAction::SetCell {
                cell: "C3".to_string(),
                value: "=1/0".to_string(),
            },
            GridIrAction::SetCell {
                cell: "D1".to_string(),
                value: "=D2+1".to_string(),
            },
            GridIrAction::SetCell {
                cell: "D2".to_string(),
                value: "=D1+1".to_string(),
            },
        ],
    )
    .unwrap();

    assert_eq!(eng.get_cell(CellRef::new(0, 2)), GridValue::Number(100.0));
    assert_eq!(eng.get_cell(CellRef::new(1, 2)).as_display_string(), "PASS");
    assert_eq!(eng.get_cell(CellRef::new(2, 2)).as_display_string(), "#DIV/0!");
    assert_eq!(eng.get_cell(CellRef::new(0, 3)).as_display_string(), "#CIRC!");
}

#[test]
fn oracle_sort_range_fill_series_and_csv() {
    let mut eng = GridEngine::new("Data", 10, 3);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::FillSeries {
                range: "A1:A3".to_string(),
                start: 100.0,
                step: Some(50.0),
            },
            GridIrAction::SetRange {
                start: "B1".to_string(),
                values: vec![
                    vec!["Zebra".to_string()],
                    vec!["Alpha".to_string()],
                    vec!["Mango".to_string()],
                ],
            },
            GridIrAction::SortRange {
                range: "A1:B3".to_string(),
                key_col: 1,
                ascending: Some(true),
            },
        ],
    )
    .unwrap();

    assert_eq!(eng.model.to_csv(), "150,Alpha\n200,Mango\n100,Zebra");
}

#[test]
fn oracle_style_merge_freeze_and_xlsx_ooxml() {
    let mut eng = GridEngine::new("Styled", 10, 5);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["Item".to_string(), "Total".to_string()],
                    vec!["Kopi".to_string(), "=10000*2".to_string()],
                ],
            },
            GridIrAction::SetStyle {
                range: "A1:B1".to_string(),
                fill: Some("#CF6613".to_string()),
                font_color: Some("#FFFFFF".to_string()),
                bold: Some(true),
                italic: Some(false),
                underline: None,
                font_family: None,
                font_size: None,
                wrap_text: None,
                indent: None,
                align: Some(TextAlign::Center),
                border: Some(BorderStyle::Thin),
                border_color: Some("#222222".to_string()),
                num_fmt: Some("#,##0".to_string()),
            },
            GridIrAction::MergeCells {
                range: "A4:B4".to_string(),
            },
            GridIrAction::FreezePanes {
                cell: Some("A2".to_string()),
            },
        ],
    )
    .unwrap();

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

    let mut styles_xml = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("xl/styles.xml").unwrap(), &mut styles_xml)
        .unwrap();
    assert!(styles_xml.contains("FFCF6613"));
    assert!(styles_xml.contains("FFFFFFFF"));
    assert!(styles_xml.contains("FF222222"));
    assert!(styles_xml.contains("#,##0"));

    let mut sheet1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
        &mut sheet1,
    )
    .unwrap();
    assert!(sheet1.contains("<f>10000*2</f><v>20000</v>"));
    assert!(sheet1.contains("<mergeCell ref=\"A4:B4\"/>"));
    assert!(sheet1.contains("state=\"frozen\""));
}

#[test]
fn oracle_multisheet_workbook_add_switch_and_xlsx() {
    let mut eng = GridEngine::new("Summary", 10, 4);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetCell {
                cell: "A1".to_string(),
                value: "Main".to_string(),
            },
            GridIrAction::AddSheet {
                name: "Detail".to_string(),
                row_count: Some(5),
                col_count: Some(2),
            },
            GridIrAction::SetCell {
                cell: "A1".to_string(),
                value: "Sub".to_string(),
            },
            GridIrAction::SetStyle {
                range: "A1:A1".to_string(),
                fill: Some("#112233".to_string()),
                font_color: Some("#FFFFFF".to_string()),
                bold: Some(true),
                italic: None,
                underline: None,
                font_family: None,
                font_size: None,
                wrap_text: None,
                indent: None,
                align: None,
                border: None,
                border_color: None,
                num_fmt: None,
            },
            GridIrAction::SetCondFormat {
                range: "A2:A2".to_string(),
                kind: "cell_is".to_string(),
                operator: Some(CondOperator::Gt),
                value: Some("10".to_string()),
                fill: Some("#00FF00".to_string()),
                font_color: None,
                bold: Some(true),
                color: None,
                min_color: None,
                mid_color: None,
                max_color: None,
            },
            GridIrAction::SwitchSheet {
                name: "Summary".to_string(),
            },
        ],
    )
    .unwrap();

    assert_eq!(eng.sheet_count(), 2);
    assert_eq!(eng.get_cell(CellRef::new(0, 0)).as_display_string(), "Main");

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert!(archive.by_name("xl/worksheets/sheet1.xml").is_ok());

    let mut sheet2 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/worksheets/sheet2.xml").unwrap(),
        &mut sheet2,
    )
    .unwrap();
    assert!(sheet2.contains("s=\"1\""));
    assert!(sheet2.contains("dxfId=\"0\""));

    let mut styles_xml = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("xl/styles.xml").unwrap(), &mut styles_xml)
        .unwrap();
    assert!(styles_xml.contains("FF112233"));
    assert!(styles_xml.contains("FF00FF00"));
}

#[test]
fn oracle_numfmt_display_and_text_function() {
    let mut eng = GridEngine::new("NumFmt", 10, 4);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["1250000".to_string(), "0.185".to_string(), "45292".to_string()],
                    vec![
                        "=TEXT(A1, \"#,##0.00\")".to_string(),
                        "=TEXT(B1, \"0.0%\")".to_string(),
                        "=TEXT(C1, \"dd/mm/yyyy\")".to_string(),
                    ],
                ],
            },
            GridIrAction::SetStyle {
                range: "A1:A1".to_string(),
                fill: None,
                font_color: None,
                bold: None,
                italic: None,
                underline: None,
                font_family: None,
                font_size: None,
                wrap_text: None,
                indent: None,
                align: None,
                border: None,
                border_color: None,
                num_fmt: Some("\"Rp \"#,##0".to_string()),
            },
        ],
    )
    .unwrap();

    assert_eq!(eng.model.display_cell(CellRef::new(0, 0)), "Rp 1,250,000");
    assert_eq!(eng.model.display_cell(CellRef::new(1, 0)), "1,250,000.00");
    assert_eq!(eng.model.display_cell(CellRef::new(1, 1)), "18.5%");
    assert_eq!(eng.model.display_cell(CellRef::new(1, 2)), "01/01/2024");
}

#[test]
fn oracle_lookup_conditional_and_text_functions() {
    let mut eng = GridEngine::new("Lookup", 12, 6);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["SKU".to_string(), "Name".to_string(), "Price".to_string()],
                    vec!["K01".to_string(), "Kopi Arabika".to_string(), "25000".to_string()],
                    vec!["T02".to_string(), "Teh Hijau".to_string(), "18000".to_string()],
                    vec!["M03".to_string(), "Matcha".to_string(), "32000".to_string()],
                ],
            },
            GridIrAction::SetCell {
                cell: "E1".to_string(),
                value: "=VLOOKUP(\"T02\", A2:C4, 3, FALSE)".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E2".to_string(),
                value: "=XLOOKUP(\"M03\", A2:A4, B2:B4, \"N/A\")".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E3".to_string(),
                value: "=INDEX(B2:C4, MATCH(\"K01\", A2:A4, 0), 2)".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E4".to_string(),
                value: "=SUMIF(C2:C4, \">=25000\")".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E5".to_string(),
                value: "=COUNTIF(C2:C4, \">20000\")".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E6".to_string(),
                value: "=IFS(C2>30000, \"High\", C2>=20000, \"Mid\", TRUE, \"Low\")".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E7".to_string(),
                value: "=IFERROR(VLOOKUP(\"ZZZ\", A2:C4, 2, FALSE), \"Missing\")".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E8".to_string(),
                value: "=TRIM(CONCAT(LEFT(B2, 4), \" \", RIGHT(B3, 5), \" \", MID(B4, 2, 3)))".to_string(),
            },
            GridIrAction::SetCell {
                cell: "E9".to_string(),
                value: "=AND(C2>20000, OR(C3<10000, NOT(FALSE)))".to_string(),
            },
        ],
    )
    .unwrap();

    assert_eq!(eng.get_cell(CellRef::new(0, 4)), GridValue::Number(18000.0));
    assert_eq!(eng.get_cell(CellRef::new(1, 4)).as_display_string(), "Matcha");
    assert_eq!(eng.get_cell(CellRef::new(2, 4)), GridValue::Number(25000.0));
    assert_eq!(eng.get_cell(CellRef::new(3, 4)), GridValue::Number(57000.0));
    assert_eq!(eng.get_cell(CellRef::new(4, 4)), GridValue::Number(2.0));
    assert_eq!(eng.get_cell(CellRef::new(5, 4)).as_display_string(), "Mid");
    assert_eq!(eng.get_cell(CellRef::new(6, 4)).as_display_string(), "Missing");
    assert_eq!(
        eng.get_cell(CellRef::new(7, 4)).as_display_string(),
        "Kopi Hijau atc"
    );
    assert_eq!(eng.get_cell(CellRef::new(8, 4)), GridValue::Bool(true));
}

#[test]
fn oracle_conditional_formatting_xlsx_e2e() {
    let mut eng = GridEngine::new("CondFmt", 10, 4);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["Score".to_string(), "Growth".to_string(), "Heat".to_string()],
                    vec!["95".to_string(), "0.4".to_string(), "10".to_string()],
                    vec!["40".to_string(), "0.9".to_string(), "90".to_string()],
                ],
            },
            GridIrAction::SetCondFormat {
                range: "A2:A3".to_string(),
                kind: "cell_is".to_string(),
                operator: Some(CondOperator::Lt),
                value: Some("50".to_string()),
                fill: Some("#FFC7CE".to_string()),
                font_color: Some("#9C0006".to_string()),
                bold: Some(true),
                color: None,
                min_color: None,
                mid_color: None,
                max_color: None,
            },
            GridIrAction::SetCondFormat {
                range: "B2:B3".to_string(),
                kind: "data_bar".to_string(),
                operator: None,
                value: None,
                fill: None,
                font_color: None,
                bold: None,
                color: Some("#638EC6".to_string()),
                min_color: None,
                mid_color: None,
                max_color: None,
            },
            GridIrAction::SetCondFormat {
                range: "C2:C3".to_string(),
                kind: "color_scale".to_string(),
                operator: None,
                value: None,
                fill: None,
                font_color: None,
                bold: None,
                color: None,
                min_color: Some("#F8696B".to_string()),
                mid_color: Some("#FFEB84".to_string()),
                max_color: Some("#63BE7B".to_string()),
            },
            GridIrAction::SetCondFormat {
                range: "D2:D3".to_string(),
                kind: "expression".to_string(),
                operator: None,
                value: Some("=A2>100".to_string()),
                fill: Some("#E2EFDA".to_string()),
                font_color: Some("#375623".to_string()),
                bold: Some(true),
                color: None,
                min_color: None,
                mid_color: None,
                max_color: None,
            },
        ],
    )
    .unwrap();

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

    let mut styles_xml = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("xl/styles.xml").unwrap(), &mut styles_xml)
        .unwrap();
    assert!(styles_xml.contains("<dxfs count=\"2\">"));
    assert!(styles_xml.contains("FFFFC7CE"));
    assert!(styles_xml.contains("FF9C0006"));
    assert!(styles_xml.contains("FFE2EFDA"));
    assert!(styles_xml.contains("FF375623"));

    let mut sheet1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
        &mut sheet1,
    )
    .unwrap();
    assert!(sheet1.contains("<conditionalFormatting sqref=\"A2:A3\">"));
    assert!(sheet1.contains("operator=\"lessThan\""));
    assert!(sheet1.contains("type=\"expression\""));
    assert!(sheet1.contains("<formula>A2&gt;100</formula>"));
    assert!(sheet1.contains("<dataBar>"));
    assert!(sheet1.contains("<colorScale>"));
}

#[test]
fn oracle_autofilter_and_table_xlsx_e2e() {
    let mut eng = GridEngine::new("TableSheet", 10, 4);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["Produk".to_string(), "Qty".to_string(), "Total".to_string()],
                    vec!["Kopi".to_string(), "2".to_string(), "50000".to_string()],
                    vec!["Teh".to_string(), "3".to_string(), "45000".to_string()],
                ],
            },
            GridIrAction::SetAutofilter {
                range: Some("A1:C3".to_string()),
            },
            GridIrAction::AddTable {
                name: "SalesTable".to_string(),
                range: "A1:C3".to_string(),
                style_name: Some("TableStyleMedium9".to_string()),
                banded_rows: Some(true),
                totals_row: Some(false),
            },
        ],
    )
    .unwrap();

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

    let mut sheet1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
        &mut sheet1,
    )
    .unwrap();
    assert!(sheet1.contains("<autoFilter ref=\"A1:C3\"/>"));
    assert!(sheet1.contains("<tableParts count=\"1\">"));

    let mut table1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/tables/table1.xml").unwrap(),
        &mut table1,
    )
    .unwrap();
    assert!(table1.contains("name=\"SalesTable\""));
    assert!(table1.contains("name=\"TableStyleMedium9\""));
    assert!(table1.contains("name=\"Produk\""));
}

#[test]
fn oracle_chart_ooxml_xlsx_e2e() {
    let mut eng = GridEngine::new("Dashboard", 12, 8);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["Month".to_string(), "Revenue".to_string()],
                    vec!["Jan".to_string(), "1200".to_string()],
                    vec!["Feb".to_string(), "1850".to_string()],
                    vec!["Mar".to_string(), "2400".to_string()],
                ],
            },
            GridIrAction::AddChart {
                title: "Monthly Revenue".to_string(),
                chart_type: ChartType::Column,
                categories_range: "A2:A4".to_string(),
                values_range: "B2:B4".to_string(),
                anchor_cell: Some("D1".to_string()),
            },
            GridIrAction::AddChart {
                title: "Revenue Share".to_string(),
                chart_type: ChartType::Pie,
                categories_range: "A2:A4".to_string(),
                values_range: "B2:B4".to_string(),
                anchor_cell: Some("D17".to_string()),
            },
        ],
    )
    .unwrap();

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

    let mut drawing1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/drawings/drawing1.xml").unwrap(),
        &mut drawing1,
    )
    .unwrap();
    assert!(drawing1.contains("<xdr:col>3</xdr:col>"));

    let mut chart1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/charts/chart1.xml").unwrap(),
        &mut chart1,
    )
    .unwrap();
    assert!(chart1.contains("<c:barChart>"));
    assert!(chart1.contains("Monthly Revenue"));
    assert!(chart1.contains("'Dashboard'!A2:A4"));

    let mut chart2 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/charts/chart2.xml").unwrap(),
        &mut chart2,
    )
    .unwrap();
    assert!(chart2.contains("<c:pieChart>"));
    assert!(chart2.contains("Revenue Share"));
}

#[test]
fn oracle_data_validation_xlsx_e2e() {
    let mut eng = GridEngine::new("Validation", 10, 4);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetValidation {
                range: "A2:A10".to_string(),
                kind: DataValidationKind::List,
                formula1: "\"Draft,Review,Approved\"".to_string(),
                formula2: None,
            },
            GridIrAction::SetValidation {
                range: "B2:B10".to_string(),
                kind: DataValidationKind::Whole,
                formula1: "1".to_string(),
                formula2: Some("100".to_string()),
            },
        ],
    )
    .unwrap();

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

    let mut sheet1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
        &mut sheet1,
    )
    .unwrap();
    assert!(sheet1.contains("<dataValidations count=\"2\">"));
    assert!(sheet1.contains("type=\"list\""));
    assert!(sheet1.contains("sqref=\"A2:A10\""));
    assert!(sheet1.contains("type=\"whole\" operator=\"between\""));
    assert!(sheet1.contains("<formula2>100</formula2>"));
}

#[test]
fn oracle_named_ranges_and_cross_sheet_formulas() {
    let mut eng = GridEngine::new("Data Produk", 10, 4);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetRange {
                start: "A1".to_string(),
                values: vec![
                    vec!["Item".to_string(), "Harga".to_string()],
                    vec!["Kopi".to_string(), "25000".to_string()],
                    vec!["Teh".to_string(), "15000".to_string()],
                ],
            },
            GridIrAction::DefineName {
                name: "DaftarHarga".to_string(),
                range: "B2:B3".to_string(),
            },
            GridIrAction::AddSheet {
                name: "Summary".to_string(),
                row_count: Some(10),
                col_count: Some(4),
            },
            GridIrAction::SetCell {
                cell: "A1".to_string(),
                value: "=SUM(DaftarHarga)".to_string(),
            },
            GridIrAction::SetCell {
                cell: "A2".to_string(),
                value: "='Data Produk'!B2*2".to_string(),
            },
        ],
    )
    .unwrap();

    assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::Number(40000.0));
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::Number(50000.0));

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut wb_xml = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("xl/workbook.xml").unwrap(), &mut wb_xml)
        .unwrap();
    assert!(wb_xml.contains("<definedNames>"));
    assert!(wb_xml.contains("name=\"DaftarHarga\""));
    assert!(wb_xml.contains("'Data Produk'!B2:B3"));
}

#[test]
fn oracle_page_setup_and_comments_xlsx_e2e() {
    let mut eng = GridEngine::new("PrintSheet", 10, 4);
    apply_ir(
        &mut eng,
        &[
            GridIrAction::SetCell {
                cell: "A1".to_string(),
                value: "Laporan".to_string(),
            },
            GridIrAction::SetPageSetup {
                orientation: PageOrientation::Landscape,
                fit_to_width: Some(1),
                fit_to_height: Some(0),
                paper_size: Some(9),
            },
            GridIrAction::SetComment {
                cell: "A1".to_string(),
                text: "Periksa angka kuartal ini".to_string(),
                author: Some("Finance".to_string()),
            },
        ],
    )
    .unwrap();

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

    let mut sheet1 = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
        &mut sheet1,
    )
    .unwrap();
    assert!(sheet1.contains("<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>"));
    assert!(sheet1.contains("orientation=\"landscape\""));
    assert!(sheet1.contains("fitToWidth=\"1\""));

    let mut comments1 = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("xl/comments1.xml").unwrap(), &mut comments1)
        .unwrap();
    assert!(comments1.contains("<author>Finance</author>"));
    assert!(comments1.contains("Periksa angka kuartal ini"));
}
