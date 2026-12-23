use arunika_docs::com::{ps_escape, validate_ps_path, validate_sheet_name};

#[test]
fn a3_ps_escape_doubles_all_single_quote_variants() {
    assert_eq!(ps_escape("Toko Budi's"), "Toko Budi''s");
    assert_eq!(ps_escape("Toko Budi\u{2018}s"), "Toko Budi\u{2018}\u{2018}s");
    assert_eq!(ps_escape("Toko Budi\u{2019}s"), "Toko Budi\u{2019}\u{2019}s");
    assert_eq!(ps_escape("Toko Budi\u{201A}s"), "Toko Budi\u{201A}\u{201A}s");
    assert_eq!(ps_escape("Toko Budi\u{201B}s"), "Toko Budi\u{201B}\u{201B}s");
}

#[test]
fn a3_validate_ps_path_rejects_control_chars() {
    assert!(validate_ps_path(r"C:\Users\Budi\Toko Budi’s.xlsx").is_ok());
    assert!(validate_ps_path("bad\u{0000}path.xlsx").is_err());
    assert!(validate_ps_path("bad\npath.xlsx").is_err());
    assert!(validate_ps_path("bad\rpath.xlsx").is_err());
    assert!(validate_ps_path("bad\tpath.xlsx").is_err());
}

#[test]
fn a3_validate_sheet_name_rules() {
    assert!(validate_sheet_name("Sheet1").is_ok());
    assert!(validate_sheet_name(&"A".repeat(31)).is_ok());
    assert!(validate_sheet_name(&"A".repeat(32)).is_err());
    for bad in ["a\\b", "a/b", "a?b", "a*b", "a[b", "a]b", "a:b", "a\nb"] {
        assert!(validate_sheet_name(bad).is_err(), "expected err for {bad:?}");
    }
}
