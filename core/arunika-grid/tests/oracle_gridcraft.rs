use arunika_grid::{
    apply_ir, col_to_letters, export_workbook_xlsx_bytes, letters_to_col, parse_a1_prefix,
    BorderStyle, CellRef, CellStore, GridEngine, GridIrAction, GridValue, RangeRef,
    Selection, TextAlign, MAX_COLS, MAX_ROWS,
};

#[test]
fn oracle_gridcraft_address_and_excel_bounds() {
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
fn oracle_gridcraft_cow_bands_selection_and_ir_e2e() {
    let mut store = CellStore::new();
    store.set(CellRef::new(63, 2), GridValue::from_input("Band0End"));
    store.set(CellRef::new(64, 2), GridValue::from_input("Band1Start"));
    assert_eq!(store.len(), 2);
    store.set(CellRef::new(63, 2), GridValue::Empty);
    assert_eq!(store.len(), 1);
    assert!(store.get(CellRef::new(63, 2)).is_none());

    let mut eng = GridEngine::new("OracleSheet", 150, 10);
    let band_edge = CellRef::new(63, 2);
    let next_band = CellRef::new(64, 2);
    eng.set_cell(band_edge, GridValue::from_input("Band0End"));
    eng.set_cell(next_band, GridValue::from_input("Band1Start"));

    let snap_before_ir = eng.model.clone();

    let actions = vec![
        GridIrAction::SetRange {
            start: "A1".to_string(),
            values: vec![
                vec!["Product".to_string(), "Qty".to_string(), "Price".to_string()],
                vec!["Espresso".to_string(), "2".to_string(), "25000".to_string()],
            ],
        },
        GridIrAction::AddRow { at: Some(1) },
        GridIrAction::SetCell {
            cell: "A2".to_string(),
            value: "Matcha".to_string(),
        },
        GridIrAction::ResizeColumn {
            index: 0,
            width: 160.0,
        },
        GridIrAction::Select {
            range: "A1:C3".to_string(),
        },
    ];

    let summary = apply_ir(&mut eng, &actions).unwrap();
    assert_eq!(summary.row_count, 151);
    assert_eq!(summary.selection, "A1:C3");
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::from_input("Matcha"));
    assert_eq!(eng.get_cell(CellRef::new(2, 0)), GridValue::from_input("Espresso"));
    assert_eq!(eng.get_cell(CellRef::new(64, 2)), GridValue::from_input("Band0End"));
    assert_eq!(eng.get_cell(CellRef::new(65, 2)), GridValue::from_input("Band1Start"));

    assert_eq!(snap_before_ir.get_cell(band_edge), GridValue::from_input("Band0End"));
    assert_eq!(snap_before_ir.get_cell(next_band), GridValue::from_input("Band1Start"));

    let mut sel = Selection::at(CellRef::new(0, 0));
    sel.move_by(-5, -5, eng.model.row_count, eng.model.col_count, false);
    assert_eq!(sel.active, CellRef::new(0, 0));
    sel.move_by(2, 2, eng.model.row_count, eng.model.col_count, true);
    assert_eq!(sel.a1(), "A1:C3");

    let row_sel = Selection::select_row(2, 10);
    assert_eq!(row_sel.a1(), "A3:J3");
    let col_sel = Selection::select_col(1, 5);
    assert_eq!(col_sel.a1(), "B1:B5");

    assert!(eng.undo());
    assert!(eng.undo());
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::Empty);
    assert!(eng.redo());
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::from_input("Matcha"));
}

#[test]
fn oracle_gridcraft_formula_style_multisheet_xlsx_e2e() {
    let mut eng = GridEngine::new("Summary", 10, 5);
    let actions = vec![
        GridIrAction::SetRange {
            start: "A1".to_string(),
            values: vec![
                vec!["Item".to_string(), "Qty".to_string(), "Price".to_string()],
                vec!["Kopi".to_string(), "2".to_string(), "25000".to_string()],
                vec!["Teh".to_string(), "3".to_string(), "15000".to_string()],
                vec!["Total".to_string(), "=SUM(B2:B3)".to_string(), "=AVERAGE(C2:C3)".to_string()],
            ],
        },
        GridIrAction::SetCell {
            cell: "A5".to_string(),
            value: "=1/0".to_string(),
        },
        GridIrAction::SetStyle {
            range: "A1:C1".to_string(),
            fill: Some("#CF6613".to_string()),
            font_color: Some("#FFFFFF".to_string()),
            bold: Some(true),
            italic: Some(false),
            align: Some(TextAlign::Center),
            border: Some(BorderStyle::Thin),
            border_color: Some("#222222".to_string()),
            num_fmt: Some("#,##0".to_string()),
        },
        GridIrAction::MergeCells {
            range: "A6:C6".to_string(),
        },
        GridIrAction::FreezePanes {
            cell: Some("A2".to_string()),
        },
        GridIrAction::AddSheet {
            name: "RawData".to_string(),
            row_count: Some(5),
            col_count: Some(2),
        },
        GridIrAction::SetCell {
            cell: "A1".to_string(),
            value: "Backup".to_string(),
        },
        GridIrAction::SwitchSheet {
            name: "Summary".to_string(),
        },
    ];

    apply_ir(&mut eng, &actions).unwrap();
    assert_eq!(eng.get_cell(CellRef::new(3, 1)), GridValue::Number(5.0));
    assert_eq!(eng.get_cell(CellRef::new(3, 2)), GridValue::Number(20000.0));
    assert_eq!(eng.get_cell(CellRef::new(4, 0)).as_display_string(), "#DIV/0!");

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert!(archive.by_name("xl/worksheets/sheet1.xml").is_ok());
    assert!(archive.by_name("xl/worksheets/sheet2.xml").is_ok());

    let mut sheet1 = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(), &mut sheet1).unwrap();
    assert!(sheet1.contains("<f>SUM(B2:B3)</f><v>5</v>"));
    assert!(sheet1.contains("<mergeCell ref=\"A6:C6\"/>"));
    assert!(sheet1.contains("state=\"frozen\""));
}
