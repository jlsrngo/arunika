use arunika_grid::{
    apply_ir, col_to_letters, letters_to_col, parse_a1_prefix, CellRef, GridEngine, GridIrAction,
    GridValue, RangeRef, Selection, MAX_COLS, MAX_ROWS,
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

    assert!(eng.undo());
    assert!(eng.undo());
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::Empty);
    assert!(eng.redo());
    assert_eq!(eng.get_cell(CellRef::new(1, 0)), GridValue::from_input("Matcha"));
}
