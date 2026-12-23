use arunika_grid::{export_xlsx_bytes, import_xlsx_bytes, CellRef, GridEngine, GridModel, GridValue};

#[test]
fn excel_edge_div_zero_and_error_propagation() {
    let mut m = GridModel::new("Errs", 10, 5);
    m.set_cell(CellRef::new(0, 0), GridValue::Number(10.0));
    m.set_cell(CellRef::new(0, 1), GridValue::Number(0.0));
    m.formulas.insert(CellRef::new(0, 2), "A1/B1".to_string());
    m.formulas.insert(CellRef::new(1, 2), "C1+5".to_string());
    m.recalculate();
    assert_eq!(m.get_cell(CellRef::new(0, 2)), GridValue::Text("#DIV/0!".into()));
    assert_eq!(m.get_cell(CellRef::new(1, 2)), GridValue::Text("#DIV/0!".into()));
}

#[test]
fn excel_edge_sumif_wildcards_case_insensitive_and_numeric_text() {
    let mut m = GridModel::new("SumIf", 10, 5);
    m.set_cell(CellRef::new(0, 0), GridValue::Text("Apel Merah".into()));
    m.set_cell(CellRef::new(0, 1), GridValue::Number(10.0));
    m.set_cell(CellRef::new(1, 0), GridValue::Text("apel hijau".into()));
    m.set_cell(CellRef::new(1, 1), GridValue::Number(20.0));
    m.set_cell(CellRef::new(2, 0), GridValue::Text("Jeruk".into()));
    m.set_cell(CellRef::new(2, 1), GridValue::Number(5.0));
    m.set_cell(CellRef::new(3, 0), GridValue::Empty);
    m.set_cell(CellRef::new(3, 1), GridValue::Number(100.0));
    m.set_cell(CellRef::new(4, 0), GridValue::Text("42".into()));
    m.set_cell(CellRef::new(4, 1), GridValue::Number(7.0));

    m.formulas.insert(CellRef::new(0, 2), "SUMIF(A1:A5,\"apel*\",B1:B5)".to_string());
    m.formulas.insert(CellRef::new(1, 2), "SUMIF(A1:A5,\"42\",B1:B5)".to_string());
    m.formulas.insert(CellRef::new(2, 2), "COUNTIF(A1:A5,\"<>Jeruk\")".to_string());
    m.recalculate();

    assert_eq!(m.get_cell(CellRef::new(0, 2)), GridValue::Number(30.0));
    assert_eq!(m.get_cell(CellRef::new(1, 2)), GridValue::Number(7.0));
    assert_eq!(m.get_cell(CellRef::new(2, 2)), GridValue::Number(4.0));
}

#[test]
fn excel_edge_match_empty_and_single_element() {
    let mut m = GridModel::new("MatchEdge", 10, 5);
    m.set_cell(CellRef::new(0, 1), GridValue::Number(42.0));
    m.formulas.insert(CellRef::new(0, 2), "MATCH(42,A1:A3,1)".to_string());
    m.formulas.insert(CellRef::new(1, 2), "MATCH(42,B1:B1,1)".to_string());
    m.formulas.insert(CellRef::new(2, 2), "MATCH(41,B1:B1,1)".to_string());
    m.formulas.insert(CellRef::new(3, 2), "MATCH(42,B1:B1,-1)".to_string());
    m.formulas.insert(CellRef::new(4, 2), "MATCH(43,B1:B1,-1)".to_string());
    m.recalculate();
    assert_eq!(m.get_cell(CellRef::new(0, 2)), GridValue::Text("#N/A".into()));
    assert_eq!(m.get_cell(CellRef::new(1, 2)), GridValue::Number(1.0));
    assert_eq!(m.get_cell(CellRef::new(2, 2)), GridValue::Text("#N/A".into()));
    assert_eq!(m.get_cell(CellRef::new(3, 2)), GridValue::Number(1.0));
    assert_eq!(m.get_cell(CellRef::new(4, 2)), GridValue::Text("#N/A".into()));
}

#[test]
fn excel_edge_xlsx_unicode_and_formula_roundtrip() {
    let mut engine = GridEngine::new("Ledger", 10, 5);
    engine.model.set_cell(CellRef::new(0, 0), GridValue::Text("Toko Budi’s — Kopi".into()));
    engine.model.set_cell(CellRef::new(0, 1), GridValue::Number(1_500_000.0));
    engine.model.set_cell(CellRef::new(1, 1), GridValue::Number(500_000.0));
    engine.model.formulas.insert(CellRef::new(2, 1), "SUM(B1:B2)".to_string());
    engine.recalc_workbook();
    assert_eq!(engine.model.get_cell(CellRef::new(2, 1)), GridValue::Number(2_000_000.0));

    let bytes = export_xlsx_bytes(&engine.model).expect("export xlsx");
    let imported = import_xlsx_bytes(&bytes).expect("import xlsx");
    assert_eq!(imported.model.get_cell(CellRef::new(0, 0)), GridValue::Text("Toko Budi’s — Kopi".into()));
    assert_eq!(imported.model.formulas.get(&CellRef::new(2, 1)).map(String::as_str), Some("SUM(B1:B2)"));
}
