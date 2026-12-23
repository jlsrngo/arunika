use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use arunika_deck::{
    DeckDocument, PdfOptions, Slide, SlideElement, SlideLayout, SlideTransition, export_pdf_bytes,
    import_pptx_bytes,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::path::Path;

pub struct DeckViewer {
    engine: EngineBridge,
    file_path: String,
    title: SharedString,
    doc: Option<DeckDocument>,
    active_slide: usize,
    loading: bool,
    exporting_pdf: bool,
    export_status: Option<String>,
    error_msg: Option<String>,
}

impl DeckViewer {
    pub fn new(
        engine: EngineBridge,
        file_path: String,
        title: SharedString,
        cx: &mut Context<Self>,
    ) -> Self {
        let viewer = Self {
            engine,
            file_path,
            title,
            doc: None,
            active_slide: 0,
            loading: true,
            exporting_pdf: false,
            export_status: None,
            error_msg: None,
        };
        viewer.reload(cx);
        viewer
    }

    pub fn new_blank(
        engine: EngineBridge,
        title: SharedString,
        _cx: &mut Context<Self>,
    ) -> Self {
        let mut doc = DeckDocument::new(title.as_ref());
        doc.slides.push(Slide {
            title: rust_i18n::t!("viewers.deck.untitled_slide").to_string(),
            subtitle: Some(rust_i18n::t!("viewers.deck.blank_subtitle").to_string()),
            background_color: None,
            elements: Vec::new(),
            notes: None,
            transition: SlideTransition::None,
            transition_duration_ms: 0,
            advance_on_click: true,
            advance_after_ms: None,
            layout: SlideLayout::Title,
            section: None,
            animations: Vec::new(),
            hidden: false,
        });
        Self {
            engine,
            file_path: String::new(),
            title,
            doc: Some(doc),
            active_slide: 0,
            loading: false,
            exporting_pdf: false,
            export_status: None,
            error_msg: None,
        }
    }

    pub fn export_pdf(&mut self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() {
            return;
        }
        let Some(doc) = self.doc.clone() else {
            return;
        };
        if self.exporting_pdf {
            return;
        }
        self.exporting_pdf = true;
        self.export_status = Some(rust_i18n::t!("viewers.deck.exporting_pdf").to_string());
        cx.notify();

        let source_path = self.file_path.clone();
        let rx = self
            .engine
            .spawn_blocking(move || export_deck_to_pdf_file(&doc, &source_path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.exporting_pdf = false;
                    v.export_status = Some(match res {
                        Ok(out_path) => {
                            let name = Path::new(&out_path)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("deck.pdf");
                            rust_i18n::t!("viewers.deck.saved_file", name = name).to_string()
                        }
                        Err(err) => rust_i18n::t!("viewers.deck.pdf_error", err = err).to_string(),
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn status_items(&self) -> Vec<SharedString> {
        let mut items = Vec::new();
        let total = self.doc.as_ref().map(|d| d.slides.len()).unwrap_or(0);
        if total > 0 {
            let idx = self.active_slide.min(total - 1);
            items.push(format!("Slide {}/{}", idx + 1, total).into());
        }
        items.push("Presentation".into());
        items
    }

    pub fn reload(&self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() {
            return;
        }
        let path = self.file_path.clone();
        let rx = self.engine.spawn_blocking(move || load_deck_file(&path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    match res {
                        Ok(doc) => {
                            v.doc = Some(doc);
                            v.active_slide = 0;
                            v.error_msg = None;
                        }
                        Err(e) => {
                            v.doc = None;
                            v.error_msg = Some(e);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

pub fn export_deck_to_pdf_file(doc: &DeckDocument, source_path: &str) -> Result<String, String> {
    let bytes = export_pdf_bytes(doc, &PdfOptions::default())?;
    let out_path = Path::new(source_path).with_extension("pdf");
    std::fs::write(&out_path, bytes).map_err(|e| format!("Failed to write PDF: {}", e))?;
    Ok(out_path.to_string_lossy().to_string())
}

pub fn load_deck_file(path: &str) -> Result<DeckDocument, String> {
    let bytes = std::fs::read(path).map_err(|e| rust_i18n::t!("viewers.deck.read_error", err = e).to_string())?;
    let fallback = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Presentation");
    load_deck_bytes(&bytes, fallback)
}

pub fn load_deck_bytes(bytes: &[u8], fallback_title: &str) -> Result<DeckDocument, String> {
    let mut doc = import_pptx_bytes(bytes)?;
    if doc.title.trim().is_empty() {
        doc.title = fallback_title.to_string();
    }
    Ok(doc)
}

fn render_slide_element(el: &SlideElement, cx: &gpui_kit::App) -> impl IntoElement {
    match el {
        SlideElement::TextBox {
            paragraphs, bullet, ..
        } => {
            let mut box_el = div().v_flex().w_full().gap_1();
            for para in paragraphs {
                let line: String = para.iter().map(|r| r.text.as_str()).collect();
                let bold = para.iter().any(|r| r.bold);
                if line.trim().is_empty() {
                    continue;
                }
                let text = if *bullet {
                    format!("• {}", line)
                } else {
                    line
                };
                box_el = box_el.child(
                    div()
                        .text_sm()
                        .when(bold, |d| d.font_semibold())
                        .text_color(cx.theme().foreground)
                        .child(text),
                );
            }
            box_el.into_any_element()
        }
        SlideElement::Shape { text, .. } => {
            if text.trim().is_empty() {
                div().into_any_element()
            } else {
                div()
                    .p_3()
                    .rounded(px(6.0))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().primary)
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(text.clone())
                    .into_any_element()
            }
        }
        SlideElement::Table {
            rows, has_header, ..
        } => {
            let mut wrap = div()
                .v_flex()
                .w_full()
                .rounded(px(6.0))
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden();
            for (r_idx, row) in rows.iter().enumerate() {
                let is_hdr = *has_header && r_idx == 0;
                let mut r_div = div()
                    .h_flex()
                    .w_full()
                    .when(r_idx > 0, |d| d.border_t_1().border_color(cx.theme().border))
                    .when(is_hdr, |d| d.bg(cx.theme().background));
                for (c_idx, cell) in row.iter().enumerate() {
                    r_div = r_div.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_3()
                            .py_1p5()
                            .when(c_idx > 0, |d| d.border_l_1().border_color(cx.theme().border))
                            .text_xs()
                            .when(is_hdr, |d| d.font_semibold())
                            .text_color(cx.theme().foreground)
                            .child(cell.clone()),
                    );
                }
                wrap = wrap.child(r_div);
            }
            wrap.into_any_element()
        }
        SlideElement::Chart { chart, .. } => {
            let mut box_el = div()
                .v_flex()
                .gap_1()
                .p_3()
                .rounded(px(6.0))
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(rust_i18n::t!("viewers.common.chart_prefix", title = chart.title).to_string()),
                );
            if !chart.categories.is_empty() {
                box_el = box_el.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(chart.categories.join(" · ")),
                );
            }
            for s in &chart.series {
                box_el = box_el.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .font_features(tabular_nums())
                        .child(format!("{}: {:?}", s.name, s.values)),
                );
            }
            box_el.into_any_element()
        }
        SlideElement::SmartArt { items, .. } => div()
            .h_flex()
            .flex_wrap()
            .gap_2()
            .children(items.iter().map(|it| {
                div()
                    .px_2p5()
                    .py_1()
                    .rounded(px(6.0))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(it.clone())
            }))
            .into_any_element(),
        SlideElement::Image { alt, media_id, .. } => div()
            .p_2()
            .rounded(px(6.0))
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(if alt.is_empty() {
                rust_i18n::t!("viewers.deck.slide_image", id = media_id).to_string()
            } else {
                rust_i18n::t!("viewers.common.image_prefix", alt = alt).to_string()
            })
            .into_any_element(),
        SlideElement::Media { label, media_id, .. } => div()
            .p_2()
            .rounded(px(6.0))
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(if label.is_empty() {
                rust_i18n::t!("viewers.deck.media_prefix", label = media_id).to_string()
            } else {
                rust_i18n::t!("viewers.deck.media_prefix", label = label).to_string()
            })
            .into_any_element(),
    }
}

fn render_active_slide(slide: &Slide, cx: &gpui_kit::App) -> impl IntoElement {
    let mut stage = div()
        .v_flex()
        .w_full()
        .max_w(px(820.0))
        .min_h(px(440.0))
        .mx_auto()
        .p_6()
        .gap_3()
        .rounded(px(8.0))
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .v_flex()
                .gap_1()
                .pb_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_xl()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(if slide.title.is_empty() {
                            rust_i18n::t!("viewers.deck.untitled_slide").to_string()
                        } else {
                            slide.title.clone()
                        }),
                )
                .when_some(slide.subtitle.as_ref(), |this, sub| {
                    this.when(!sub.trim().is_empty(), |d| {
                        d.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(sub.clone()),
                        )
                    })
                }),
        );

    for el in &slide.elements {
        stage = stage.child(render_slide_element(el, cx));
    }

    if let Some(notes) = &slide.notes {
        if !notes.trim().is_empty() {
            stage = stage.child(
                div()
                    .mt_4()
                    .pt_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_semibold()
                            .text_color(cx.theme().muted_foreground)
                            .child(rust_i18n::t!("viewers.deck.speaker_notes").to_string()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(notes.clone()),
                    ),
            );
        }
    }

    stage
}

impl Render for DeckViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let slide_count = self.doc.as_ref().map(|d| d.slides.len()).unwrap_or(0);
        let active_idx = self.active_slide.min(slide_count.saturating_sub(1));

        let mut root = div()
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background);

        root = root.child(
            div()
                .h(px(36.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .gap_2()
                .bg(cx.theme().secondary)
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            Icon::new(IconName::LayoutDashboard)
                                .xsmall()
                                .text_color(cx.theme().primary),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(self.title.clone()),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded(px(4.0))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_size(px(10.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(if self.file_path.is_empty() {
                                    rust_i18n::t!("viewers.deck.blank_deck").to_string()
                                } else {
                                    rust_i18n::t!("viewers.common.read_only").to_string()
                                }),
                        )
                        .when(slide_count > 0, |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(rust_i18n::t!("viewers.deck.slide_counter", current = active_idx + 1, total = slide_count).to_string()),
                            )
                        }),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .when(slide_count > 1, |this| {
                            this.child(
                                Button::new("deck-prev")
                                    .label(rust_i18n::t!("viewers.common.prev").to_string())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_slide = this.active_slide.saturating_sub(1);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("deck-next")
                                    .label(rust_i18n::t!("viewers.common.next").to_string())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.active_slide + 1 < slide_count {
                                            this.active_slide += 1;
                                            cx.notify();
                                        }
                                    })),
                            )
                        })
                        .when_some(self.export_status.as_ref(), |this, status| {
                            this.child(
                                div()
                                    .px_2()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(status.clone()),
                            )
                        })
                        .when(self.doc.is_some() && !self.file_path.is_empty(), |this| {
                            this.child(
                                Button::new("deck-export-pdf")
                                    .label(if self.exporting_pdf {
                                        rust_i18n::t!("viewers.deck.exporting_ellipsis").to_string()
                                    } else {
                                        rust_i18n::t!("viewers.deck.export_pdf").to_string()
                                    })
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_pdf(cx);
                                    })),
                            )
                        })
                        .when(!self.file_path.is_empty(), |bar| {
                            bar.child(
                                Button::new("deck-reload")
                                    .icon(Icon::new(IconName::RefreshCw).xsmall())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reload(cx);
                                    })),
                            )
                        }),
                ),
        );

        if self.loading {
            return root.child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("viewers.deck.loading").to_string()),
            );
        }

        if let Some(err) = &self.error_msg {
            return root.child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(cx.theme().danger)
                            .child(rust_i18n::t!("viewers.deck.render_error").to_string()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(err.clone()),
                    ),
            );
        }

        let Some(doc) = &self.doc else {
            return root;
        };

        if doc.slides.is_empty() {
            return root.child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("viewers.deck.no_slides").to_string()),
            );
        }

        let mut rail = div().v_flex().gap_2().p_2();
        for (idx, sl) in doc.slides.iter().enumerate() {
            let selected = idx == active_idx;
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("deck-thumb-{}", idx)))
                    .v_flex()
                    .gap_1()
                    .p_2p5()
                    .rounded(px(6.0))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(if selected {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_slide = idx;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_semibold()
                                    .font_features(tabular_nums())
                                    .text_color(if selected {
                                        cx.theme().primary
                                    } else {
                                        cx.theme().muted_foreground
                                    })
                                    .child(rust_i18n::t!("viewers.deck.slide_label", num = idx + 1).to_string()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_features(tabular_nums())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(rust_i18n::t!("viewers.deck.elements_short", count = sl.elements.len()).to_string()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(if sl.title.is_empty() {
                                rust_i18n::t!("viewers.deck.untitled_slide").to_string()
                            } else {
                                sl.title.clone()
                            }),
                    ),
            );
        }

        let current_slide = &doc.slides[active_idx];
        root.child(
            div()
                .h_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(
                    div()
                        .w(px(210.0))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .bg(cx.theme().secondary)
                        .border_r_1()
                        .border_color(cx.theme().border)
                        .child(rail)
                        .overflow_y_scrollbar(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .p_6()
                        .child(render_active_slide(current_slide, cx))
                        .overflow_y_scrollbar(),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arunika_deck::{DeckEngine, export_pptx_bytes};

    #[test]
    fn deck_viewer_loads_pptx_readonly_slides_and_notes() {
        let mut eng = DeckEngine::new("Q4 Review");
        let s0 = eng.add_slide("Revenue Summary", Some("FY26".to_string()), None);
        eng.add_bullets(s0, vec!["Up 42% YoY".to_string()], 40.0, 100.0, 500.0, 200.0)
            .unwrap();
        eng.set_notes(s0, "Call out enterprise growth.").unwrap();
        let bytes = export_pptx_bytes(&eng.doc).unwrap();
        let doc = load_deck_bytes(&bytes, "Review").unwrap();
        assert_eq!(doc.slides.len(), 1);
        assert_eq!(doc.slides[0].title, "Revenue Summary");
        assert_eq!(
            doc.slides[0].notes.as_deref(),
            Some("Call out enterprise growth.")
        );
    }

    #[test]
    fn deck_viewer_exports_pdf_alongside_pptx() {
        let mut eng = DeckEngine::new("Export Check");
        let s0 = eng.add_slide("Executive Summary", None, None);
        eng.add_bullets(s0, vec!["Margin +12%".to_string()], 40.0, 100.0, 500.0, 200.0)
            .unwrap();
        let temp_dir = std::env::temp_dir().join("arunika_deck_viewer_pdf_test");
        let _ = std::fs::create_dir_all(&temp_dir);
        let pptx_path = temp_dir.join("summary.pptx");
        let out_pdf = export_deck_to_pdf_file(&eng.doc, &pptx_path.to_string_lossy()).unwrap();
        let pdf_bytes = std::fs::read(&out_pdf).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-"));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
