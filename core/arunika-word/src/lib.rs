pub mod docx;
pub mod engine;
pub mod ir;
pub mod model;
pub mod odt;

pub use docx::{export_docx_bytes, import_docx_bytes};
pub use engine::WordEngine;
pub use ir::{apply_word_ir, RunSpec, WordIrAction, WordIrRequest, WordIrSummary};
pub use model::{
    eval_table_formula, transform_case, Align, Block, CharProps, CitationSource, Comment,
    ContentControlKind, CustomStyle, DocumentProtection, DocumentStats, Endnote, FieldKind,
    Footnote, ListKind, PageOrientation, ParaProps, Paragraph, RevisionInfo, RevisionKind, Run,
    SectionBreakType, SectionProps, ShapeKind, SmartArtLayout, SpellingIssue, Table, TableCell,
    TableRow, TextCase, VMerge, WordChartKind, WordChartSeries, WordDocument,
};
pub use odt::export_odt_bytes;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_engine_undo_redo_and_word_count() {
        let mut eng = WordEngine::new("Memo");
        eng.add_heading(1, "Executive Summary");
        eng.add_paragraph(
            vec![Run::plain("Revenue grew by 24 percent.")],
            ParaProps::default(),
            None,
        );
        assert_eq!(eng.doc.paragraph_count(), 2);
        assert_eq!(eng.doc.word_count(), 7);
        assert!(eng.undo());
        assert_eq!(eng.doc.paragraph_count(), 1);
        assert!(eng.redo());
        assert_eq!(eng.doc.paragraph_count(), 2);
    }

    #[test]
    fn docx_export_and_import_roundtrip() {
        let mut eng = WordEngine::new("Report");
        eng.add_heading(1, "Quarterly Report");
        eng.add_paragraph(
            vec![
                Run {
                    text: "Total: ".to_string(),
                    props: CharProps {
                        bold: true,
                        ..Default::default()
                    },
                    hyperlink: None,
                    revision: None,
                },
                Run::plain("$120,000"),
            ],
            ParaProps::default(),
            None,
        );
        eng.append_table_from_strings(
            vec![
                vec!["Item".to_string(), "Qty".to_string()],
                vec!["Coffee".to_string(), "12".to_string()],
            ],
            true,
        );
        let bytes = export_docx_bytes(&eng.doc).unwrap();
        assert!(bytes.starts_with(b"PK"));
        let imported = import_docx_bytes(&bytes).unwrap();
        assert_eq!(imported.paragraph_count(), 2);
        assert_eq!(imported.table_count(), 1);
        assert!(imported.plain_text().contains("Quarterly Report"));
        assert!(imported.plain_text().contains("Coffee"));
    }
}
