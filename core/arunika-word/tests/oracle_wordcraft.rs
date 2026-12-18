use arunika_word::{
    apply_word_ir, export_docx_bytes, import_docx_bytes, Align, Block, ListKind, PageOrientation,
    WordEngine, WordIrAction,
};
use std::io::{Cursor, Read};
use zip::ZipArchive;

fn read_zip_part(bytes: &[u8], part: &str) -> String {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut f = zip.by_name(part).unwrap();
    let mut s = String::new();
    f.read_to_string(&mut s).unwrap();
    s
}

#[test]
fn oracle_headings_runs_and_styles_docx_e2e() {
    let mut eng = WordEngine::new("Styles Oracle");
    let actions = vec![
        WordIrAction::AddHeading {
            level: 0,
            text: "Annual Review".to_string(),
        },
        WordIrAction::AddHeading {
            level: 1,
            text: "Financial Highlights".to_string(),
        },
        WordIrAction::AddParagraph {
            text: None,
            runs: Some(vec![
                arunika_word::RunSpec {
                    text: "Revenue ".to_string(),
                    bold: true,
                    italic: false,
                    underline: false,
                    strike: false,
                    superscript: false,
                    subscript: false,
                    font_family: Some("Georgia".to_string()),
                    font_size_pt: Some(12.0),
                    color: Some("#1E293B".to_string()),
                    highlight: None,
                    hyperlink: None,
                },
                arunika_word::RunSpec {
                    text: "exceeded target".to_string(),
                    bold: false,
                    italic: true,
                    underline: true,
                    strike: false,
                    superscript: false,
                    subscript: false,
                    font_family: None,
                    font_size_pt: None,
                    color: None,
                    highlight: Some("yellow".to_string()),
                    hyperlink: Some("https://example.com".to_string()),
                },
            ]),
            style_id: None,
            align: Some(Align::Justify),
            space_before_pt: Some(6.0),
            space_after_pt: Some(12.0),
            line_spacing: Some(1.5),
            indent_left_pt: None,
            indent_first_pt: None,
            page_break_before: false,
            keep_with_next: false,
            shading: None,
            border_bottom: false,
            bookmark: Some("sec_fin".to_string()),
        },
    ];
    let summary = apply_word_ir(&mut eng, &actions).unwrap();
    assert_eq!(summary.applied_actions, 3);
    assert_eq!(summary.paragraph_count, 3);

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let doc_xml = read_zip_part(&bytes, "word/document.xml");
    assert!(doc_xml.contains("<w:pStyle w:val=\"Title\"/>"));
    assert!(doc_xml.contains("<w:pStyle w:val=\"Heading1\"/>"));
    assert!(doc_xml.contains("<w:jc w:val=\"both\"/>"));
    assert!(doc_xml.contains("<w:b/>"));
    assert!(doc_xml.contains("<w:i/>"));
    assert!(doc_xml.contains("<w:hyperlink r:id="));
    assert!(doc_xml.contains("<w:bookmarkStart"));

    let rels_xml = read_zip_part(&bytes, "word/_rels/document.xml.rels");
    assert!(rels_xml.contains("https://example.com"));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.paragraph_count(), 3);
    if let Block::Para(p) = &imported.blocks[2] {
        assert_eq!(p.props.align, Align::Justify);
        assert!(p.runs[0].props.bold);
        assert_eq!(p.runs[1].hyperlink.as_deref(), Some("https://example.com"));
        assert_eq!(p.bookmark.as_deref(), Some("sec_fin"));
    } else {
        panic!("expected paragraph");
    }
}

#[test]
fn oracle_lists_and_tables_with_merge_docx_e2e() {
    let mut eng = WordEngine::new("Tables and Lists");
    let actions = vec![
        WordIrAction::AddList {
            kind: ListKind::Bullet,
            items: vec!["Alpha".to_string(), "Beta".to_string()],
            level: 0,
        },
        WordIrAction::AddList {
            kind: ListKind::Numbered,
            items: vec!["Step 1".to_string(), "Step 2".to_string()],
            level: 0,
        },
        WordIrAction::AddTable {
            rows: vec![
                vec!["Quarter".to_string(), "North".to_string(), "South".to_string()],
                vec!["Q1".to_string(), "100".to_string(), "150".to_string()],
                vec!["Total".to_string(), "250".to_string(), "".to_string()],
            ],
            has_header: true,
        },
        WordIrAction::SetTableCell {
            index: 4,
            row: 0,
            col: 0,
            text: "Period".to_string(),
            shading: Some("#1E293B".to_string()),
        },
        WordIrAction::MergeTableCells {
            index: 4,
            r1: 2,
            c1: 1,
            r2: 2,
            c2: 2,
        },
    ];
    apply_word_ir(&mut eng, &actions).unwrap();

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let num_xml = read_zip_part(&bytes, "word/numbering.xml");
    assert!(num_xml.contains("bullet"));
    assert!(num_xml.contains("decimal"));

    let doc_xml = read_zip_part(&bytes, "word/document.xml");
    assert!(doc_xml.contains("<w:tblHeader/>"));
    assert!(doc_xml.contains("<w:gridSpan w:val=\"2\"/>"));
    assert!(doc_xml.contains("w:fill=\"1E293B\""));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.table_count(), 1);
    if let Block::Table(t) = &imported.blocks[4] {
        assert!(t.rows[0].is_header);
        assert_eq!(t.rows[0].cells[0].text(), "Period");
        assert_eq!(t.rows[2].cells[1].span, 2);
    } else {
        panic!("expected table");
    }
}

#[test]
fn oracle_sections_headers_footers_comments_footnotes_e2e() {
    let mut eng = WordEngine::new("Governance Memo");
    let actions = vec![
        WordIrAction::AddHeading {
            level: 1,
            text: "Policy Update".to_string(),
        },
        WordIrAction::AddParagraph {
            text: Some("All branches must reconcile cash daily.".to_string()),
            runs: None,
            style_id: None,
            align: None,
            space_before_pt: None,
            space_after_pt: None,
            line_spacing: None,
            indent_left_pt: None,
            indent_first_pt: None,
            page_break_before: false,
            keep_with_next: false,
            shading: None,
            border_bottom: false,
            bookmark: None,
        },
        WordIrAction::SetSection {
            orientation: Some(PageOrientation::Landscape),
            page_width_pt: None,
            page_height_pt: None,
            margin_top_pt: Some(54.0),
            margin_bottom_pt: Some(54.0),
            margin_left_pt: Some(72.0),
            margin_right_pt: Some(72.0),
            columns: Some(2),
            header_text: Some("CONFIDENTIAL".to_string()),
            footer_text: Some("Arunika Corp".to_string()),
            page_numbers: Some(true),
            watermark: None,
            line_numbering: None,
            page_border_color: None,
            break_type: None,
        },
        WordIrAction::AddComment {
            index: 1,
            author: "Auditor".to_string(),
            text: "Verify cutoff time.".to_string(),
        },
        WordIrAction::AddFootnote {
            index: 1,
            text: "SOP-FIN-2026 Section 4.2".to_string(),
        },
        WordIrAction::FindReplace {
            find: "daily".to_string(),
            replace: "every evening".to_string(),
            case_sensitive: false,
        },
    ];
    let summary = apply_word_ir(&mut eng, &actions).unwrap();
    assert_eq!(summary.comment_count, 1);
    assert_eq!(summary.footnote_count, 1);
    assert!(eng.doc.plain_text().contains("every evening"));

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let hdr_xml = read_zip_part(&bytes, "word/header1.xml");
    assert!(hdr_xml.contains("CONFIDENTIAL"));
    let ftr_xml = read_zip_part(&bytes, "word/footer1.xml");
    assert!(ftr_xml.contains("Arunika Corp"));
    assert!(ftr_xml.contains("PAGE"));
    let cmt_xml = read_zip_part(&bytes, "word/comments.xml");
    assert!(cmt_xml.contains("Verify cutoff time."));
    let fn_xml = read_zip_part(&bytes, "word/footnotes.xml");
    assert!(fn_xml.contains("SOP-FIN-2026 Section 4.2"));
    let doc_xml = read_zip_part(&bytes, "word/document.xml");
    assert!(doc_xml.contains("w:orient=\"landscape\""));
    assert!(doc_xml.contains("<w:cols w:num=\"2\""));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.section.orientation, PageOrientation::Landscape);
    assert_eq!(imported.section.columns, 2);
    assert_eq!(imported.section.header_text.as_deref(), Some("CONFIDENTIAL"));
    assert!(imported.section.page_numbers);
    assert_eq!(imported.comments.len(), 1);
    assert_eq!(imported.footnotes.len(), 1);
}

#[test]
fn oracle_markdown_html_and_undo_redo_e2e() {
    let mut eng = WordEngine::new("Export Formats");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddHeading {
                level: 1,
                text: "Overview".to_string(),
            },
            WordIrAction::AddParagraph {
                text: Some("First paragraph.".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::Undo,
        ],
    )
    .unwrap();
    assert_eq!(eng.doc.paragraph_count(), 1);
    apply_word_ir(&mut eng, &[WordIrAction::Redo]).unwrap();
    assert_eq!(eng.doc.paragraph_count(), 2);

    let md = eng.doc.to_markdown();
    assert!(md.contains("# Overview"));
    assert!(md.contains("First paragraph."));

    let html = eng.doc.to_html();
    assert!(html.contains("<h1>Overview</h1>"));
    assert!(html.contains("<p>First paragraph.</p>"));
}

#[test]
fn oracle_track_changes_toc_and_watermark_docx_e2e() {
    let mut eng = WordEngine::new("Tracked Policy");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddToc {
                title: "Contents".to_string(),
                index: None,
            },
            WordIrAction::AddParagraph {
                text: Some("Original clause.".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::TrackChange {
                index: 1,
                kind: arunika_word::RevisionKind::Insert,
                author: "Legal".to_string(),
                text: " Amended in 2026.".to_string(),
            },
            WordIrAction::TrackChange {
                index: 1,
                kind: arunika_word::RevisionKind::Delete,
                author: "Legal".to_string(),
                text: " Draft.".to_string(),
            },
            WordIrAction::SetSection {
                orientation: None,
                page_width_pt: None,
                page_height_pt: None,
                margin_top_pt: None,
                margin_bottom_pt: None,
                margin_left_pt: None,
                margin_right_pt: None,
                columns: None,
                header_text: None,
                footer_text: None,
                page_numbers: None,
                watermark: Some("DRAFT".to_string()),
                line_numbering: None,
                page_border_color: None,
                break_type: None,
            },
        ],
    )
    .unwrap();

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let doc_xml = read_zip_part(&bytes, "word/document.xml");
    assert!(doc_xml.contains("<w:fldSimple w:instr=\"TOC"));
    assert!(doc_xml.contains("<w:ins "));
    assert!(doc_xml.contains("<w:del "));
    assert!(doc_xml.contains("<w:delText"));

    let hdr_xml = read_zip_part(&bytes, "word/header1.xml");
    assert!(hdr_xml.contains("string=\"DRAFT\""));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.section.watermark.as_deref(), Some("DRAFT"));
    assert!(matches!(imported.blocks[0], Block::Toc { .. }));
    if let Block::Para(p) = &imported.blocks[1] {
        assert_eq!(p.runs.len(), 3);
        assert_eq!(
            p.runs[1].revision.as_ref().map(|r| r.kind),
            Some(arunika_word::RevisionKind::Insert)
        );
        assert_eq!(
            p.runs[2].revision.as_ref().map(|r| r.kind),
            Some(arunika_word::RevisionKind::Delete)
        );
    } else {
        panic!("expected paragraph");
    }

    let mut accept_eng = WordEngine::from_doc(imported);
    let accepted = accept_eng.accept_revisions();
    assert_eq!(accepted, 2);
    if let Block::Para(p) = &accept_eng.doc.blocks[1] {
        assert_eq!(p.text(), "Original clause. Amended in 2026.");
    }
}

#[test]
fn oracle_mail_merge_and_embedded_image_docx_e2e() {
    let mut eng = WordEngine::new("Offer Letter");
    let png_1x1: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
        0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
        0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
        0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
        0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut rec1 = std::collections::HashMap::new();
    rec1.insert("name".to_string(), "Budi".to_string());
    rec1.insert("role".to_string(), "Engineer".to_string());
    let mut rec2 = std::collections::HashMap::new();
    rec2.insert("name".to_string(), "Sari".to_string());
    rec2.insert("role".to_string(), "Designer".to_string());

    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddImage {
                media_id: "logo.png".to_string(),
                bytes: png_1x1,
                width_pt: 72.0,
                height_pt: 72.0,
                alt: "Company Logo".to_string(),
            },
            WordIrAction::AddParagraph {
                text: Some("Dear {{name}}, welcome as {{role}}.".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::MailMerge {
                records: vec![rec1, rec2],
            },
        ],
    )
    .unwrap();

    let text = eng.doc.plain_text();
    assert!(text.contains("Dear Budi, welcome as Engineer."));
    assert!(text.contains("Dear Sari, welcome as Designer."));

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let doc_xml = read_zip_part(&bytes, "word/document.xml");
    assert!(doc_xml.contains("<w:drawing>"));
    assert!(doc_xml.contains("<a:blip r:embed="));
    let rels_xml = read_zip_part(&bytes, "word/_rels/document.xml.rels");
    assert!(rels_xml.contains("media/logo.png"));
    let zip = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    assert!(zip.file_names().any(|n| n == "word/media/logo.png"));
}

#[test]
fn oracle_rtf_export_and_image_vmerge_roundtrip_e2e() {
    let mut eng = WordEngine::new("RTF & Image Roundtrip");
    let png_1x1: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
        0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
        0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
        0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
        0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddHeading {
                level: 1,
                text: "Summary".to_string(),
            },
            WordIrAction::AddImage {
                media_id: "badge.png".to_string(),
                bytes: png_1x1.clone(),
                width_pt: 48.0,
                height_pt: 48.0,
                alt: "Badge".to_string(),
            },
            WordIrAction::AddTable {
                rows: vec![
                    vec!["Region".to_string(), "Q1".to_string()],
                    vec!["West".to_string(), "100".to_string()],
                    vec!["".to_string(), "200".to_string()],
                ],
                has_header: true,
            },
            WordIrAction::MergeTableCells {
                index: 2,
                r1: 1,
                c1: 0,
                r2: 2,
                c2: 0,
            },
        ],
    )
    .unwrap();

    let rtf = eng.doc.to_rtf();
    assert!(rtf.starts_with("{\\rtf1\\ansi"));
    assert!(rtf.contains("Summary"));
    assert!(rtf.contains("[Image: Badge (badge.png)]"));
    assert!(rtf.contains("\\trowd"));

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.media.get("badge.png"), Some(&png_1x1));
    assert!(matches!(
        &imported.blocks[1],
        Block::Image { media_id, alt, .. } if media_id == "badge.png" && alt == "Badge"
    ));
    if let Block::Table(t) = &imported.blocks[2] {
        assert_eq!(t.rows[1].cells[0].v_merge, Some(arunika_word::VMerge::Restart));
        assert_eq!(t.rows[2].cells[0].v_merge, Some(arunika_word::VMerge::Continue));
    } else {
        panic!("expected table");
    }
}

#[test]
fn oracle_latex_core_props_settings_and_para_props_roundtrip_e2e() {
    let mut eng = WordEngine::new("Q4 Board Pack");
    eng.doc.author = "Finance Team".to_string();
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddHeading {
                level: 1,
                text: "Highlights".to_string(),
            },
            WordIrAction::AddParagraph {
                text: Some("Margin expanded 400bps.".to_string()),
                runs: None,
                style_id: None,
                align: Some(Align::Center),
                space_before_pt: Some(6.0),
                space_after_pt: Some(12.0),
                line_spacing: Some(1.5),
                indent_left_pt: Some(18.0),
                indent_first_pt: Some(9.0),
                page_break_before: false,
                keep_with_next: true,
                shading: Some("#F1F5F9".to_string()),
                border_bottom: true,
                bookmark: None,
            },
            WordIrAction::TrackChange {
                index: 1,
                kind: arunika_word::RevisionKind::Insert,
                author: "CFO".to_string(),
                text: " Audited.".to_string(),
            },
        ],
    )
    .unwrap();

    let tex = eng.doc.to_latex();
    assert!(tex.contains("\\documentclass{article}"));
    assert!(tex.contains("\\section{Highlights}"));
    assert!(tex.contains("Margin expanded 400bps."));

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let core_xml = read_zip_part(&bytes, "docProps/core.xml");
    assert!(core_xml.contains("<dc:title>Q4 Board Pack</dc:title>"));
    assert!(core_xml.contains("<dc:creator>Finance Team</dc:creator>"));
    let settings_xml = read_zip_part(&bytes, "word/settings.xml");
    assert!(settings_xml.contains("<w:trackRevisions/>"));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.title, "Q4 Board Pack");
    assert_eq!(imported.author, "Finance Team");
    if let Block::Para(p) = &imported.blocks[1] {
        assert!(p.props.border_bottom);
        assert_eq!(p.props.shading.as_deref(), Some("#F1F5F9"));
        assert!(p.props.keep_with_next);
        assert_eq!(p.props.indent_left_pt, Some(18.0));
        assert_eq!(p.props.indent_first_pt, Some(9.0));
    } else {
        panic!("expected paragraph");
    }
}

#[test]
fn oracle_equations_endnotes_and_content_controls_docx_e2e() {
    let mut eng = WordEngine::new("Technical Spec");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddParagraph {
                text: Some("Energy-mass equivalence:".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::AddEquation {
                latex: "E = mc^2".to_string(),
            },
            WordIrAction::AddEndnote {
                block_index: 0,
                text: "Einstein, 1905.".to_string(),
            },
            WordIrAction::AddContentControl {
                tag: "approved".to_string(),
                alias: "Approved".to_string(),
                control_kind: arunika_word::ContentControlKind::CheckBox,
                value: String::new(),
                checked: true,
                options: Vec::new(),
            },
        ],
    )
    .unwrap();

    assert!(eng.doc.to_markdown().contains("$$"));
    assert!(eng.doc.to_latex().contains("E = mc^2"));

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let endnotes_xml = read_zip_part(&bytes, "word/endnotes.xml");
    assert!(endnotes_xml.contains("Einstein, 1905."));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.endnotes.len(), 1);
    assert_eq!(imported.endnotes[0].text, "Einstein, 1905.");
    assert!(matches!(
        &imported.blocks[1],
        Block::Equation { latex } if latex == "E = mc^2"
    ));
    assert!(matches!(
        &imported.blocks[2],
        Block::ContentControl { tag, control_kind: arunika_word::ContentControlKind::CheckBox, checked: true, .. } if tag == "approved"
    ));
}

#[test]
fn oracle_section_layout_protection_bidi_dropcap_and_compare_e2e() {
    let mut base = WordEngine::new("Contract v1");
    apply_word_ir(
        &mut base,
        &[
            WordIrAction::AddParagraph {
                text: Some("Opening clause.".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::SetParagraphLayout {
                index: 0,
                bidi: Some(true),
                drop_cap: Some(true),
            },
            WordIrAction::SetSection {
                orientation: None,
                page_width_pt: None,
                page_height_pt: None,
                margin_top_pt: None,
                margin_bottom_pt: None,
                margin_left_pt: None,
                margin_right_pt: None,
                columns: Some(2),
                header_text: None,
                footer_text: None,
                page_numbers: None,
                watermark: None,
                line_numbering: Some(true),
                page_border_color: Some("#1E293B".to_string()),
                break_type: Some(arunika_word::SectionBreakType::Continuous),
            },
            WordIrAction::SetProtection {
                protection: arunika_word::DocumentProtection::TrackedChanges,
            },
        ],
    )
    .unwrap();

    let bytes = export_docx_bytes(&base.doc).unwrap();
    let imported = import_docx_bytes(&bytes).unwrap();
    assert!(imported.section.line_numbering);
    assert_eq!(imported.section.page_border_color.as_deref(), Some("#1E293B"));
    assert_eq!(
        imported.section.break_type,
        arunika_word::SectionBreakType::Continuous
    );
    assert_eq!(
        imported.protection,
        arunika_word::DocumentProtection::TrackedChanges
    );
    if let Block::Para(p) = &imported.blocks[0] {
        assert!(p.props.bidi);
        assert!(p.props.drop_cap);
    } else {
        panic!("expected paragraph");
    }

    let mut revised = WordEngine::new("Contract v2");
    revised.add_paragraph(
        vec![arunika_word::Run::plain("Updated clause.")],
        arunika_word::ParaProps::default(),
        None,
    );
    let diff = base.doc.compare_with(&revised.doc, "Counsel");
    if let Block::Para(p) = &diff.blocks[0] {
        assert!(p.runs.iter().any(|r| {
            r.revision
                .as_ref()
                .is_some_and(|rv| rv.kind == arunika_word::RevisionKind::Delete)
        }));
        assert!(p.runs.iter().any(|r| {
            r.revision
                .as_ref()
                .is_some_and(|rv| rv.kind == arunika_word::RevisionKind::Insert)
        }));
    } else {
        panic!("expected diff paragraph");
    }
}

#[test]
fn oracle_stats_case_table_formulas_sort_and_convert_e2e() {
    let mut eng = WordEngine::new("Analytics");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddParagraph {
                text: Some("hello world. this is a clean test!".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::TransformCase {
                index: 0,
                case: arunika_word::TextCase::Title,
            },
            WordIrAction::AddTable {
                rows: vec![
                    vec!["Item".to_string(), "Score".to_string()],
                    vec!["Beta".to_string(), "10".to_string()],
                    vec!["Alpha".to_string(), "30".to_string()],
                    vec!["Total".to_string(), "".to_string()],
                ],
                has_header: true,
            },
            WordIrAction::EvalTableFormula {
                index: 1,
                row: 3,
                col: 1,
                formula: "=SUM(ABOVE)".to_string(),
            },
            WordIrAction::AddParagraph {
                text: Some("A,B\n1,2".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::ConvertTextToTable {
                index: 2,
                delimiter: ",".to_string(),
                has_header: true,
            },
            WordIrAction::SortTable {
                index: 2,
                col: 0,
                ascending: false,
            },
            WordIrAction::ConvertTableToText {
                index: 2,
                delimiter: "|".to_string(),
            },
        ],
    )
    .unwrap();

    if let Block::Para(p) = &eng.doc.blocks[0] {
        assert_eq!(p.text(), "Hello World. This Is A Clean Test!");
    } else {
        panic!("expected paragraph");
    }
    if let Block::Table(t) = &eng.doc.blocks[1] {
        assert_eq!(t.rows[3].cells[1].text(), "40");
    } else {
        panic!("expected table");
    }
    if let Block::Para(p) = &eng.doc.blocks[2] {
        assert_eq!(p.text(), "A|B\n1|2");
    } else {
        panic!("expected converted paragraph");
    }
    let st = eng.doc.stats();
    assert!(st.word_count >= 10);
    assert!(st.sentence_count >= 2);
    assert!(st.reading_time_minutes > 0.0);
}

#[test]
fn oracle_shapes_citations_bibliography_and_custom_styles_e2e() {
    let mut eng = WordEngine::new("Research Paper");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::DefineStyle {
                id: "CalloutStyle".to_string(),
                name: "Callout".to_string(),
                based_on: Some("Normal".to_string()),
                bold: true,
                italic: false,
                font_size_pt: Some(11.0),
                color: Some("#0F172A".to_string()),
                space_after_pt: Some(8.0),
            },
            WordIrAction::AddShape {
                shape_kind: arunika_word::ShapeKind::TextBox,
                text: "Executive Callout".to_string(),
                width_pt: 220.0,
                height_pt: 64.0,
                fill_color: Some("#EFF6FF".to_string()),
                border_color: Some("#3B82F6".to_string()),
            },
            WordIrAction::AddCitation {
                id: "knuth1984".to_string(),
                author: "Knuth, D. E.".to_string(),
                title: "The TeXbook".to_string(),
                year: "1984".to_string(),
                publisher: "Addison-Wesley".to_string(),
            },
            WordIrAction::AddBibliography {
                title: "References".to_string(),
                style: "APA".to_string(),
            },
        ],
    )
    .unwrap();

    assert!(eng.doc.to_markdown().contains("Executive Callout"));
    assert!(eng.doc.to_markdown().contains("Knuth, D. E."));

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let styles_xml = read_zip_part(&bytes, "word/styles.xml");
    assert!(styles_xml.contains("CalloutStyle"));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert_eq!(imported.styles.len(), 1);
    assert_eq!(imported.styles[0].id, "CalloutStyle");
    assert!(imported.styles[0].bold);
    assert!(matches!(
        &imported.blocks[0],
        Block::Shape { shape_kind: arunika_word::ShapeKind::TextBox, text, .. } if text == "Executive Callout"
    ));
    assert!(matches!(
        &imported.blocks[1],
        Block::Bibliography { title, style } if title == "References" && style == "APA"
    ));
}

#[test]
fn oracle_multisection_and_table_cell_borders_padding_e2e() {
    let mut eng = WordEngine::new("Multi-Section Report");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddParagraph {
                text: Some("Portrait Section 1".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::AddSectionBreak {
                orientation: Some(PageOrientation::Landscape),
                columns: Some(2),
                break_type: Some(arunika_word::SectionBreakType::NextPage),
                different_first_page: Some(true),
                different_odd_even: Some(true),
            },
            WordIrAction::AddTable {
                rows: vec![vec!["Cell A".to_string(), "Cell B".to_string()]],
                has_header: false,
            },
            WordIrAction::SetTableCellStyle {
                index: 2,
                row: 0,
                col: 0,
                padding_pt: Some(6.0),
                border_color: Some("#2563EB".to_string()),
            },
        ],
    )
    .unwrap();

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let imported = import_docx_bytes(&bytes).unwrap();
    assert!(matches!(
        &imported.blocks[1],
        Block::SectionBreak(sec)
            if sec.orientation == PageOrientation::Landscape
            && sec.columns == 2
            && sec.different_first_page
    ));
    if let Block::Table(t) = &imported.blocks[2] {
        assert_eq!(t.rows[0].cells[0].padding_pt, Some(6.0));
        assert_eq!(
            t.rows[0].cells[0].border_color.as_deref(),
            Some("#2563EB")
        );
    } else {
        panic!("expected table");
    }
}

#[test]
fn oracle_fields_charts_and_smartart_e2e() {
    let mut eng = WordEngine::new("Charts & Cross-Refs");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddField {
                field_kind: arunika_word::FieldKind::Ref,
                target: "sec_intro".to_string(),
                label: "Section 1".to_string(),
            },
            WordIrAction::AddField {
                field_kind: arunika_word::FieldKind::Caption,
                target: "Figure".to_string(),
                label: "Figure 1: Revenue".to_string(),
            },
            WordIrAction::AddField {
                field_kind: arunika_word::FieldKind::IndexEntry,
                target: "Revenue".to_string(),
                label: "".to_string(),
            },
            WordIrAction::AddChart {
                title: "Q1-Q4 Revenue".to_string(),
                chart_kind: arunika_word::WordChartKind::Bar,
                categories: vec!["Q1".to_string(), "Q2".to_string()],
                series: vec![arunika_word::WordChartSeries {
                    name: "Sales".to_string(),
                    values: vec![120.0, 150.0],
                }],
            },
            WordIrAction::AddSmartArt {
                layout: arunika_word::SmartArtLayout::Process,
                items: vec!["Draft".to_string(), "Review".to_string(), "Publish".to_string()],
            },
        ],
    )
    .unwrap();

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let chart_xml = read_zip_part(&bytes, "word/charts/chart1.xml");
    assert!(chart_xml.contains("Q1-Q4 Revenue"));
    assert!(chart_xml.contains("150"));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert!(matches!(
        &imported.blocks[0],
        Block::Field { field_kind: arunika_word::FieldKind::Ref, target, label }
            if target == "SEC_INTRO" && label == "Section 1"
    ));
    assert!(matches!(
        &imported.blocks[3],
        Block::Chart { title, categories, series, .. }
            if title == "Q1-Q4 Revenue" && categories == &vec!["Q1".to_string(), "Q2".to_string()] && series.len() == 1
    ));
    assert!(matches!(
        &imported.blocks[4],
        Block::SmartArt { layout: arunika_word::SmartArtLayout::Process, items }
            if items == &vec!["Draft".to_string(), "Review".to_string(), "Publish".to_string()]
    ));
}

#[test]
fn oracle_odt_export_and_spellcheck_e2e() {
    let mut eng = WordEngine::new("ODT & Spellcheck");
    apply_word_ir(
        &mut eng,
        &[
            WordIrAction::AddParagraph {
                text: Some("Arunika executive report xyztypo".to_string()),
                runs: None,
                style_id: None,
                align: None,
                space_before_pt: None,
                space_after_pt: None,
                line_spacing: None,
                indent_left_pt: None,
                indent_first_pt: None,
                page_break_before: false,
                keep_with_next: false,
                shading: None,
                border_bottom: false,
                bookmark: None,
            },
            WordIrAction::AddDictionaryWord {
                word: "Arunika".to_string(),
            },
        ],
    )
    .unwrap();

    let issues = eng.doc.check_spelling(&[]);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].word, "xyztypo");

    let odt_bytes = arunika_word::export_odt_bytes(&eng.doc).unwrap();
    let content_xml = read_zip_part(&odt_bytes, "content.xml");
    assert!(content_xml.contains("Arunika executive report xyztypo"));
    let mimetype = read_zip_part(&odt_bytes, "mimetype");
    assert_eq!(mimetype, "application/vnd.oasis.opendocument.text");
}

#[test]
fn oracle_toc_insert_at_index_zero_and_auto_populate_e2e() {
    let mut eng = WordEngine::new("Existing Doc");
    eng.add_heading(1, "Bab 1 Pendahuluan");
    eng.add_heading(2, "1.1 Latar Belakang");
    eng.add_paragraph(vec![arunika_word::Run::plain("Isi paragraf.")], Default::default(), None);
    apply_word_ir(
        &mut eng,
        &[WordIrAction::AddToc {
            title: "Daftar Isi".to_string(),
            index: Some(0),
        }],
    )
    .unwrap();

    assert!(matches!(&eng.doc.blocks[0], Block::Toc { title } if title == "Daftar Isi"));
    let md = eng.doc.to_markdown();
    assert!(md.contains("- Bab 1 Pendahuluan"));
    assert!(md.contains("  - 1.1 Latar Belakang"));

    let bytes = export_docx_bytes(&eng.doc).unwrap();
    let doc_xml = read_zip_part(&bytes, "word/document.xml");
    assert!(doc_xml.contains("TOC1"));
    assert!(doc_xml.contains("Bab 1 Pendahuluan"));

    let imported = import_docx_bytes(&bytes).unwrap();
    assert!(matches!(&imported.blocks[0], Block::Toc { title } if title == "Daftar Isi"));
}
