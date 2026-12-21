use arunika_grid::{
    export_workbook_xlsx_bytes, import_xlsx_bytes, CellRef, CellStyle, GridEngine, GridModel,
    GridValue, RangeRef,
};
use std::process::Command;

fn eval(m: &GridModel, expr: &str) -> GridValue {
    arunika_grid::calc::eval_formula(m, expr)
}

fn eval_num(m: &GridModel, expr: &str) -> f64 {
    match eval(m, expr) {
        GridValue::Number(n) => n,
        other => panic!("expected number for `{expr}`, got {other:?}"),
    }
}

fn eval_str(m: &GridModel, expr: &str) -> String {
    eval(m, expr).as_display_string()
}

fn assert_approx(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: expected {expected}, got {actual} (diff {})",
        (actual - expected).abs()
    );
}

fn sample_ledger() -> GridModel {
    let mut m = GridModel::new("Ledger", 20, 10);
    m.set_cell(CellRef::new(0, 0), GridValue::from_input("Sales"));
    m.set_cell(CellRef::new(1, 0), GridValue::from_input("sales"));
    m.set_cell(CellRef::new(2, 0), GridValue::from_input("Ops"));
    m.set_cell(CellRef::new(3, 0), GridValue::from_input("Marketing"));
    m.set_cell(CellRef::new(4, 0), GridValue::Empty);

    m.set_cell(CellRef::new(0, 1), GridValue::from_input("North"));
    m.set_cell(CellRef::new(1, 1), GridValue::from_input("South"));
    m.set_cell(CellRef::new(2, 1), GridValue::from_input("North"));
    m.set_cell(CellRef::new(3, 1), GridValue::from_input("North"));
    m.set_cell(CellRef::new(4, 1), GridValue::from_input("West"));

    m.set_cell(CellRef::new(0, 2), GridValue::Number(100.0));
    m.set_cell(CellRef::new(1, 2), GridValue::Number(200.0));
    m.set_cell(CellRef::new(2, 2), GridValue::Number(150.0));
    m.set_cell(CellRef::new(3, 2), GridValue::Number(250.0));
    m.set_cell(CellRef::new(4, 2), GridValue::from_input("N/A"));

    m.set_cell(CellRef::new(0, 3), GridValue::Number(2.0));
    m.set_cell(CellRef::new(1, 3), GridValue::Number(3.0));
    m.set_cell(CellRef::new(2, 3), GridValue::Number(4.0));
    m.set_cell(CellRef::new(3, 3), GridValue::Number(5.0));
    m.set_cell(CellRef::new(4, 3), GridValue::Number(10.0));

    m.set_cell(CellRef::new(0, 4), GridValue::Number(-1000.0));
    m.set_cell(CellRef::new(1, 4), GridValue::Number(300.0));
    m.set_cell(CellRef::new(2, 4), GridValue::Number(420.0));
    m.set_cell(CellRef::new(3, 4), GridValue::Number(680.0));

    m.set_cell(CellRef::new(0, 5), GridValue::from_input("Q1"));
    m.set_cell(CellRef::new(0, 6), GridValue::from_input("Q2"));
    m.set_cell(CellRef::new(0, 7), GridValue::from_input("Q3"));
    m.set_cell(CellRef::new(1, 5), GridValue::Number(10.0));
    m.set_cell(CellRef::new(1, 6), GridValue::Number(20.0));
    m.set_cell(CellRef::new(1, 7), GridValue::Number(30.0));
    m
}

#[test]
fn percent_literal_cases() {
    let m = sample_ledger();
    assert_approx(eval_num(&m, "10%"), 0.1, 1e-12, "10%");
    assert_approx(eval_num(&m, "100*10%"), 10.0, 1e-12, "100*10%");
    assert_approx(eval_num(&m, "10%%"), 0.001, 1e-12, "10%%");
    assert_approx(eval_num(&m, "-25%"), -0.25, 1e-12, "-25%");
    assert_approx(eval_num(&m, "(2+3)%"), 0.05, 1e-12, "(2+3)%");
    assert_approx(eval_num(&m, "C1%"), 1.0, 1e-12, "C1%");
    assert_eq!(eval_str(&m, "\"abc\"%"), "#VALUE!");
}

#[test]
fn wildcard_and_criteria_cases() {
    let m = sample_ledger();
    assert_approx(eval_num(&m, "SUMIF(A1:A5, \"Sal*\", C1:C5)"), 300.0, 1e-12, "wildcard *");
    assert_approx(eval_num(&m, "COUNTIF(A1:A5, \"Op?\")"), 1.0, 1e-12, "wildcard ?");
    assert_approx(eval_num(&m, "SUMIF(A1:A5, \"<>Sales\", C1:C5)"), 400.0, 1e-12, "not equal ci");
    assert_approx(eval_num(&m, "COUNTIF(A1:A5, \"\")"), 1.0, 1e-12, "empty crit");
    assert_approx(eval_num(&m, "COUNTIF(A1:A5, \"<>\")"), 4.0, 1e-12, "non-empty crit");
    assert_approx(eval_num(&m, "COUNTIF(C1:C5, \">=150\")"), 3.0, 1e-12, "numeric >= skips text");
    let mut esc = GridModel::new("Esc", 5, 2);
    esc.set_cell(CellRef::new(0, 0), GridValue::from_input("a*b"));
    esc.set_cell(CellRef::new(1, 0), GridValue::from_input("axb"));
    esc.set_cell(CellRef::new(0, 1), GridValue::Number(10.0));
    esc.set_cell(CellRef::new(1, 1), GridValue::Number(20.0));
    assert_approx(eval_num(&esc, "SUMIF(A1:A2, \"a~*b\", B1:B2)"), 10.0, 1e-12, "escaped tilde star");
}

#[test]
fn sumifs_and_countifs_cases() {
    let m = sample_ledger();
    assert_approx(
        eval_num(&m, "SUMIFS(C1:C4, A1:A4, \"Sales\", B1:B4, \"North\")"),
        100.0,
        1e-12,
        "sumifs normal",
    );
    assert_approx(
        eval_num(&m, "SUMIFS(C1:C4, B1:B4, \"North\", C1:C4, \">=150\")"),
        400.0,
        1e-12,
        "sumifs numeric crit",
    );
    assert_approx(
        eval_num(&m, "SUMIFS(C1:C4, A1:A4, \"Missing\")"),
        0.0,
        1e-12,
        "sumifs empty match",
    );
    assert_eq!(eval_str(&m, "SUMIFS(C1:C4, A1:A3, \"Sales\")"), "#VALUE!");
    assert_eq!(eval_str(&m, "SUMIFS(C1:C4, A1:A4)"), "#VALUE!");

    assert_approx(
        eval_num(&m, "COUNTIFS(A1:A4, \"Sales\", C1:C4, \">=100\")"),
        2.0,
        1e-12,
        "countifs normal",
    );
    assert_approx(
        eval_num(&m, "COUNTIFS(A1:A5, \"*\", B1:B5, \"North\")"),
        3.0,
        1e-12,
        "countifs wildcard",
    );
    assert_eq!(eval_str(&m, "COUNTIFS(A1:A4, \"Sales\", C1:C3, \">0\")"), "#VALUE!");
}

#[test]
fn averageif_and_averageifs_cases() {
    let m = sample_ledger();
    assert_approx(
        eval_num(&m, "AVERAGEIF(A1:A4, \"Sales\", C1:C4)"),
        150.0,
        1e-12,
        "averageif normal",
    );
    assert_approx(
        eval_num(&m, "AVERAGEIF(C1:C4, \">100\")"),
        200.0,
        1e-12,
        "averageif 2-arg",
    );
    assert_eq!(eval_str(&m, "AVERAGEIF(A1:A4, \"None\", C1:C4)"), "#DIV/0!");

    assert_approx(
        eval_num(&m, "AVERAGEIFS(C1:C4, B1:B4, \"North\", C1:C4, \">100\")"),
        200.0,
        1e-12,
        "averageifs normal",
    );
    assert_eq!(eval_str(&m, "AVERAGEIFS(C1:C4, B1:B4, \"West\")"), "#DIV/0!");
    assert_eq!(eval_str(&m, "AVERAGEIFS(C1:C4, B1:B3, \"North\")"), "#VALUE!");
}

#[test]
fn sumproduct_cases() {
    let m = sample_ledger();
    assert_approx(
        eval_num(&m, "SUMPRODUCT(C1:C4, D1:D4)"),
        100.0 * 2.0 + 200.0 * 3.0 + 150.0 * 4.0 + 250.0 * 5.0,
        1e-12,
        "sumproduct normal",
    );
    assert_approx(
        eval_num(&m, "SUMPRODUCT(C1:C5, D1:D5)"),
        2650.0,
        1e-12,
        "sumproduct text treated as 0",
    );
    assert_eq!(eval_str(&m, "SUMPRODUCT(C1:C4, D1:D3)"), "#VALUE!");
}

#[test]
fn roundup_and_rounddown_cases() {
    let m = sample_ledger();
    assert_approx(eval_num(&m, "ROUNDUP(3.211, 2)"), 3.22, 1e-12, "roundup normal");
    assert_approx(eval_num(&m, "ROUNDUP(-3.211, 2)"), -3.22, 1e-12, "roundup negative");
    assert_approx(eval_num(&m, "ROUNDUP(31415.92654, -2)"), 31500.0, 1e-12, "roundup neg digits");
    assert_approx(eval_num(&m, "ROUNDUP(0.14, 2)"), 0.14, 1e-12, "roundup exact decimal");
    assert_eq!(eval_str(&m, "ROUNDUP(\"x\", 2)"), "#VALUE!");

    assert_approx(eval_num(&m, "ROUNDDOWN(3.299, 2)"), 3.29, 1e-12, "rounddown normal");
    assert_approx(eval_num(&m, "ROUNDDOWN(-3.299, 2)"), -3.29, 1e-12, "rounddown negative");
    assert_approx(eval_num(&m, "ROUNDDOWN(31415.92654, -2)"), 31400.0, 1e-12, "rounddown neg digits");
    assert_approx(eval_num(&m, "ROUNDDOWN(0.29, 2)"), 0.29, 1e-12, "rounddown exact decimal");
    assert_eq!(eval_str(&m, "ROUNDDOWN(1.5)"), "#VALUE!");
}

#[test]
fn isnumber_and_subtotal_cases() {
    let m = sample_ledger();
    assert_eq!(eval(&m, "ISNUMBER(C1)"), GridValue::Bool(true));
    assert_eq!(eval(&m, "ISNUMBER(A1)"), GridValue::Bool(false));
    assert_eq!(eval(&m, "ISNUMBER(1/0)"), GridValue::Bool(false));
    assert_eq!(eval_str(&m, "ISNUMBER()"), "#VALUE!");

    assert_approx(eval_num(&m, "SUBTOTAL(9, C1:C4)"), 700.0, 1e-12, "subtotal sum");
    assert_approx(eval_num(&m, "SUBTOTAL(1, C1:C4)"), 175.0, 1e-12, "subtotal avg");
    assert_approx(eval_num(&m, "SUBTOTAL(109, C1:C5)"), 700.0, 1e-12, "subtotal 109");
    assert_approx(eval_num(&m, "SUBTOTAL(2, C1:C5)"), 4.0, 1e-12, "subtotal count");
    assert_approx(eval_num(&m, "SUBTOTAL(3, C1:C5)"), 5.0, 1e-12, "subtotal counta");
    assert_approx(eval_num(&m, "SUBTOTAL(6, D1:D4)"), 120.0, 1e-12, "subtotal product");
    assert_eq!(eval_str(&m, "SUBTOTAL(99, C1:C4)"), "#VALUE!");

    let mut sub = GridModel::new("Sub", 6, 2);
    sub.set_cell(CellRef::new(0, 0), GridValue::Number(10.0));
    sub.set_cell(CellRef::new(1, 0), GridValue::Number(20.0));
    sub.set_cell(CellRef::new(2, 0), GridValue::from_input("=SUBTOTAL(9, A1:A2)"));
    sub.set_cell(CellRef::new(3, 0), GridValue::Number(30.0));
    sub.hidden_rows.insert(1);
    assert_approx(eval_num(&sub, "SUBTOTAL(9, A1:A4)"), 60.0, 1e-12, "skips nested subtotal");
    assert_approx(eval_num(&sub, "SUBTOTAL(109, A1:A4)"), 40.0, 1e-12, "109 skips nested and hidden");
}

#[test]
fn date_functions_excel_1900_system_and_xlsx_roundtrip() {
    let m = sample_ledger();
    assert_approx(eval_num(&m, "DATE(1900, 1, 1)"), 1.0, 1e-12, "epoch");
    assert_approx(eval_num(&m, "DATE(1900, 2, 28)"), 59.0, 1e-12, "feb 28 1900");
    assert_approx(eval_num(&m, "DATE(1900, 2, 29)"), 60.0, 1e-12, "excel leap bug");
    assert_approx(eval_num(&m, "DATE(1900, 3, 0)"), 60.0, 1e-12, "mar 0 1900");
    assert_approx(eval_num(&m, "DATE(1900, 3, 1)"), 61.0, 1e-12, "mar 1 1900");
    assert_approx(eval_num(&m, "DATE(2024, 1, 15)"), 45306.0, 1e-12, "2024-01-15");
    assert_approx(eval_num(&m, "DATE(2024, 13, 1)"), 45658.0, 1e-12, "month rollover");
    assert_eq!(eval_str(&m, "DATE(-1, 1, 1)"), "#NUM!");

    assert_approx(eval_num(&m, "YEAR(45306)"), 2024.0, 1e-12, "year");
    assert_approx(eval_num(&m, "MONTH(45306)"), 1.0, 1e-12, "month");
    assert_approx(eval_num(&m, "DAY(45306)"), 15.0, 1e-12, "day");
    assert_approx(eval_num(&m, "YEAR(60)"), 1900.0, 1e-12, "year bug day");
    assert_approx(eval_num(&m, "MONTH(60)"), 2.0, 1e-12, "month bug day");
    assert_approx(eval_num(&m, "DAY(60)"), 29.0, 1e-12, "day bug day");
    assert_eq!(eval_str(&m, "YEAR(-5)"), "#NUM!");

    assert_approx(eval_num(&m, "EOMONTH(DATE(2024, 1, 15), 1)"), 45351.0, 1e-12, "eomonth leap feb");
    assert_approx(eval_num(&m, "EOMONTH(DATE(2023, 1, 15), 1)"), 44985.0, 1e-12, "eomonth nonleap feb");
    assert_eq!(eval_str(&m, "EOMONTH(-1, 1)"), "#NUM!");

    assert_approx(eval_num(&m, "EDATE(DATE(2024, 1, 31), 1)"), 45351.0, 1e-12, "edate leap clamp");
    assert_approx(eval_num(&m, "EDATE(DATE(2024, 3, 15), -2)"), 45306.0, 1e-12, "edate negative");
    assert_eq!(eval_str(&m, "EDATE(-1, 1)"), "#NUM!");

    let today_serial = eval_num(&m, "TODAY()");
    assert!(today_serial >= 45000.0 && today_serial <= 60000.0, "today plausible: {today_serial}");

    let mut eng = GridEngine::new("Dates", 3, 2);
    eng.set_cell(CellRef::new(0, 0), GridValue::from_input("=DATE(2024,1,15)"));
    eng.model.set_style(
        RangeRef::parse("A1:A1").unwrap(),
        CellStyle {
            num_fmt: Some("yyyy-mm-dd".to_string()),
            ..Default::default()
        },
    );
    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let imported = import_xlsx_bytes(&bytes).unwrap();
    let sheet = &imported.model;
    assert_eq!(sheet.get_cell(CellRef::new(0, 0)), GridValue::Number(45306.0));
    assert_eq!(
        sheet.get_style(CellRef::new(0, 0)).and_then(|s| s.num_fmt.as_deref()),
        Some("yyyy-mm-dd")
    );
}

#[test]
fn financial_pmt_npv_irr_cases() {
    let m = sample_ledger();
    assert_approx(eval_num(&m, "PMT(0.08/12, 10, 10000)"), -1037.032089, 1e-5, "pmt normal");
    assert_approx(eval_num(&m, "PMT(0, 10, 1000)"), -100.0, 1e-9, "pmt zero rate");
    assert_approx(
        eval_num(&m, "PMT(0.08/12, 10, 10000, 0, 1)"),
        -1030.164327,
        1e-5,
        "pmt type 1",
    );
    assert_eq!(eval_str(&m, "PMT(0.05, 0, 1000)"), "#NUM!");

    assert_approx(eval_num(&m, "NPV(0.1, E2:E4)+E1"), 130.728775, 1e-5, "npv normal");
    assert_approx(eval_num(&m, "NPV(0, E2:E4)"), 1400.0, 1e-9, "npv zero rate");
    assert_eq!(eval_str(&m, "NPV(-1, E2:E4)"), "#DIV/0!");

    assert_approx(eval_num(&m, "IRR(E1:E4)"), 0.163406, 1e-5, "irr normal");
    assert_approx(eval_num(&m, "IRR(E1:E4, 0.2)"), 0.163406, 1e-5, "irr guess");
    assert_eq!(eval_str(&m, "IRR(E2:E4)"), "#NUM!");
}

#[test]
fn hlookup_textjoin_switch_ifs_minifs_maxifs_cases() {
    let m = sample_ledger();
    assert_approx(eval_num(&m, "HLOOKUP(\"Q2\", F1:H2, 2, FALSE)"), 20.0, 1e-12, "hlookup exact");
    assert_eq!(eval_str(&m, "HLOOKUP(\"Q9\", F1:H2, 2, FALSE)"), "#N/A");
    assert_eq!(eval_str(&m, "HLOOKUP(\"Q2\", F1:H2, 5, FALSE)"), "#REF!");

    assert_eq!(eval_str(&m, "TEXTJOIN(\", \", TRUE, A1:A5)"), "Sales, sales, Ops, Marketing");
    assert_eq!(eval_str(&m, "TEXTJOIN(\"-\", FALSE, A1, A5, A3)"), "Sales--Ops");
    assert_eq!(eval_str(&m, "TEXTJOIN(\", \", TRUE)"), "#VALUE!");

    assert_eq!(eval_str(&m, "SWITCH(2, 1, \"A\", 2, \"B\", \"C\")"), "B");
    assert_eq!(eval_str(&m, "SWITCH(9, 1, \"A\", 2, \"B\", \"Default\")"), "Default");
    assert_eq!(eval_str(&m, "SWITCH(9, 1, \"A\", 2, \"B\")"), "#N/A");

    assert_eq!(eval_str(&m, "IFS(C1>200, \"Hi\", C1>=100, \"Mid\")"), "Mid");
    assert_eq!(eval_str(&m, "IFS(C1>500, \"Hi\")"), "#N/A");

    assert_approx(eval_num(&m, "MINIFS(C1:C4, B1:B4, \"North\")"), 100.0, 1e-12, "minifs normal");
    assert_approx(eval_num(&m, "MINIFS(C1:C4, B1:B4, \"Missing\")"), 0.0, 1e-12, "minifs empty");
    assert_eq!(eval_str(&m, "MINIFS(C1:C4, B1:B3, \"North\")"), "#VALUE!");

    assert_approx(eval_num(&m, "MAXIFS(C1:C4, B1:B4, \"North\")"), 250.0, 1e-12, "maxifs normal");
    assert_approx(eval_num(&m, "MAXIFS(C1:C4, B1:B4, \"Missing\")"), 0.0, 1e-12, "maxifs empty");
    assert_eq!(eval_str(&m, "MAXIFS(C1:C4, B1:B3, \"North\")"), "#VALUE!");
}

#[test]
fn offset_and_indirect_cases() {
    let m = sample_ledger();
    assert_approx(eval_num(&m, "OFFSET(C1, 1, 0)"), 200.0, 1e-12, "offset scalar");
    assert_approx(eval_num(&m, "SUM(OFFSET(C1, 0, 0, 3, 1))"), 450.0, 1e-12, "offset range sum");
    assert_eq!(eval_str(&m, "OFFSET(C1, -5, 0)"), "#REF!");
    assert_eq!(eval_str(&m, "OFFSET(C1, 0, 0, 0, 1)"), "#REF!");

    assert_approx(eval_num(&m, "INDIRECT(\"C2\")"), 200.0, 1e-12, "indirect cell");
    assert_approx(eval_num(&m, "SUM(INDIRECT(\"C1:C4\"))"), 700.0, 1e-12, "indirect range");
    assert_eq!(eval_str(&m, "INDIRECT(\"NOT_A_CELL\")"), "#REF!");
}

#[test]
fn dynamic_array_filter_sort_unique_spill_cases() {
    let mut m = sample_ledger();
    m.set_cell(CellRef::new(0, 8), GridValue::from_input("=FILTER(C1:C4, B1:B4=\"North\")"));
    assert_eq!(m.get_cell(CellRef::new(0, 8)), GridValue::Number(100.0));
    assert_eq!(m.get_cell(CellRef::new(1, 8)), GridValue::Number(150.0));
    assert_eq!(m.get_cell(CellRef::new(2, 8)), GridValue::Number(250.0));
    assert_eq!(m.get_cell(CellRef::new(3, 8)), GridValue::Empty);

    m.set_cell(CellRef::new(0, 8), GridValue::from_input("=SORT(C1:C4, 1, -1)"));
    assert_eq!(m.get_cell(CellRef::new(0, 8)), GridValue::Number(250.0));
    assert_eq!(m.get_cell(CellRef::new(1, 8)), GridValue::Number(200.0));
    assert_eq!(m.get_cell(CellRef::new(2, 8)), GridValue::Number(150.0));
    assert_eq!(m.get_cell(CellRef::new(3, 8)), GridValue::Number(100.0));

    m.set_cell(CellRef::new(0, 8), GridValue::from_input("=UNIQUE(A1:A4)"));
    assert_eq!(m.get_cell(CellRef::new(0, 8)).as_display_string(), "Sales");
    assert_eq!(m.get_cell(CellRef::new(1, 8)).as_display_string(), "Ops");
    assert_eq!(m.get_cell(CellRef::new(2, 8)).as_display_string(), "Marketing");
    assert_eq!(m.get_cell(CellRef::new(3, 8)), GridValue::Empty);

    m.set_cell(CellRef::new(0, 8), GridValue::from_input("=UNIQUE(A1:A4, FALSE, TRUE)"));
    assert_eq!(m.get_cell(CellRef::new(0, 8)).as_display_string(), "Ops");
    assert_eq!(m.get_cell(CellRef::new(1, 8)).as_display_string(), "Marketing");
    assert_eq!(m.get_cell(CellRef::new(2, 8)), GridValue::Empty);

    m.set_cell(CellRef::new(1, 9), GridValue::from_input("BLOCK"));
    m.set_cell(CellRef::new(0, 9), GridValue::from_input("=SORT(C1:C4)"));
    assert_eq!(m.get_cell(CellRef::new(0, 9)).as_display_string(), "#SPILL!");
    assert_eq!(m.get_cell(CellRef::new(1, 9)).as_display_string(), "BLOCK");

    assert_eq!(
        eval_str(&m, "FILTER(C1:C4, B1:B4=\"None\")"),
        "#CALC!"
    );
    assert_eq!(
        eval_str(&m, "FILTER(C1:C4, B1:B4=\"None\", \"Empty\")"),
        "Empty"
    );
    assert_eq!(eval_str(&m, "SORT(C1:C4, 1, 2)"), "#VALUE!");
}

#[test]
fn optional_libreoffice_soffice_oracle() {
    let soffice = if Command::new("soffice").arg("--version").output().is_ok() {
        Some("soffice".to_string())
    } else if std::path::Path::new(r"C:\Program Files\LibreOffice\program\soffice.exe").exists() {
        Some(r"C:\Program Files\LibreOffice\program\soffice.exe".to_string())
    } else {
        None
    };
    let Some(bin) = soffice else {
        eprintln!("SKIP: soffice not installed on this machine");
        return;
    };

    let mut eng = GridEngine::new("Oracle", 12, 5);
    eng.set_cell(CellRef::new(0, 0), GridValue::Number(100.0));
    eng.set_cell(CellRef::new(1, 0), GridValue::Number(200.0));
    eng.set_cell(CellRef::new(0, 1), GridValue::from_input("Sales"));
    eng.set_cell(CellRef::new(1, 1), GridValue::from_input("Ops"));
    eng.set_cell(CellRef::new(2, 0), GridValue::from_input("=SUM(A1:A2)"));
    eng.set_cell(CellRef::new(3, 0), GridValue::from_input("=100*10%"));
    eng.set_cell(CellRef::new(4, 0), GridValue::from_input("=ROUNDUP(3.211,2)"));
    eng.set_cell(CellRef::new(5, 0), GridValue::from_input("=ROUNDDOWN(3.299,2)"));
    eng.set_cell(CellRef::new(6, 0), GridValue::from_input("=SUMIFS(A1:A2, B1:B2, \"Sales\")"));
    eng.set_cell(CellRef::new(7, 0), GridValue::from_input("=DATE(2024, 1, 15)"));
    eng.set_cell(CellRef::new(8, 0), GridValue::from_input("=EOMONTH(DATE(2024, 1, 15), 1)"));
    eng.set_cell(CellRef::new(9, 0), GridValue::from_input("=ROUND(PMT(0.08/12, 10, 10000), 2)"));

    let rows = [2u32, 3, 4, 5, 6, 7, 8, 9];
    let expected: Vec<f64> = rows
        .iter()
        .map(|&r| match eng.get_cell(CellRef::new(r, 0)) {
            GridValue::Number(n) => n,
            other => panic!("expected number at row {}, got {other:?}", r + 1),
        })
        .collect();

    let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
    let dir = std::env::temp_dir().join(format!("arunika_soffice_oracle_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let in_path = dir.join("in.xlsx");
    std::fs::write(&in_path, bytes).unwrap();
    let status = Command::new(&bin)
        .args(["--headless", "--convert-to", "xlsx", "--outdir"])
        .arg(&out_dir)
        .arg(&in_path)
        .status()
        .unwrap();
    assert!(status.success(), "soffice conversion failed");

    let lo_bytes = std::fs::read(out_dir.join("in.xlsx")).unwrap();
    let lo_eng = import_xlsx_bytes(&lo_bytes).unwrap();
    for (i, &r) in rows.iter().enumerate() {
        let lo_val = match lo_eng.get_cell(CellRef::new(r, 0)) {
            GridValue::Number(n) => n,
            other => panic!("LibreOffice returned non-number at row {}: {other:?}", r + 1),
        };
        assert!(
            (expected[i] - lo_val).abs() < 1e-9,
            "mismatch at row {}: arunika={} libreoffice={}",
            r + 1,
            expected[i],
            lo_val
        );
    }

    if let Ok(pdf_dir) = std::env::var("ARUNIKA_PDF_CHECK_DIR") {
        let mut rep = GridEngine::new("Laporan", 12, 4);
        rep.set_cell(CellRef::new(0, 0), GridValue::from_input("Komponen Laporan"));
        rep.set_cell(CellRef::new(0, 1), GridValue::from_input("Nilai (Rp)"));
        rep.set_cell(CellRef::new(0, 2), GridValue::from_input("Tanggal / Keterangan"));
        rep.set_cell(CellRef::new(1, 0), GridValue::from_input("Penjualan Domestik"));
        rep.set_cell(CellRef::new(1, 1), GridValue::Number(125000000.50));
        rep.set_cell(CellRef::new(1, 2), GridValue::from_input("=DATE(2024,1,15)"));
        rep.set_cell(CellRef::new(2, 0), GridValue::from_input("Penjualan Ekspor"));
        rep.set_cell(CellRef::new(2, 1), GridValue::Number(87500000.25));
        rep.set_cell(CellRef::new(2, 2), GridValue::from_input("=EOMONTH(C2,1)"));
        rep.set_cell(CellRef::new(3, 0), GridValue::from_input("Diskon 10%"));
        rep.set_cell(CellRef::new(3, 1), GridValue::from_input("=ROUND(-B2*10%,2)"));
        rep.set_cell(CellRef::new(3, 2), GridValue::from_input("Potongan promo"));
        rep.set_cell(CellRef::new(4, 0), GridValue::from_input("Total Pendapatan Bersih"));
        rep.set_cell(CellRef::new(4, 1), GridValue::from_input("=SUM(B2:B4)"));
        rep.set_cell(CellRef::new(4, 2), GridValue::from_input("Final"));
        rep.resize_column(0, 210.0);
        rep.resize_column(1, 160.0);
        rep.resize_column(2, 150.0);
        let hdr = arunika_grid::CellStyle {
            bold: true,
            fill_hex: Some("1F4E79".to_string()),
            font_color_hex: Some("FFFFFF".to_string()),
            font_family: Some("Calibri".to_string()),
            font_size: Some(11),
            align: Some(arunika_grid::TextAlign::Center),
            border: Some(arunika_grid::BorderStyle::Thin),
            border_color_hex: Some("1F4E79".to_string()),
            ..Default::default()
        };
        let num = arunika_grid::CellStyle {
            num_fmt: Some("#,##0.00_);(#,##0.00)".to_string()),
            align: Some(arunika_grid::TextAlign::Right),
            border: Some(arunika_grid::BorderStyle::Thin),
            border_color_hex: Some("D0D7DE".to_string()),
            ..Default::default()
        };
        let dt = arunika_grid::CellStyle {
            num_fmt: Some("yyyy-mm-dd".to_string()),
            align: Some(arunika_grid::TextAlign::Center),
            border: Some(arunika_grid::BorderStyle::Thin),
            border_color_hex: Some("D0D7DE".to_string()),
            ..Default::default()
        };
        let tot = arunika_grid::CellStyle {
            bold: true,
            num_fmt: Some("#,##0.00_);(#,##0.00)".to_string()),
            fill_hex: Some("F2F5F9".to_string()),
            align: Some(arunika_grid::TextAlign::Right),
            border: Some(arunika_grid::BorderStyle::Double),
            border_color_hex: Some("1F4E79".to_string()),
            ..Default::default()
        };
        rep.model.set_style(arunika_grid::RangeRef::parse("A1:C1").unwrap(), hdr);
        rep.model.set_style(arunika_grid::RangeRef::parse("B2:B4").unwrap(), num);
        rep.model.set_style(arunika_grid::RangeRef::parse("C2:C3").unwrap(), dt);
        rep.model.set_style(arunika_grid::RangeRef::parse("A5:C5").unwrap(), tot);
        let rep_bytes = export_workbook_xlsx_bytes(&rep.all_sheets()).unwrap();
        let pdf_out = std::path::PathBuf::from(&pdf_dir);
        std::fs::create_dir_all(&pdf_out).unwrap();
        let xlsx_p = pdf_out.join("financial_check.xlsx");
        std::fs::write(&xlsx_p, rep_bytes).unwrap();
        let ps = Command::new(&bin)
            .args(["--headless", "--convert-to", "pdf", "--outdir"])
            .arg(&pdf_out)
            .arg(&xlsx_p)
            .status()
            .unwrap();
        assert!(ps.success(), "soffice pdf conversion failed");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn datatable_eval_1d_col_1d_row_and_2d_matches_libreoffice() {
    use std::io::Write;
    let build_zip = |sheet_xml: &[u8]| -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::FileOptions::default();
            z.start_file("[Content_Types].xml", opts).unwrap();
            z.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
            )
            .unwrap();
            z.start_file("_rels/.rels", opts).unwrap();
            z.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            )
            .unwrap();
            z.start_file("xl/workbook.xml", opts).unwrap();
            z.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="DT" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            )
            .unwrap();
            z.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
            z.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            )
            .unwrap();
            z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
            z.write_all(sheet_xml).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    };

    let sheet_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
<row r="1"><c r="A1"><v>10</v></c><c r="B1"><v>2</v></c><c r="C1"><f>A1*B1</f><v>20</v></c></row>
<row r="3"><c r="C3"><f>A1*B1</f><v>20</v></c></row>
<row r="4"><c r="B4"><v>5</v></c><c r="C4"><f t="dataTable" ref="C4:C6" r1="A1"/><v></v></c></row>
<row r="5"><c r="B5"><v>7</v></c></row>
<row r="6"><c r="B6"><v>9</v></c></row>
<row r="8"><c r="F8"><v>3</v></c><c r="G8"><v>4</v></c><c r="H8"><v>5</v></c></row>
<row r="9"><c r="E9"><f>A1*B1</f><v>20</v></c><c r="F9"><f t="dataTable" ref="F9:H9" r1="B1" dtr="1"/><v></v></c></row>
<row r="11"><c r="B11"><f>A1*B1</f><v>20</v></c><c r="C11"><v>100</v></c><c r="D11"><v>200</v></c></row>
<row r="12"><c r="B12"><v>3</v></c><c r="C12"><f t="dataTable" ref="C12:D13" dt2D="1" r1="A1" r2="B1"/><v></v></c></row>
<row r="13"><c r="B13"><v>4</v></c></row>
</sheetData></worksheet>"#;

    let bytes = build_zip(sheet_xml);
    let eng = import_xlsx_bytes(&bytes).unwrap();
    let checks = [
        (CellRef::new(3, 2), 10.0),
        (CellRef::new(4, 2), 14.0),
        (CellRef::new(5, 2), 18.0),
        (CellRef::new(8, 5), 30.0),
        (CellRef::new(8, 6), 40.0),
        (CellRef::new(8, 7), 50.0),
        (CellRef::new(11, 2), 300.0),
        (CellRef::new(11, 3), 600.0),
        (CellRef::new(12, 2), 400.0),
        (CellRef::new(12, 3), 800.0),
    ];
    for (addr, want) in checks {
        assert_eq!(eng.get_cell(addr), GridValue::Number(want), "at {}", addr.a1());
    }

    let soffice = if Command::new("soffice").arg("--version").output().is_ok() {
        Some("soffice".to_string())
    } else if std::path::Path::new(r"C:\Program Files\LibreOffice\program\soffice.exe").exists() {
        Some(r"C:\Program Files\LibreOffice\program\soffice.exe".to_string())
    } else {
        None
    };
    if let Some(bin) = soffice {
        let dir = std::env::temp_dir().join(format!("arunika_dt_lo_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out_dir = dir.join("out");
        std::fs::create_dir_all(&out_dir).unwrap();
        let in_path = dir.join("dt.xlsx");
        std::fs::write(&in_path, &bytes).unwrap();
        let st = Command::new(bin)
            .args(["--headless", "--convert-to", "xlsx", "--outdir"])
            .arg(&out_dir)
            .arg(&in_path)
            .status()
            .unwrap();
        assert!(st.success());
        let lo_bytes = std::fs::read(out_dir.join("dt.xlsx")).unwrap();
        let lo_eng = import_xlsx_bytes(&lo_bytes).unwrap();
        for (addr, want) in checks {
            assert_eq!(
                lo_eng.get_cell(addr),
                GridValue::Number(want),
                "LibreOffice mismatch at {}",
                addr.a1()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
