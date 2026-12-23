use std::time::Instant;

use arunika_grid::{CellRef, GridEngine, GridModel, GridValue};

fn build_chain_model(n: u32) -> GridModel {
    let mut m = GridModel::new("Sheet1", n + 10, 10);
    m.set_cell(CellRef::new(0, 0), GridValue::Number(1.0));
    for r in 1..n {
        m.formulas.insert(CellRef::new(r, 0), format!("A{}+1", r));
    }
    m
}

#[test]
fn a1_chain_50000_small_stack() {
    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut m = build_chain_model(50_000);
            let start = Instant::now();
            m.recalculate();
            let elapsed = start.elapsed();
            let val = m.get_cell(CellRef::new(49_999, 0));
            assert_eq!(val, GridValue::Number(50_000.0));
            assert!(
                elapsed.as_secs_f64() < 5.0,
                "50k chain took too long: {elapsed:?}"
            );
        })
        .expect("spawn thread");
    handle.join().expect("50k chain panicked or overflowed stack");
}

#[test]
fn a1_running_balance_50000_small_stack() {
    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut m = GridModel::new("Ledger", 50_010, 10);
            m.begin_bulk();
            m.set_cell(CellRef::new(0, 0), GridValue::Number(0.0));
            m.set_cell(CellRef::new(0, 1), GridValue::Number(100.0));
            m.set_cell(CellRef::new(0, 2), GridValue::Number(100.0));
            for r in 1..50_000u32 {
                m.set_cell(CellRef::new(r, 0), GridValue::Number(1.0));
                m.set_cell(CellRef::new(r, 1), GridValue::Number(2.0));
                m.formulas.insert(
                    CellRef::new(r, 2),
                    format!("C{}+B{}-A{}", r, r + 1, r + 1),
                );
            }
            m.end_bulk();
            assert_eq!(
                m.get_cell(CellRef::new(49_999, 2)),
                GridValue::Number(50_099.0)
            );
        })
        .expect("spawn thread");
    handle.join().expect("running balance panicked or overflowed stack");
}

#[test]
fn a1_fan_in_sum_100000() {
    let mut m = GridModel::new("FanIn", 100_010, 10);
    for r in 0..100_000u32 {
        m.formulas.insert(CellRef::new(r, 0), "1".to_string());
    }
    m.formulas
        .insert(CellRef::new(0, 1), "SUM(A1:A100000)".to_string());
    m.recalculate();
    assert_eq!(m.get_cell(CellRef::new(0, 1)), GridValue::Number(100_000.0));
}

#[test]
fn a1_cross_sheet_chain_10000_small_stack() {
    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let n = 10_000u32;
            let mut engine = GridEngine::new("S1", n + 10, 10);
            engine.add_sheet("S2", n + 10, 10);
            engine.switch_sheet("S1").unwrap();
            engine.model.set_cell(CellRef::new(0, 0), GridValue::Number(1.0));
            for r in 1..n {
                let (cur_sheet, prev_sheet) = if r % 2 == 0 {
                    ("S1", "S2")
                } else {
                    ("S2", "S1")
                };
                engine.switch_sheet(cur_sheet).unwrap();
                engine
                    .model
                    .formulas
                    .insert(CellRef::new(r, 0), format!("{prev_sheet}!A{}+1", r));
            }
            let last_sheet = if (n - 1).is_multiple_of(2) { "S1" } else { "S2" };
            engine.switch_sheet(last_sheet).unwrap();
            engine.recalc_workbook();
            assert_eq!(
                engine.model.get_cell(CellRef::new(n - 1, 0)),
                GridValue::Number(n as f64)
            );
        })
        .expect("spawn thread");
    handle.join().expect("cross-sheet chain panicked or overflowed stack");
}

#[test]
fn a1_cycles_direct_indirect_cross_sheet() {
    let mut m = GridModel::new("Sheet1", 10, 10);
    m.formulas.insert(CellRef::new(0, 0), "A1+1".to_string());
    m.formulas.insert(CellRef::new(1, 0), "A3+1".to_string());
    m.formulas.insert(CellRef::new(2, 0), "A2+1".to_string());
    m.formulas.insert(CellRef::new(3, 0), "A2+10".to_string());
    m.recalculate();
    for r in 0..4u32 {
        assert_eq!(m.get_cell(CellRef::new(r, 0)), GridValue::Text("#CIRC!".into()));
    }

    let mut engine = GridEngine::new("S1", 10, 10);
    engine.add_sheet("S2", 10, 10);
    engine.switch_sheet("S1").unwrap();
    engine.model.formulas.insert(CellRef::new(0, 0), "S2!A1+1".to_string());
    engine.switch_sheet("S2").unwrap();
    engine.model.formulas.insert(CellRef::new(0, 0), "S1!A1+1".to_string());
    engine.recalc_workbook();
    assert_eq!(
        engine.model.get_cell(CellRef::new(0, 0)),
        GridValue::Text("#CIRC!".into())
    );
}

#[test]
fn a9_match_binary_search_sorted_ranges() {
    let mut m = GridModel::new("Match", 20, 4);
    for (i, v) in [10.0, 20.0, 30.0, 40.0, 50.0].into_iter().enumerate() {
        m.set_cell(CellRef::new(i as u32, 0), GridValue::Number(v));
    }
    for (i, v) in [50.0, 40.0, 30.0, 20.0, 10.0].into_iter().enumerate() {
        m.set_cell(CellRef::new(i as u32, 1), GridValue::Number(v));
    }
    m.formulas.insert(CellRef::new(0, 2), "MATCH(30,A1:A5,1)".to_string());
    m.formulas.insert(CellRef::new(1, 2), "MATCH(35,A1:A5,1)".to_string());
    m.formulas.insert(CellRef::new(2, 2), "MATCH(5,A1:A5,1)".to_string());
    m.formulas.insert(CellRef::new(3, 2), "MATCH(30,B1:B5,-1)".to_string());
    m.formulas.insert(CellRef::new(4, 2), "MATCH(35,B1:B5,-1)".to_string());
    m.formulas.insert(CellRef::new(5, 2), "MATCH(60,B1:B5,-1)".to_string());
    m.recalculate();
    assert_eq!(m.get_cell(CellRef::new(0, 2)), GridValue::Number(3.0));
    assert_eq!(m.get_cell(CellRef::new(1, 2)), GridValue::Number(3.0));
    assert_eq!(m.get_cell(CellRef::new(2, 2)), GridValue::Text("#N/A".into()));
    assert_eq!(m.get_cell(CellRef::new(3, 2)), GridValue::Number(3.0));
    assert_eq!(m.get_cell(CellRef::new(4, 2)), GridValue::Number(2.0));
    assert_eq!(m.get_cell(CellRef::new(5, 2)), GridValue::Text("#N/A".into()));
}
