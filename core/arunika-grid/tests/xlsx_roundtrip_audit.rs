use arunika_grid::{
    export_workbook_xlsx_bytes, import_xlsx_bytes_with_warnings, GridEngine,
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
        if matches!(
            stem,
            "charts"
                | "table"
                | "comments"
                | "conditional_formatting"
                | "data_validation"
                | "defined_names"
                | "array_formula"
                | "rich_text"
                | "theme_color_fonts"
        ) {
            assert!(
                !warnings.is_empty(),
                "expected loss warning for fixture `{stem}`, got none"
            );
        }
        let rt_bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
        std::fs::write(out_dir.join(path.file_name().unwrap()), rt_bytes).unwrap();
    }

    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audit_roundtrip.py");
    let output = Command::new("python")
        .arg(&script)
        .arg(&fixtures_dir)
        .arg(&out_dir)
        .output();
    if let Ok(out) = output {
        print!("{}", String::from_utf8_lossy(&out.stdout));
        if !out.status.success() {
            eprintln!("{}", String::from_utf8_lossy(&out.stderr));
        }
        assert!(out.status.success());
    }

    let mut w_eng = GridEngine::new("Widths", 3, 5);
    w_eng.resize_column(0, 100.0);
    w_eng.resize_column(1, 210.0);
    w_eng.resize_column(2, 300.0);
    let w_bytes = export_workbook_xlsx_bytes(&w_eng.all_sheets()).unwrap();
    let w_path = out_dir.join("_widths.xlsx");
    std::fs::write(&w_path, w_bytes).unwrap();
    let py = Command::new("python")
        .args([
            "-c",
            "import sys; from openpyxl import load_workbook; ws=load_workbook(sys.argv[1]).active; print('WIDTHS:', [(c, ws.column_dimensions[c].width) for c in ['A','B','C']])",
        ])
        .arg(&w_path)
        .output();
    if let Ok(out) = py {
        print!("{}", String::from_utf8_lossy(&out.stdout));
        assert!(out.status.success());
    }

    let _ = std::fs::remove_dir_all(&out_dir);
}
