pub mod engine;
pub mod ir;
pub mod model;
pub mod pptx;

pub use engine::DeckEngine;
pub use ir::{apply_deck_ir, ChartSeriesSpec, DeckIrAction, DeckIrSummary, DeckRunSpec};
pub use model::{
    ChartKind, ChartLegendPos, ChartSeries, ChartTrendline, DeckDocument, DeckTheme, ShapeKind,
    Slide, SlideAspect, SlideChart, SlideElement, SlideTransition, TextAlign, TextRun,
};
pub use pptx::{export_pptx_bytes, import_pptx_bytes};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_engine_undo_redo_and_pptx_roundtrip() {
        let mut eng = DeckEngine::new("Q4 Strategy");
        let s0 = eng.add_slide("Executive Summary", Some("FY26 Outlook".to_string()), Some("#F8FAFC".to_string()));
        eng.add_bullets(
            s0,
            vec!["Revenue up 42% YoY".to_string(), "Gross margin 68%".to_string()],
            48.0,
            120.0,
            864.0,
            240.0,
        )
        .unwrap();
        eng.add_table(
            s0,
            48.0,
            320.0,
            600.0,
            140.0,
            vec![
                vec!["Metric".to_string(), "Actual".to_string()],
                vec!["ARR".to_string(), "$18.4M".to_string()],
            ],
            true,
        )
        .unwrap();
        eng.set_notes(s0, "Highlight ARR beat.").unwrap();
        eng.set_transition(s0, SlideTransition::Fade).unwrap();

        assert_eq!(eng.doc.slides.len(), 1);
        assert!(eng.undo());
        assert_eq!(eng.doc.slides[0].transition, SlideTransition::None);
        assert!(eng.redo());
        assert_eq!(eng.doc.slides[0].transition, SlideTransition::Fade);

        let bytes = export_pptx_bytes(&eng.doc).unwrap();
        let imported = import_pptx_bytes(&bytes).unwrap();
        assert_eq!(imported.title, "Q4 Strategy");
        assert_eq!(imported.slides.len(), 1);
        assert_eq!(imported.slides[0].title, "Executive Summary");
        assert_eq!(imported.slides[0].subtitle.as_deref(), Some("FY26 Outlook"));
        assert_eq!(imported.slides[0].transition, SlideTransition::Fade);
        assert_eq!(imported.slides[0].notes.as_deref(), Some("Highlight ARR beat."));
        assert!(imported.to_markdown().contains("Revenue up 42% YoY"));
    }

    #[test]
    fn deck_native_ooxml_charts_and_options_roundtrip() {
        let mut eng = DeckEngine::new("Chart Deck");
        let s0 = eng.add_slide("KPIs", None, None);
        eng.add_chart_spec(
            s0,
            60.0,
            110.0,
            420.0,
            260.0,
            SlideChart {
                kind: ChartKind::Waterfall,
                title: "ARR Bridge".to_string(),
                categories: vec!["Start".to_string(), "New".to_string(), "End".to_string()],
                series: vec![ChartSeries {
                    name: "USD M".to_string(),
                    values: vec![10.0, 4.5, 14.5],
                }],
                legend: ChartLegendPos::Right,
                show_data_labels: true,
                show_gridlines: true,
                x_axis_title: Some("Quarter".to_string()),
                y_axis_title: Some("ARR ($M)".to_string()),
                trendline: Some(ChartTrendline::Linear),
            },
        )
        .unwrap();

        let bytes = export_pptx_bytes(&eng.doc).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        assert!(archive.by_name("ppt/charts/chart1.xml").is_ok());

        let imported = import_pptx_bytes(&bytes).unwrap();
        assert_eq!(imported.slides.len(), 1);
        match &imported.slides[0].elements[0] {
            SlideElement::Chart { chart, .. } => {
                assert_eq!(chart.kind, ChartKind::Waterfall);
                assert_eq!(chart.title, "ARR Bridge");
                assert_eq!(chart.categories, vec!["Start", "New", "End"]);
                assert_eq!(chart.series[0].values, vec![10.0, 4.5, 14.5]);
                assert_eq!(chart.legend, ChartLegendPos::Right);
                assert!(chart.show_data_labels);
                assert!(chart.show_gridlines);
                assert_eq!(chart.x_axis_title.as_deref(), Some("Quarter"));
                assert_eq!(chart.y_axis_title.as_deref(), Some("ARR ($M)"));
                assert_eq!(chart.trendline, Some(ChartTrendline::Linear));
            }
            other => panic!("expected Chart, got {other:?}"),
        }
    }
}
