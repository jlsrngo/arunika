use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use arunika_pdf::{PdfDocument, PdfElement, PdfPage, import_pdf_bytes};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::path::Path;

pub struct PdfViewer {
    engine: EngineBridge,
    file_path: String,
    title: SharedString,
    doc: Option<PdfDocument>,
    active_page: usize,
    zoom_pct: u32,
    loading: bool,
    error_msg: Option<String>,
}

impl PdfViewer {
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
            active_page: 0,
            zoom_pct: 100,
            loading: true,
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
        let mut doc = PdfDocument::new(title.as_ref());
        doc.pages.push(PdfPage::default());
        Self {
            engine,
            file_path: String::new(),
            title,
            doc: Some(doc),
            active_page: 0,
            zoom_pct: 100,
            loading: false,
            error_msg: None,
        }
    }

    pub fn status_items(&self) -> Vec<SharedString> {
        let mut items = Vec::new();
        let total = self.doc.as_ref().map(|d| d.pages.len()).unwrap_or(0);
        if total > 0 {
            let idx = self.active_page.min(total - 1);
            items.push(format!("Page {}/{}", idx + 1, total).into());
        }
        items.push(format!("{}%", self.zoom_pct).into());
        items.push("PDF".into());
        items
    }

    pub fn reload(&self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() {
            return;
        }
        let path = self.file_path.clone();
        let rx = self.engine.spawn_blocking(move || load_pdf_file(&path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    match res {
                        Ok(doc) => {
                            v.doc = Some(doc);
                            v.active_page = 0;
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

pub fn load_pdf_file(path: &str) -> Result<PdfDocument, String> {
    let bytes = std::fs::read(path).map_err(|e| rust_i18n::t!("viewers.pdf.read_error", err = e).to_string())?;
    let fallback = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document");
    load_pdf_bytes(&bytes, fallback)
}

pub fn load_pdf_bytes(bytes: &[u8], fallback_title: &str) -> Result<PdfDocument, String> {
    let mut doc = import_pdf_bytes(bytes)?;
    if doc.title.trim().is_empty() {
        doc.title = fallback_title.to_string();
    }
    Ok(doc)
}

fn render_pdf_element(el: &PdfElement, cx: &gpui_kit::App) -> impl IntoElement {
    match el {
        PdfElement::Heading { level, text, .. } => {
            let el_div = div()
                .w_full()
                .font_semibold()
                .text_color(cx.theme().foreground);
            match level {
                1 => el_div.pt_2().text_xl().child(text.clone()).into_any_element(),
                2 => el_div.pt_1().text_base().child(text.clone()).into_any_element(),
                _ => el_div.pt_1().text_sm().child(text.clone()).into_any_element(),
            }
        }
        PdfElement::Text { text, bold, .. } => div()
            .w_full()
            .text_sm()
            .when(*bold, |d| d.font_semibold())
            .text_color(cx.theme().foreground)
            .child(text.clone())
            .into_any_element(),
        PdfElement::Table {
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
        PdfElement::Chart {
            title,
            categories,
            series,
            ..
        } => {
            let mut cbox = div()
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
                        .child(rust_i18n::t!("viewers.common.chart_prefix", title = title).to_string()),
                );
            if !categories.is_empty() {
                cbox = cbox.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(categories.join(" · ")),
                );
            }
            for s in series {
                cbox = cbox.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .font_features(tabular_nums())
                        .child(format!("{}: {:?}", s.name, s.values)),
                );
            }
            cbox.into_any_element()
        }
        PdfElement::Shape { w_pt, h_pt, .. } => div()
            .px_2()
            .py_1()
            .rounded(px(4.0))
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(rust_i18n::t!("viewers.pdf.vector_shape", w = format!("{:.0}", w_pt), h = format!("{:.0}", h_pt)).to_string())
            .into_any_element(),
    }
}

fn render_pdf_page(page: &PdfPage, zoom_pct: u32, cx: &gpui_kit::App) -> impl IntoElement {
    let paper_w = 720.0 * (zoom_pct as f32 / 100.0);
    let mut sheet = div()
        .v_flex()
        .w(px(paper_w))
        .min_h(px(620.0))
        .mx_auto()
        .p_6()
        .gap_3()
        .rounded(px(8.0))
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border);

    if let Some(hdr) = &page.header {
        if !hdr.trim().is_empty() {
            sheet = sheet.child(
                div()
                    .pb_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(hdr.clone()),
            );
        }
    }

    if let Some(wm) = &page.watermark {
        if !wm.trim().is_empty() {
            sheet = sheet.child(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded(px(4.0))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("viewers.pdf.watermark_prefix", text = wm).to_string()),
            );
        }
    }

    if page.elements.is_empty() {
        sheet = sheet.child(
            div()
                .flex_1()
                .v_flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(rust_i18n::t!("viewers.pdf.no_text").to_string()),
        );
    } else {
        for el in &page.elements {
            sheet = sheet.child(render_pdf_element(el, cx));
        }
    }

    if !page.annotations.is_empty() {
        let mut notes = div()
            .v_flex()
            .gap_1()
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().border);
        for ann in &page.annotations {
            notes = notes.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if ann.author.is_empty() {
                        ann.text.clone()
                    } else {
                        format!("{}: {}", ann.author, ann.text)
                    }),
            );
        }
        sheet = sheet.child(notes);
    }

    if let Some(ftr) = &page.footer {
        if !ftr.trim().is_empty() {
            sheet = sheet.child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(ftr.clone()),
            );
        }
    }

    sheet
}

impl Render for PdfViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page_count = self.doc.as_ref().map(|d| d.pages.len()).unwrap_or(0);
        let active_idx = self.active_page.min(page_count.saturating_sub(1));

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
                            Icon::new(IconName::FileText)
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
                                    rust_i18n::t!("viewers.pdf.blank_page").to_string()
                                } else {
                                    rust_i18n::t!("viewers.common.read_only").to_string()
                                }),
                        )
                        .when(page_count > 0, |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(rust_i18n::t!("viewers.pdf.page_counter", current = active_idx + 1, total = page_count).to_string()),
                            )
                        }),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .when(page_count > 1, |this| {
                            this.child(
                                Button::new("pdf-prev")
                                    .label(rust_i18n::t!("viewers.common.prev").to_string())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_page = this.active_page.saturating_sub(1);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("pdf-next")
                                    .label(rust_i18n::t!("viewers.common.next").to_string())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.active_page + 1 < page_count {
                                            this.active_page += 1;
                                            cx.notify();
                                        }
                                    })),
                            )
                        })
                        .child(
                            Button::new("pdf-zoom-out")
                                .label("-")
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.zoom_pct = this.zoom_pct.saturating_sub(15).max(70);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .px_1()
                                .text_xs()
                                .font_features(tabular_nums())
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{}%", self.zoom_pct)),
                        )
                        .child(
                            Button::new("pdf-zoom-in")
                                .label("+")
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.zoom_pct = (this.zoom_pct + 15).min(150);
                                    cx.notify();
                                })),
                        )
                        .when(!self.file_path.is_empty(), |bar| {
                            bar.child(
                                Button::new("pdf-reload")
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
                    .child(rust_i18n::t!("viewers.pdf.loading").to_string()),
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
                            .child(rust_i18n::t!("viewers.pdf.render_error").to_string()),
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

        if doc.pages.is_empty() {
            return root.child(
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("viewers.pdf.no_pages").to_string()),
            );
        }

        let mut rail = div().v_flex().gap_2().p_2();
        if !doc.bookmarks.is_empty() {
            rail = rail.child(
                div()
                    .px_1()
                    .text_size(px(10.0))
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("viewers.pdf.bookmarks").to_string()),
            );
            for (b_idx, bm) in doc.bookmarks.iter().enumerate() {
                let target_page = bm.page_index.min(doc.pages.len().saturating_sub(1));
                rail = rail.child(
                    Button::new(SharedString::from(format!("pdf-bm-{}", b_idx)))
                        .label(bm.title.clone())
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active_page = target_page;
                            cx.notify();
                        })),
                );
            }
        }
        for (idx, pg) in doc.pages.iter().enumerate() {
            let selected = idx == active_idx;
            let snippet = pg
                .plain_text()
                .lines()
                .next()
                .map(|s| s.to_string())
                .unwrap_or_else(|| rust_i18n::t!("viewers.pdf.page_fallback").to_string())
                .chars()
                .take(48)
                .collect::<String>();
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("pdf-page-{}", idx)))
                    .v_flex()
                    .gap_1()
                    .p_2()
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
                        this.active_page = idx;
                        cx.notify();
                    }))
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
                            .child(rust_i18n::t!("viewers.pdf.page_label", num = idx + 1).to_string()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(snippet),
                    ),
            );
        }

        let current_page = &doc.pages[active_idx];
        root.child(
            div()
                .h_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(
                    div()
                        .w(px(195.0))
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
                        .child(render_pdf_page(current_page, self.zoom_pct, cx))
                        .overflow_scrollbar(),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arunika_pdf::{PdfEngine, PdfPageSize, export_pdf_bytes};

    #[test]
    fn pdf_viewer_loads_pdf_bytes_readonly_pages() {
        let mut eng = PdfEngine::new("Financial Statement");
        let p0 = eng.add_page(PdfPageSize::A4);
        eng.add_heading(p0, 1, "Balance Sheet".to_string(), 54.0, 56.0, None)
            .unwrap();
        eng.add_text(
            p0,
            "Cash equivalents total Rp 1.500.000.".to_string(),
            54.0,
            92.0,
            11.0,
            false,
            false,
            None,
            Some(460.0),
        )
        .unwrap();
        let bytes = export_pdf_bytes(&eng.doc).unwrap();
        let loaded = load_pdf_bytes(&bytes, "Statement").unwrap();
        assert!(!loaded.pages.is_empty());
        assert!(loaded.plain_text().contains("Balance Sheet"));
    }
}
