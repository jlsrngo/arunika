use arunika_grid::{
    compress_sheet_for_llm, export_xlsx_bytes, import_xlsx_bytes, verify_grid_model, CellRef,
    GridEngine, GridModel, GridValue, Verdict,
};
use std::time::Instant;

struct Lcg(u64);
impl Lcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as u32
    }
}

#[test]
fn t1_set_cell_chain_50000_small_stack() {
    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut engine = GridEngine::new("Chain", 50_010, 4);
            let start = Instant::now();
            engine.set_cell(CellRef::new(0, 0), GridValue::Number(1.0));
            for r in 1..50_000u32 {
                engine.set_cell(
                    CellRef::new(r, 0),
                    GridValue::Text(format!("=A{}+1", r).into()),
                );
            }
            let elapsed = start.elapsed();
            assert_eq!(
                engine.get_cell(CellRef::new(49_999, 0)),
                GridValue::Number(50_000.0)
            );
            assert!(
                elapsed.as_secs_f64() < 10.0,
                "T1 50k set_cell chain too slow: {elapsed:?}"
            );
        })
        .expect("spawn thread");
    handle.join().expect("T1 panicked or overflowed stack");
}

#[test]
fn t2_import_xlsx_running_balance_20000_small_stack() {
    let mut src = GridModel::new("Ledger", 20_010, 4);
    src.begin_bulk();
    src.set_cell(CellRef::new(0, 0), GridValue::Number(0.0));
    src.set_cell(CellRef::new(0, 1), GridValue::Number(100.0));
    src.set_cell(CellRef::new(0, 2), GridValue::Number(100.0));
    for r in 1..20_000u32 {
        src.set_cell(CellRef::new(r, 0), GridValue::Number(1.0));
        src.set_cell(CellRef::new(r, 1), GridValue::Number(2.0));
        src.set_cell(
            CellRef::new(r, 2),
            GridValue::Text(format!("=C{}+B{}-A{}", r, r + 1, r + 1).into()),
        );
    }
    src.end_bulk();
    let bytes = export_xlsx_bytes(&src).expect("export xlsx");

    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            let start = Instant::now();
            let imported = import_xlsx_bytes(&bytes).expect("import xlsx");
            let elapsed = start.elapsed();
            assert_eq!(
                imported.get_cell(CellRef::new(19_999, 2)),
                GridValue::Number(20_099.0)
            );
            assert!(
                elapsed.as_secs_f64() < 15.0,
                "T2 20k xlsx import too slow: {elapsed:?}"
            );
        })
        .expect("spawn thread");
    handle.join().expect("T2 panicked or overflowed stack");
}

#[test]
fn t3_random_set_cell_matches_bulk_recalculate() {
    let mut rng = Lcg(0xDEAD_BEEF_2026_1223);
    for trial in 0..200u32 {
        let mut live = GridModel::new("S1", 6, 4);
        let mut ops: Vec<(CellRef, GridValue)> = Vec::new();
        let steps = 8 + (rng.next_u32() % 18);
        for _ in 0..steps {
            let r = rng.next_u32() % 6;
            let c = rng.next_u32() % 3;
            let addr = CellRef::new(r, c);
            let kind = rng.next_u32() % 10;
            let val = match kind {
                0..=3 => GridValue::Number((rng.next_u32() % 20) as f64),
                4 => GridValue::Empty,
                5..=6 if r > 0 => {
                    GridValue::Text(format!("=A{}+1", r).into())
                }
                7 if r > 0 => {
                    GridValue::Text(format!("=A{}+B{}", r, r).into())
                }
                8 if r > 0 => {
                    GridValue::Text(format!("=SUM(A1:A{})", r).into())
                }
                _ => {
                    let target_r = (rng.next_u32() % 5) + 1;
                    let target_c = (rng.next_u32() % 2) as u8;
                    let col_ch = (b'A' + target_c) as char;
                    GridValue::Text(format!("={col_ch}{target_r}+2").into())
                }
            };
            live.set_cell(addr, val.clone());
            ops.push((addr, val));
        }

        let mut bulk = GridModel::new("S1", 6, 4);
        bulk.begin_bulk();
        for (addr, val) in ops {
            bulk.set_cell(addr, val);
        }
        bulk.end_bulk();

        for r in 0..6u32 {
            for c in 0..3u32 {
                let a = CellRef::new(r, c);
                assert_eq!(
                    live.get_cell(a),
                    bulk.get_cell(a),
                    "trial {trial} mismatch at {}",
                    a.a1()
                );
            }
        }
    }
}

#[test]
fn t4_cycles_via_set_cell_and_import_xlsx() {
    let mut m = GridModel::new("Cyc", 10, 4);
    m.set_cell(CellRef::new(0, 0), GridValue::Text("=B1".into()));
    m.set_cell(CellRef::new(0, 1), GridValue::Text("=A1".into()));
    assert_eq!(m.get_cell(CellRef::new(0, 0)), GridValue::Text("#CIRC!".into()));
    assert_eq!(m.get_cell(CellRef::new(0, 1)), GridValue::Text("#CIRC!".into()));

    let bytes = export_xlsx_bytes(&m).expect("export cycle xlsx");
    let imported = import_xlsx_bytes(&bytes).expect("import cycle xlsx");
    assert_eq!(
        imported.get_cell(CellRef::new(0, 0)),
        GridValue::Text("#CIRC!".into())
    );
    assert_eq!(
        imported.get_cell(CellRef::new(0, 1)),
        GridValue::Text("#CIRC!".into())
    );
}

#[test]
fn t6_sparse_far_corner_cell_compressor_and_verifier_fast() {
    let mut m = GridModel::new("FarCorner", 1_048_576, 16_384);
    m.begin_bulk();
    m.set_cell(CellRef::new(0, 0), GridValue::Text("Item".into()));
    m.set_cell(CellRef::new(0, 1), GridValue::Number(42.0));
    m.set_cell(CellRef::new(1_048_575, 16_383), GridValue::Number(99.0));
    m.end_bulk();

    let start_c = Instant::now();
    let comp = compress_sheet_for_llm(&m, 10);
    let comp_elapsed = start_c.elapsed();
    let prompt = comp.to_compact_prompt();
    assert!(
        comp_elapsed.as_secs_f64() < 1.0,
        "T6 compress_sheet_for_llm too slow: {comp_elapsed:?}"
    );
    assert!(prompt.contains("A1=Item"));
    assert!(prompt.contains("B1=42"));
    assert!(
        prompt.contains("XFD1048576"),
        "expected XFD1048576 in prompt: {prompt}"
    );

    let start_v = Instant::now();
    let rep = verify_grid_model(&m);
    let ver_elapsed = start_v.elapsed();
    assert!(
        ver_elapsed.as_secs_f64() < 1.0,
        "T6 verify_grid_model too slow: {ver_elapsed:?}"
    );
    assert_eq!(rep.verdict, Verdict::Yes);
}

#[test]
fn t7_compressor_300k_cells_caps_and_marks_truncated() {
    let mut m = GridModel::new("Huge", 30_000, 12);
    m.begin_bulk();
    for r in 0..30_000u32 {
        for c in 0..10u32 {
            m.cells.set(CellRef::new(r, c), GridValue::Number((r + c) as f64));
        }
    }
    m.end_bulk();

    let start = Instant::now();
    let comp = compress_sheet_for_llm(&m, 10);
    let elapsed = start.elapsed();
    let prompt = comp.to_compact_prompt();
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "T7 300k compress_sheet_for_llm too slow: {elapsed:?}"
    );
    assert!(
        comp.truncated && prompt.contains("dipangkas"),
        "expected truncated marker in output: {prompt}"
    );
}

#[test]
#[ignore]
fn probe_a1b_a1c_timings() {
    for n in [500u32, 2_000, 4_000, 20_000, 50_000] {
        let mut engine = GridEngine::new("Chain", n + 10, 4);
        let start = Instant::now();
        engine.set_cell(CellRef::new(0, 0), GridValue::Number(1.0));
        for r in 1..n {
            engine.set_cell(
                CellRef::new(r, 0),
                GridValue::Text(format!("=A{}+1", r).into()),
            );
        }
        let elapsed = start.elapsed();
        assert_eq!(
            engine.get_cell(CellRef::new(n - 1, 0)),
            GridValue::Number(n as f64)
        );
        println!("set_cell_chain_{n}: {:.3} ms", elapsed.as_secs_f64() * 1000.0);
    }

    for n in [3_000u32, 10_000, 20_000] {
        let mut src = GridModel::new("Ledger", n + 10, 4);
        src.begin_bulk();
        src.set_cell(CellRef::new(0, 0), GridValue::Number(0.0));
        src.set_cell(CellRef::new(0, 1), GridValue::Number(100.0));
        src.set_cell(CellRef::new(0, 2), GridValue::Number(100.0));
        for r in 1..n {
            src.set_cell(CellRef::new(r, 0), GridValue::Number(1.0));
            src.set_cell(CellRef::new(r, 1), GridValue::Number(2.0));
            src.set_cell(
                CellRef::new(r, 2),
                GridValue::Text(format!("=C{}+B{}-A{}", r, r + 1, r + 1).into()),
            );
        }
        src.end_bulk();
        let bytes = export_xlsx_bytes(&src).expect("export xlsx");
        let start = Instant::now();
        let imported = import_xlsx_bytes(&bytes).expect("import xlsx");
        let elapsed = start.elapsed();
        assert_eq!(
            imported.get_cell(CellRef::new(n - 1, 2)),
            GridValue::Number((100 + n - 1) as f64)
        );
        println!("import_xlsx_{n}: {:.3} ms", elapsed.as_secs_f64() * 1000.0);
    }

    let mut m = GridModel::new("FarCorner", 1_048_576, 16_384);
    m.begin_bulk();
    m.set_cell(CellRef::new(0, 0), GridValue::Text("Item".into()));
    m.set_cell(CellRef::new(0, 1), GridValue::Number(42.0));
    m.set_cell(CellRef::new(1_048_575, 16_383), GridValue::Number(99.0));
    m.end_bulk();
    let bytes = export_xlsx_bytes(&m).expect("export far corner");
    let imported = import_xlsx_bytes(&bytes).expect("import far corner");

    let start_c = Instant::now();
    let comp = compress_sheet_for_llm(&imported.model, 10);
    let comp_elapsed = start_c.elapsed();
    let start_v = Instant::now();
    let rep = verify_grid_model(&imported.model);
    let ver_elapsed = start_v.elapsed();
    assert!(comp.to_compact_prompt().contains("XFD1048576"));
    assert_eq!(rep.verdict, Verdict::Yes);
    println!(
        "far_corner_compress: {:.3} ms",
        comp_elapsed.as_secs_f64() * 1000.0
    );
    println!(
        "far_corner_verify: {:.3} ms",
        ver_elapsed.as_secs_f64() * 1000.0
    );
}

