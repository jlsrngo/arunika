use arunika_grid::{format_value, CellRef, GridModel, GridValue};

fn eval(m: &GridModel, expr: &str) -> GridValue {
    arunika_grid::calc::eval_formula(m, expr)
}

#[test]
fn measure_precision_baseline_report() {
    let m = GridModel::new("Precision", 1010, 4);

    let r1 = eval(&m, "0.1+0.2-0.3");
    let r2 = eval(&m, "1.1*1.1=1.21");
    let r3 = eval(&m, "ROUND(2.675, 2)");
    let r4 = eval(&m, "100*1.11");
    let r5 = eval(&m, "1.1*1.1");

    let mut sum_m = GridModel::new("Sum1000", 1005, 2);
    let mut exact_cents: i64 = 0;
    let mut seed: u64 = 0x5EED_CAFE_1234_5678;
    for r in 0..1000u32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let cents = ((seed >> 33) % 100_000) as i64 - 50_000;
        exact_cents += cents;
        sum_m.set_cell(CellRef::new(r, 0), GridValue::Number(cents as f64 / 100.0));
    }
    let sum_1000 = eval(&sum_m, "SUM(A1:A1000)");
    let expected_1000 = exact_cents as f64 / 100.0;
    let eq_1000 = match sum_1000 {
        GridValue::Number(n) => (n - expected_1000).abs(),
        _ => f64::NAN,
    };

    println!("| Case | Formula | Raw Display | Raw Debug | 2-Dec Formatted |");
    println!("| --- | --- | --- | --- | --- |");
    println!(
        "| 0.1+0.2-0.3 | `=0.1+0.2-0.3` | `{}` | `{:?}` | `{}` |",
        r1.as_display_string(),
        r1,
        format_value(&r1, "#,##0.00")
    );
    println!(
        "| 1.1*1.1=1.21 | `=1.1*1.1=1.21` | `{}` | `{:?}` | `{}` |",
        r2.as_display_string(),
        r2,
        r2.as_display_string()
    );
    println!(
        "| 1.1*1.1 | `=1.1*1.1` | `{}` | `{:?}` | `{}` |",
        r5.as_display_string(),
        r5,
        format_value(&r5, "#,##0.00")
    );
    println!(
        "| 100*1.11 | `=100*1.11` | `{}` | `{:?}` | `{}` |",
        r4.as_display_string(),
        r4,
        format_value(&r4, "#,##0.00")
    );
    println!(
        "| ROUND(2.675,2) | `=ROUND(2.675, 2)` | `{}` | `{:?}` | `{}` |",
        r3.as_display_string(),
        r3,
        format_value(&r3, "#,##0.00")
    );
    println!(
        "| SUM 1000 rows | `=SUM(A1:A1000)` | `{}` | `diff={eq_1000:.3e}` | `{}` vs `{}` |",
        sum_1000.as_display_string(),
        format_value(&sum_1000, "#,##0.00"),
        format_value(&GridValue::Number(expected_1000), "#,##0.00")
    );
}

#[test]
fn sum_10000_two_decimal_rows_matches_integer_cents_display() {
    let mut m = GridModel::new("Sum10k", 10_005, 2);
    let mut exact_cents: i64 = 0;
    let mut seed: u64 = 0xA1B2_C3D4_E5F6_0718;
    for r in 0..10_000u32 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let cents = ((seed >> 33) % 200_000) as i64 - 100_000;
        exact_cents += cents;
        m.set_cell(CellRef::new(r, 0), GridValue::Number(cents as f64 / 100.0));
    }
    let sum_val = eval(&m, "SUM(A1:A10000)");
    let expected = GridValue::Number(exact_cents as f64 / 100.0);
    assert_eq!(
        format_value(&sum_val, "#,##0.00"),
        format_value(&expected, "#,##0.00")
    );
    assert_eq!(sum_val.as_display_string(), expected.as_display_string());
    assert_eq!(eval(&m, "0.1+0.2-0.3").as_display_string(), "0");
    assert_eq!(eval(&m, "100*1.11").as_display_string(), "111");
    assert_eq!(eval(&m, "1.1*1.1").as_display_string(), "1.21");
    assert_eq!(eval(&m, "1.1*1.1=1.21"), GridValue::Bool(true));
    assert_eq!(eval(&m, "ROUND(2.675, 2)").as_display_string(), "2.68");
}
