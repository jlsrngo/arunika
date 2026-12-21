use arunika_grid::{CellRef, GridModel, GridValue};

fn eval_cell(model: &GridModel, formula: &str) -> String {
    let expr = formula.strip_prefix('=').unwrap_or(formula);
    arunika_grid::calc::eval_formula(model, expr).as_display_string()
}

fn sample_model() -> GridModel {
    let mut m = GridModel::new("Audit", 20, 10);
    m.set_cell(CellRef::new(0, 0), GridValue::from_input("Sales"));
    m.set_cell(CellRef::new(1, 0), GridValue::from_input("Sales"));
    m.set_cell(CellRef::new(2, 0), GridValue::from_input("Ops"));
    m.set_cell(CellRef::new(3, 0), GridValue::from_input("Marketing"));

    m.set_cell(CellRef::new(0, 1), GridValue::from_input("North"));
    m.set_cell(CellRef::new(1, 1), GridValue::from_input("South"));
    m.set_cell(CellRef::new(2, 1), GridValue::from_input("North"));
    m.set_cell(CellRef::new(3, 1), GridValue::from_input("North"));

    m.set_cell(CellRef::new(0, 2), GridValue::Number(100.0));
    m.set_cell(CellRef::new(1, 2), GridValue::Number(200.0));
    m.set_cell(CellRef::new(2, 2), GridValue::Number(150.0));
    m.set_cell(CellRef::new(3, 2), GridValue::Number(250.0));

    m.set_cell(CellRef::new(0, 3), GridValue::Number(2.0));
    m.set_cell(CellRef::new(1, 3), GridValue::Number(3.0));
    m.set_cell(CellRef::new(2, 3), GridValue::Number(4.0));
    m.set_cell(CellRef::new(3, 3), GridValue::Number(5.0));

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
fn audit_report_all_target_functions() {
    let m = sample_model();
    let cases = [
        ("SUMIFS", "=SUMIFS(C1:C4, A1:A4, \"Sales\", B1:B4, \"North\")"),
        ("COUNTIFS", "=COUNTIFS(A1:A4, \"Sales\", C1:C4, \">=100\")"),
        ("AVERAGEIF", "=AVERAGEIF(A1:A4, \"Sales\", C1:C4)"),
        ("AVERAGEIFS", "=AVERAGEIFS(C1:C4, B1:B4, \"North\", C1:C4, \">100\")"),
        ("SUMPRODUCT", "=SUMPRODUCT(C1:C4, D1:D4)"),
        ("ROUNDUP", "=ROUNDUP(3.211, 2)"),
        ("ROUNDDOWN", "=ROUNDDOWN(3.299, 2)"),
        ("ISNUMBER", "=ISNUMBER(C1)"),
        ("SUBTOTAL", "=SUBTOTAL(9, C1:C4)"),
        ("DATE", "=DATE(2024, 1, 15)"),
        ("YEAR", "=YEAR(DATE(2024, 1, 15))"),
        ("MONTH", "=MONTH(DATE(2024, 1, 15))"),
        ("DAY", "=DAY(DATE(2024, 1, 15))"),
        ("EOMONTH", "=EOMONTH(DATE(2024, 1, 15), 1)"),
        ("EDATE", "=EDATE(DATE(2024, 1, 31), 1)"),
        ("TODAY", "=TODAY()"),
        ("PERCENT_LIT", "=10%"),
        ("PERCENT_MUL", "=100*10%"),
        ("PMT", "=PMT(0.08/12, 10, 10000)"),
        ("NPV", "=NPV(0.1, E2:E4)+E1"),
        ("IRR", "=IRR(E1:E4)"),
        ("HLOOKUP", "=HLOOKUP(\"Q2\", F1:H2, 2, FALSE)"),
        ("TEXTJOIN", "=TEXTJOIN(\", \", TRUE, A1:A4)"),
        ("SWITCH", "=SWITCH(2, 1, \"A\", 2, \"B\", \"C\")"),
        ("IFS", "=IFS(C1>200, \"Hi\", C1>=100, \"Mid\")"),
        ("MINIFS", "=MINIFS(C1:C4, B1:B4, \"North\")"),
        ("MAXIFS", "=MAXIFS(C1:C4, B1:B4, \"North\")"),
        ("OFFSET", "=OFFSET(C1, 1, 0)"),
        ("INDIRECT", "=INDIRECT(\"C2\")"),
        ("FILTER", "=FILTER(C1:C4, B1:B4=\"North\")"),
        ("SORT", "=SORT(C1:C4)"),
        ("UNIQUE", "=UNIQUE(A1:A4)"),
        ("WILDCARD_SUMIF", "=SUMIF(A1:A4, \"Sal*\", C1:C4)"),
        ("WILDCARD_COUNTIF", "=COUNTIF(A1:A4, \"Op?\")"),
    ];
    println!("| Item | Formula | Result |");
    println!("| --- | --- | --- |");
    for (name, f) in cases {
        let res = eval_cell(&m, f);
        println!("| {name} | `{f}` | `{res}` |");
    }
}
