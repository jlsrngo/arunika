pub mod addr;
pub mod calc;
pub mod engine;
pub mod ir;
pub mod model;
pub mod numfmt;
pub mod selection;
pub mod sheet_intel;
pub mod store;
pub mod style;
pub mod value;
pub mod xlsx;

pub use sheet_intel::{
    compress_sheet_for_llm, verify_grid_model, CellSemanticType, CompressedSheet,
    FormatRangeSummary, GridVerificationReport, Verdict, VerificationIssue,
};

pub use addr::{col_to_letters, letters_to_col, parse_a1_prefix, CellRef, RangeRef, MAX_COLS, MAX_ROWS};
pub use engine::{GridEngine, VisibleWindow};
pub use ir::{apply_ir, GridIrAction, GridIrSummary};
pub use model::{
    CellComment, ChartType, DataValidation, DataValidationKind, EmbeddedImage, GridChart,
    GridConfig, GridModel, GridTable, PageOrientation, PageSetup, PivotPackage, RawZipPart,
};
pub use numfmt::format_value;
pub use selection::Selection;
pub use store::CellStore;
pub use style::{
    normalize_hex_rgb, BorderStyle, CellStyle, CondFormat, CondFormatRule, CondOperator, TextAlign,
    ThemeColorRef,
};
pub use value::GridValue;
pub use xlsx::{
    export_workbook_xlsx_bytes, export_xlsx_bytes, import_xlsx_bytes,
    import_xlsx_bytes_with_warnings,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_ref_and_range_roundtrip() {
        let c = CellRef::parse("AB12").unwrap();
        assert_eq!(c, CellRef::new(11, 27));
        assert_eq!(c.a1(), "AB12");

        let r = RangeRef::parse("B2:D5").unwrap();
        assert_eq!(r.height(), 4);
        assert_eq!(r.width(), 3);
        assert_eq!(r.count(), 12);
        assert!(r.contains(CellRef::new(2, 2)));
        assert!(!r.contains(CellRef::new(0, 0)));
    }

    #[test]
    fn grid_value_parses_types() {
        assert!(GridValue::from_input("  ").is_empty());
        assert_eq!(GridValue::from_input("42"), GridValue::Number(42.0));
        assert_eq!(GridValue::from_input("true"), GridValue::Bool(true));
        assert_eq!(GridValue::from_input("Coffee").as_display_string(), "Coffee");
    }

    #[test]
    fn cow_store_and_model_row_col_ops() {
        let mut grid = GridModel::new("Ledger", 3, 2);
        grid.set_cell(CellRef::new(0, 0), GridValue::from_input("Item"));
        grid.set_cell(CellRef::new(1, 1), GridValue::from_input("15000"));
        let snapshot = grid.clone();

        grid.add_row(Some(1));
        assert_eq!(grid.row_count, 4);
        assert_eq!(grid.get_cell(CellRef::new(2, 1)), GridValue::Number(15000.0));
        assert_eq!(snapshot.get_cell(CellRef::new(1, 1)), GridValue::Number(15000.0));

        assert!(grid.remove_row(1));
        assert_eq!(grid.row_count, 3);
        assert_eq!(grid.get_cell(CellRef::new(1, 1)), GridValue::Number(15000.0));

        grid.resize_row(0, 10.0);
        grid.resize_column(1, 180.0);
        assert_eq!(grid.row_height(0), grid.config.min_row_height);
        assert_eq!(grid.col_width(1), 180.0);
    }

    #[test]
    fn engine_selection_undo_redo_and_visible_window() {
        let mut eng = GridEngine::new("POS", 1000, 50);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("SKU"));
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Item"));
        assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::from_input("Item"));
        assert!(eng.undo());
        assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::from_input("SKU"));
        assert!(eng.redo());
        assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::from_input("Item"));

        eng.select_cell(CellRef::new(2, 3));
        eng.selection.move_by(2, 1, eng.model.row_count, eng.model.col_count, true);
        assert_eq!(eng.selection.a1(), "D3:E5");

        let vis = eng.visible_window(280.0, 224.0, 280.0, 336.0, 2);
        assert_eq!(vis.start_row, 8);
        assert_eq!(vis.start_col, 0);
        assert!(vis.end_row >= 19);
    }

    #[test]
    fn export_xlsx_bytes_builds_valid_ooxml_zip() {
        let mut eng = GridEngine::new("Laporan", 3, 2);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Produk"));
        eng.set_cell(CellRef::new(0, 1), GridValue::from_input("Total"));
        eng.set_cell(CellRef::new(1, 0), GridValue::from_input("Kopi & Teh"));
        eng.set_cell(CellRef::new(1, 1), GridValue::from_input("25000"));
        eng.resize_column(0, 150.0);
        eng.model.set_style(
            RangeRef::parse("A1:B1").unwrap(),
            CellStyle {
                fill_hex: Some("CF6613".to_string()),
                font_color_hex: Some("FFFFFF".to_string()),
                bold: true,
                italic: false,
                align: Some(TextAlign::Center),
                border: Some(BorderStyle::Thin),
                border_color_hex: Some("222222".to_string()),
                num_fmt: Some("#,##0".to_string()),
                ..Default::default()
            },
        );
        eng.model.merge_cells(RangeRef::parse("A3:B3").unwrap());
        eng.model.set_freeze_panes(Some(CellRef::new(1, 0)));

        let bytes = export_xlsx_bytes(&eng.model).unwrap();
        let reader = std::io::Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(reader).unwrap();
        assert!(archive.by_name("[Content_Types].xml").is_ok());
        assert!(archive.by_name("xl/workbook.xml").is_ok());
        let mut styles_xml = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("xl/styles.xml").unwrap(),
            &mut styles_xml,
        )
        .unwrap();
        assert!(styles_xml.contains("FFCF6613"));
        assert!(styles_xml.contains("FFFFFFFF"));
        assert!(styles_xml.contains("FF222222"));
        assert!(styles_xml.contains("#,##0"));
        let mut sheet_xml = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
            &mut sheet_xml,
        )
        .unwrap();
        assert!(sheet_xml.contains("Kopi &amp; Teh"));
        assert!(sheet_xml.contains("s=\"1\""));
        assert!(sheet_xml.contains("<mergeCell ref=\"A3:B3\"/>"));
        assert!(sheet_xml.contains("state=\"frozen\""));
        assert!(sheet_xml.contains("<c r=\"B2\"><v>25000</v></c>"));
    }

    #[test]
    fn multi_sheet_workbook_adds_switches_and_exports_xlsx() {
        let mut eng = GridEngine::new("Summary", 5, 3);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Sheet1Val"));
        eng.add_sheet("Detail", 10, 4);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Sheet2Val"));
        assert_eq!(eng.sheet_count(), 2);
        eng.switch_sheet("Summary").unwrap();
        assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::from_input("Sheet1Val"));

        let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        assert!(archive.by_name("xl/worksheets/sheet1.xml").is_ok());
        assert!(archive.by_name("xl/worksheets/sheet2.xml").is_ok());
    }

    #[test]
    fn formula_engine_evaluates_and_writes_xlsx_formula_tags() {
        let mut eng = GridEngine::new("Calc", 5, 3);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("10"));
        eng.set_cell(CellRef::new(1, 0), GridValue::from_input("20"));
        eng.set_cell(CellRef::new(2, 0), GridValue::from_input("=SUM(A1:A2)"));
        eng.set_cell(CellRef::new(2, 1), GridValue::from_input("=IF(A3>=30, \"OK\", \"LOW\")"));
        assert_eq!(eng.get_cell(CellRef::new(2, 0)), GridValue::Number(30.0));
        assert_eq!(eng.get_cell(CellRef::new(2, 1)).as_display_string(), "OK");

        let bytes = export_xlsx_bytes(&eng.model).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut sheet_xml = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
            &mut sheet_xml,
        )
        .unwrap();
        assert!(sheet_xml.contains("<f>SUM(A1:A2)</f><v>30</v>"));
    }

    #[test]
    fn sort_range_fill_series_and_csv_export() {
        let mut eng = GridEngine::new("Data", 6, 3);
        eng.model.fill_series(RangeRef::parse("A1:A3").unwrap(), 10.0, 5.0);
        eng.set_cell(CellRef::new(0, 1), GridValue::from_input("Zebra"));
        eng.set_cell(CellRef::new(1, 1), GridValue::from_input("Alpha"));
        eng.set_cell(CellRef::new(2, 1), GridValue::from_input("Mango"));
        eng.model
            .sort_range(RangeRef::parse("A1:B3").unwrap(), 1, true);
        assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::Number(15.0));
        assert_eq!(eng.get_cell(CellRef::new(0, 1)).as_display_string(), "Alpha");
        assert_eq!(eng.model.to_csv(), "15,Alpha\n20,Mango\n10,Zebra");
    }

    #[test]
    fn numfmt_formats_currency_percent_sections_and_dates() {
        assert_eq!(
            format_value(&GridValue::Number(1234567.5), "#,##0.00"),
            "1,234,567.50"
        );
        assert_eq!(format_value(&GridValue::Number(0.125), "0.0%"), "12.5%");
        assert_eq!(
            format_value(&GridValue::Number(25000.0), "\"Rp \"#,##0"),
            "Rp 25,000"
        );
        assert_eq!(
            format_value(&GridValue::Number(-500.0), "#,##0;(#,##0);\"-\""),
            "(500)"
        );
        assert_eq!(
            format_value(&GridValue::Number(0.0), "#,##0;(#,##0);\"-\""),
            "-"
        );
        assert_eq!(
            format_value(&GridValue::Number(45292.0), "yyyy-mm-dd"),
            "2024-01-01"
        );
    }

    #[test]
    fn import_xlsx_and_csv_roundtrip() {
        let mut eng = GridEngine::new("Sales", 5, 3);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Item"));
        eng.set_cell(CellRef::new(0, 1), GridValue::from_input("Price"));
        eng.set_cell(CellRef::new(1, 0), GridValue::from_input("Kopi"));
        eng.set_cell(CellRef::new(1, 1), GridValue::from_input("25000"));
        eng.set_cell(CellRef::new(2, 1), GridValue::from_input("=B2*2"));
        eng.model.merge_cells(RangeRef::parse("A4:B4").unwrap());
        eng.model.freeze_panes = Some(CellRef::new(1, 1));
        eng.model.resize_row(0, 36.0);
        eng.model.resize_column(1, 160.0);
        eng.model.set_style(
            RangeRef::new(CellRef::new(0, 0), CellRef::new(0, 0)),
            CellStyle {
                bold: true,
                fill_hex: Some("FEF3C7".to_string()),
                font_color_hex: Some("1E293B".to_string()),
                align: Some(TextAlign::Center),
                ..Default::default()
            },
        );
        eng.model.set_style(
            RangeRef::new(CellRef::new(1, 1), CellRef::new(1, 1)),
            CellStyle {
                num_fmt: Some("#,##0".to_string()),
                align: Some(TextAlign::Right),
                ..Default::default()
            },
        );

        let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
        let imported = import_xlsx_bytes(&bytes).unwrap();
        assert_eq!(imported.model.name, "Sales");
        assert_eq!(imported.get_cell(CellRef::new(1, 0)).as_display_string(), "Kopi");
        assert_eq!(imported.get_cell(CellRef::new(2, 1)), GridValue::Number(50000.0));
        assert_eq!(imported.model.merges, vec![RangeRef::parse("A4:B4").unwrap()]);
        assert_eq!(imported.model.freeze_panes, Some(CellRef::new(1, 1)));
        assert_eq!(imported.model.display_cell(CellRef::new(1, 1)), "25,000");
        let a1_style = imported.model.styles.get(&CellRef::new(0, 0)).unwrap();
        assert!(a1_style.bold);
        assert_eq!(a1_style.fill_hex.as_deref(), Some("FEF3C7"));
        assert_eq!(a1_style.align, Some(TextAlign::Center));

        let mut csv_eng = GridEngine::new("CSV", 5, 3);
        csv_eng.model.from_csv("Name,Qty\n\"Kopi, Tubruk\",3");
        assert_eq!(
            csv_eng.get_cell(CellRef::new(1, 0)).as_display_string(),
            "Kopi, Tubruk"
        );
        assert_eq!(csv_eng.get_cell(CellRef::new(1, 1)), GridValue::Number(3.0));
    }

    #[test]
    fn extended_cell_style_roundtrips_through_xlsx() {
        let mut eng = GridEngine::new("Styled", 3, 2);
        eng.set_cell(CellRef::new(0, 0), GridValue::from_input("Total"));
        eng.model.set_style(
            RangeRef::parse("A1:A1").unwrap(),
            CellStyle {
                bold: true,
                italic: true,
                underline: true,
                font_family: Some("Georgia".to_string()),
                font_size: Some(14),
                wrap_text: true,
                indent: 2,
                border: Some(BorderStyle::Double),
                border_color_hex: Some("112233".to_string()),
                align: Some(TextAlign::Right),
                ..Default::default()
            },
        );
        let bytes = export_workbook_xlsx_bytes(&eng.all_sheets()).unwrap();
        let imported = import_xlsx_bytes(&bytes).unwrap();
        let st = imported.model.get_style(CellRef::new(0, 0)).unwrap();
        assert!(st.bold);
        assert!(st.italic);
        assert!(st.underline);
        assert_eq!(st.font_family.as_deref(), Some("Georgia"));
        assert_eq!(st.font_size, Some(14));
        assert!(st.wrap_text);
        assert_eq!(st.indent, 2);
        assert_eq!(st.border, Some(BorderStyle::Double));
        assert_eq!(st.border_color_hex.as_deref(), Some("112233"));
        assert_eq!(st.align, Some(TextAlign::Right));
    }

    #[test]
    fn topo_recalculate_converges_reverse_chain_ranges_and_detects_cycles() {
        let mut eng = GridEngine::new("Topo", 10, 4);
        eng.model.formulas.insert(CellRef::new(0, 0), "B1+1".to_string());
        eng.model.formulas.insert(CellRef::new(0, 1), "C1+1".to_string());
        eng.model.formulas.insert(CellRef::new(0, 2), "D1+1".to_string());
        eng.model.formulas.insert(CellRef::new(0, 3), "E1+1".to_string());
        eng.model.formulas.insert(CellRef::new(0, 4), "F1+1".to_string());
        eng.model.cells.set(CellRef::new(0, 5), GridValue::Number(10.0));
        eng.model.recalculate();
        assert_eq!(eng.get_cell(CellRef::new(0, 0)), GridValue::Number(15.0));

        let mut rng_eng = GridEngine::new("RangeTopo", 6, 4);
        rng_eng.model.formulas.insert(CellRef::new(0, 0), "SUM(B1:B3)".to_string());
        rng_eng.model.formulas.insert(CellRef::new(1, 1), "C2*2".to_string());
        rng_eng.model.cells.set(CellRef::new(1, 2), GridValue::Number(5.0));
        rng_eng.model.cells.set(CellRef::new(0, 1), GridValue::Number(3.0));
        rng_eng.model.recalculate();
        assert_eq!(rng_eng.get_cell(CellRef::new(0, 0)), GridValue::Number(13.0));

        let mut cyc = GridEngine::new("Cycle", 4, 2);
        cyc.model.formulas.insert(CellRef::new(0, 0), "B1+1".to_string());
        cyc.model.formulas.insert(CellRef::new(0, 1), "A1+1".to_string());
        cyc.model.recalculate();
        assert_eq!(cyc.get_cell(CellRef::new(0, 0)).as_display_string(), "#CIRC!");
        assert_eq!(cyc.get_cell(CellRef::new(0, 1)).as_display_string(), "#CIRC!");
    }
}
