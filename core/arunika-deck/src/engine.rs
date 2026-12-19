use crate::model::{
    AnimClass, AnimKind, AnimStart, ChartKind, ChartLegendPos, ChartSeries, DeckDocument,
    DeckTheme, MediaKind, ShapeKind, Slide, SlideAnimation, SlideAspect, SlideChart, SlideElement,
    SlideLayout, SlideTransition, SmartArtKind, TextAlign, TextRun,
};

#[derive(Clone, Debug)]
pub struct DeckEngine {
    pub doc: DeckDocument,
    undo_stack: Vec<DeckDocument>,
    redo_stack: Vec<DeckDocument>,
}

impl DeckEngine {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            doc: DeckDocument::new(title),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn from_doc(doc: DeckDocument) -> Self {
        Self {
            doc,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    fn snapshot(&mut self) {
        self.undo_stack.push(self.doc.clone());
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.doc.clone());
            self.doc = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.doc.clone());
            self.doc = next;
            true
        } else {
            false
        }
    }

    pub fn add_slide(
        &mut self,
        title: impl Into<String>,
        subtitle: Option<String>,
        background_color: Option<String>,
    ) -> usize {
        self.snapshot();
        self.doc.slides.push(Slide {
            title: title.into(),
            subtitle,
            background_color,
            advance_on_click: true,
            ..Default::default()
        });
        self.doc.slides.len() - 1
    }

    pub fn remove_slide(&mut self, slide_index: usize) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        self.doc.slides.remove(slide_index);
        Ok(())
    }

    pub fn duplicate_slide(&mut self, slide_index: usize) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        let cloned = self.doc.slides[slide_index].clone();
        self.doc.slides.insert(slide_index + 1, cloned);
        Ok(slide_index + 1)
    }

    pub fn reorder_slide(&mut self, from: usize, to: usize) -> Result<(), String> {
        if from >= self.doc.slides.len() || to >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index out of bounds ({from} -> {to})"));
        }
        self.snapshot();
        let s = self.doc.slides.remove(from);
        self.doc.slides.insert(to, s);
        Ok(())
    }

    pub fn set_slide_title(
        &mut self,
        slide_index: usize,
        title: impl Into<String>,
        subtitle: Option<String>,
    ) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        self.doc.slides[slide_index].title = title.into();
        if subtitle.is_some() {
            self.doc.slides[slide_index].subtitle = subtitle;
        }
        Ok(())
    }

    pub fn add_textbox(
        &mut self,
        slide_index: usize,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        paragraphs: Vec<Vec<TextRun>>,
        align: TextAlign,
        fill_color: Option<String>,
        bullet: bool,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        let slide = &mut self.doc.slides[slide_index];
        slide.elements.push(SlideElement::TextBox {
            x_pt,
            y_pt,
            w_pt: w_pt.max(20.0),
            h_pt: h_pt.max(16.0),
            paragraphs,
            align,
            fill_color,
            bullet,
        });
        Ok(slide.elements.len() - 1)
    }

    pub fn add_bullets(
        &mut self,
        slide_index: usize,
        items: Vec<String>,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
    ) -> Result<usize, String> {
        let paragraphs = items
            .into_iter()
            .map(|t| vec![TextRun::plain(t)])
            .collect::<Vec<_>>();
        self.add_textbox(
            slide_index,
            x_pt,
            y_pt,
            w_pt,
            h_pt,
            paragraphs,
            TextAlign::Left,
            None,
            true,
        )
    }

    pub fn add_shape(
        &mut self,
        slide_index: usize,
        shape: ShapeKind,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        fill_color: Option<String>,
        line_color: Option<String>,
        text: String,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        let slide = &mut self.doc.slides[slide_index];
        slide.elements.push(SlideElement::Shape {
            shape,
            x_pt,
            y_pt,
            w_pt: w_pt.max(8.0),
            h_pt: h_pt.max(2.0),
            fill_color,
            line_color,
            text,
            opacity: None,
            rotation_deg: None,
            gradient_end_color: None,
            gradient_angle_deg: None,
            line_dashed: None,
        });
        Ok(slide.elements.len() - 1)
    }

    pub fn add_table(
        &mut self,
        slide_index: usize,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        rows: Vec<Vec<String>>,
        has_header: bool,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        if rows.is_empty() || rows.iter().any(|r| r.is_empty()) {
            return Err("[CHECK] table requires non-empty rows and columns".to_string());
        }
        self.snapshot();
        let slide = &mut self.doc.slides[slide_index];
        slide.elements.push(SlideElement::Table {
            x_pt,
            y_pt,
            w_pt: w_pt.max(60.0),
            h_pt: h_pt.max(30.0),
            rows,
            has_header,
        });
        Ok(slide.elements.len() - 1)
    }

    pub fn add_image(
        &mut self,
        slide_index: usize,
        media_id: impl Into<String>,
        bytes: Vec<u8>,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        alt: impl Into<String>,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        if bytes.is_empty() {
            return Err("[CHECK] add_image requires non-empty bytes".to_string());
        }
        self.snapshot();
        let id = media_id.into();
        self.doc.media.insert(id.clone(), bytes);
        let slide = &mut self.doc.slides[slide_index];
        slide.elements.push(SlideElement::Image {
            media_id: id,
            x_pt,
            y_pt,
            w_pt: w_pt.max(16.0),
            h_pt: h_pt.max(16.0),
            alt: alt.into(),
        });
        Ok(slide.elements.len() - 1)
    }

    pub fn add_chart(
        &mut self,
        slide_index: usize,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        kind: ChartKind,
        title: String,
        categories: Vec<String>,
        series: Vec<ChartSeries>,
    ) -> Result<usize, String> {
        self.add_chart_spec(
            slide_index,
            x_pt,
            y_pt,
            w_pt,
            h_pt,
            SlideChart {
                kind,
                title,
                categories,
                series,
                legend: ChartLegendPos::Bottom,
                show_data_labels: false,
                show_gridlines: true,
                x_axis_title: None,
                y_axis_title: None,
                trendline: None,
            },
        )
    }

    pub fn add_chart_spec(
        &mut self,
        slide_index: usize,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        chart: SlideChart,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        if chart.categories.is_empty() || chart.series.is_empty() {
            return Err("[CHECK] chart requires non-empty categories and series".to_string());
        }
        self.snapshot();
        let slide = &mut self.doc.slides[slide_index];
        slide.elements.push(SlideElement::Chart {
            x_pt,
            y_pt,
            w_pt: w_pt.max(120.0),
            h_pt: h_pt.max(90.0),
            chart,
        });
        Ok(slide.elements.len() - 1)
    }

    pub fn set_notes(&mut self, slide_index: usize, notes: impl Into<String>) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        self.doc.slides[slide_index].notes = Some(notes.into());
        Ok(())
    }

    pub fn set_transition(
        &mut self,
        slide_index: usize,
        transition: SlideTransition,
    ) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        self.doc.slides[slide_index].transition = transition;
        Ok(())
    }

    pub fn set_background(
        &mut self,
        slide_index: usize,
        background_color: Option<String>,
    ) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        self.doc.slides[slide_index].background_color = background_color;
        Ok(())
    }

    pub fn set_theme(&mut self, theme: DeckTheme, aspect: Option<SlideAspect>) {
        self.snapshot();
        self.doc.theme = theme;
        if let Some(a) = aspect {
            self.doc.aspect = a;
        }
    }

    pub fn find_replace(&mut self, find: &str, replace: &str, case_sensitive: bool) -> usize {
        self.snapshot();
        self.doc.find_replace(find, replace, case_sensitive)
    }

    pub fn add_smartart(
        &mut self,
        slide_index: usize,
        smart_kind: SmartArtKind,
        items: Vec<String>,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        if items.is_empty() {
            return Err("[CHECK] add_smartart requires non-empty items".to_string());
        }
        self.snapshot();
        let slide = &mut self.doc.slides[slide_index];
        slide.elements.push(SlideElement::SmartArt {
            smart_kind,
            items,
            x_pt,
            y_pt,
            w_pt: w_pt.max(120.0),
            h_pt: h_pt.max(80.0),
        });
        Ok(slide.elements.len() - 1)
    }

    pub fn add_media(
        &mut self,
        slide_index: usize,
        media_id: impl Into<String>,
        media_kind: MediaKind,
        bytes: Vec<u8>,
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        h_pt: f32,
        label: impl Into<String>,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        if bytes.is_empty() {
            return Err("[CHECK] add_media requires non-empty bytes".to_string());
        }
        self.snapshot();
        let id = media_id.into();
        self.doc.media.insert(id.clone(), bytes);
        let slide = &mut self.doc.slides[slide_index];
        slide.elements.push(SlideElement::Media {
            media_id: id,
            media_kind,
            x_pt,
            y_pt,
            w_pt: w_pt.max(24.0),
            h_pt: h_pt.max(24.0),
            label: label.into(),
        });
        Ok(slide.elements.len() - 1)
    }

    pub fn add_animation(
        &mut self,
        slide_index: usize,
        element_index: usize,
        kind: AnimKind,
        class: AnimClass,
        start: AnimStart,
        delay_ms: u32,
        duration_ms: u32,
    ) -> Result<usize, String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        if element_index >= self.doc.slides[slide_index].elements.len() {
            return Err(format!("[CHECK] element index {element_index} out of bounds"));
        }
        self.snapshot();
        let slide = &mut self.doc.slides[slide_index];
        slide.animations.push(SlideAnimation {
            element_index,
            kind,
            class,
            start,
            delay_ms,
            duration_ms: duration_ms.max(50),
        });
        Ok(slide.animations.len() - 1)
    }

    pub fn set_section(&mut self, slide_index: usize, section: Option<String>) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        self.doc.slides[slide_index].section = section;
        Ok(())
    }

    pub fn set_layout(&mut self, slide_index: usize, layout: SlideLayout) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        self.doc.slides[slide_index].layout = layout;
        Ok(())
    }

    pub fn set_transition_options(
        &mut self,
        slide_index: usize,
        transition: SlideTransition,
        duration_ms: u32,
        advance_on_click: bool,
        advance_after_ms: Option<u32>,
    ) -> Result<(), String> {
        if slide_index >= self.doc.slides.len() {
            return Err(format!("[CHECK] slide index {slide_index} out of bounds"));
        }
        self.snapshot();
        let s = &mut self.doc.slides[slide_index];
        s.transition = transition;
        s.transition_duration_ms = duration_ms;
        s.advance_on_click = advance_on_click;
        s.advance_after_ms = advance_after_ms;
        Ok(())
    }
}
