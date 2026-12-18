pub mod engine;
pub mod ir;
pub mod model;
pub mod reader;
pub mod writer;

pub use engine::PdfEngine;
pub use ir::{apply_pdf_ir, PdfChartSeriesSpec, PdfIrAction, PdfIrSummary};
pub use model::{
    PdfAnnotation, PdfBookmark, PdfChartKind, PdfChartSeries, PdfDocument, PdfElement, PdfPage,
    PdfPageSize, PdfShapeKind, PdfStats,
};
pub use reader::import_pdf_bytes;
pub use writer::export_pdf_bytes;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_engine_export_and_import_roundtrip() {
        let mut eng = PdfEngine::new("Q4 Financial Report");
        let p0 = eng.add_page(PdfPageSize::A4);
        eng.add_heading(p0, 1, "Executive Summary".to_string(), 54.0, 56.0, None)
            .unwrap();
        eng.add_text(
            p0,
            "Revenue grew 42% YoY across enterprise accounts.".to_string(),
            54.0,
            92.0,
            11.0,
            false,
            false,
            None,
            Some(480.0),
        )
        .unwrap();
        eng.add_table(
            p0,
            54.0,
            130.0,
            vec![160.0, 160.0, 160.0],
            vec![
                vec!["Metric".to_string(), "Q3".to_string(), "Q4".to_string()],
                vec!["ARR".to_string(), "$10M".to_string(), "$14.2M".to_string()],
            ],
            true,
        )
        .unwrap();
        eng.add_chart(
            p0,
            54.0,
            210.0,
            420.0,
            180.0,
            PdfChartKind::Bar,
            "ARR Growth".to_string(),
            vec!["Q1".to_string(), "Q2".to_string(), "Q3".to_string(), "Q4".to_string()],
            vec![PdfChartSeries {
                name: "ARR".to_string(),
                values: vec![8.0, 9.2, 10.0, 14.2],
            }],
        )
        .unwrap();
        eng.set_watermark(p0, Some("CONFIDENTIAL".to_string())).unwrap();
        eng.set_header_footer(
            p0,
            Some("Arunika Corp".to_string()),
            Some("Page {page} of {pages}".to_string()),
        )
        .unwrap();
        eng.add_annotation(p0, 60.0, 90.0, "Verify Q4 audit".to_string(), "CFO".to_string())
            .unwrap();
        eng.add_bookmark("Executive Summary".to_string(), p0, 1).unwrap();

        let bytes = export_pdf_bytes(&eng.doc).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.4"));
        let imported = import_pdf_bytes(&bytes).unwrap();
        assert_eq!(imported.title, "Q4 Financial Report");
        let text = imported.plain_text();
        assert!(text.contains("Executive Summary"));
        assert!(text.contains("Revenue grew 42% YoY"));
        assert!(text.contains("ARR Growth"));
    }
}
