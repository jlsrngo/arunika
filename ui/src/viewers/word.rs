use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use arunika_word::{
    Align, Block, ListKind, Paragraph, Table, WordDocument, import_docx_bytes,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct WordViewerSummary {
    pub title: String,
    pub author: String,
    pub words: usize,
    pub paragraphs: usize,
    pub tables: usize,
    pub doc: WordDocument,
}

pub struct WordViewer {
    engine: EngineBridge,
    file_path: String,
    title: SharedString,
    loaded: Option<WordViewerSummary>,
    loading: bool,
    error_msg: Option<String>,
}

impl WordViewer {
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
            loaded: None,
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
        let mut doc = WordDocument::new(title.as_ref());
        doc.blocks.push(Block::Para(Paragraph::with_text(
            &rust_i18n::t!("viewers.word.blank_hint").to_string(),
        )));
        let summary = WordViewerSummary {
            title: title.to_string(),
            author: doc.author.clone(),
            words: doc.word_count(),
            paragraphs: doc.paragraph_count(),
            tables: doc.table_count(),
            doc,
        };
        Self {
            engine,
            file_path: String::new(),
            title,
            loaded: Some(summary),
            loading: false,
            error_msg: None,
        }
    }

    pub fn reload(&self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() {
            return;
        }
        let path = self.file_path.clone();
        let rx = self.engine.spawn_blocking(move || load_word_file(&path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    match res {
                        Ok(summary) => {
                            v.loaded = Some(summary);
                            v.error_msg = None;
                        }
                        Err(e) => {
                            v.loaded = None;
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

pub fn load_word_file(path: &str) -> Result<WordViewerSummary, String> {
    let bytes = std::fs::read(path).map_err(|e| rust_i18n::t!("viewers.word.read_error", err = e).to_string())?;
    let fallback_title = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document")
        .to_string();
    load_word_bytes(&bytes, &fallback_title)
}

pub fn load_word_bytes(bytes: &[u8], fallback_title: &str) -> Result<WordViewerSummary, String> {
    let doc = if bytes.starts_with(b"PK") {
        import_docx_bytes(bytes)?
    } else {
        let text = String::from_utf8_lossy(bytes);
        let mut doc = WordDocument::new(fallback_title);
        for line in text.lines() {
            doc.blocks.push(Block::Para(Paragraph::with_text(line)));
        }
        doc
    };
    let words = doc.word_count();
    let paragraphs = doc.paragraph_count();
    let tables = doc.table_count();
    let title = if doc.title.trim().is_empty() {
        fallback_title.to_string()
    } else {
        doc.title.clone()
    };
    Ok(WordViewerSummary {
        title,
        author: doc.author.clone(),
        words,
        paragraphs,
        tables,
        doc,
    })
}

fn render_paragraph(para: &Paragraph, list_index: usize, cx: &gpui_kit::App) -> impl IntoElement {
    let style_id = para.props.style_id.as_deref().unwrap_or("");
    let is_h1 = style_id.eq_ignore_ascii_case("Heading1") || style_id == "1";
    let is_h2 = style_id.eq_ignore_ascii_case("Heading2") || style_id == "2";
    let is_h3 = style_id.eq_ignore_ascii_case("Heading3") || style_id == "3";

    let text = para.text();
    let has_bold = para.runs.iter().any(|r| r.props.bold);
    let prefix = match para.props.list_kind {
        Some(ListKind::Bullet) => Some("• ".to_string()),
        Some(ListKind::Numbered) => Some(format!("{}. ", list_index)),
        None => None,
    };
    let display = if let Some(p) = prefix {
        format!("{}{}", p, text)
    } else {
        text
    };

    let mut el = div()
        .w_full()
        .when(para.props.align == Align::Center, |d| d.text_center())
        .when(para.props.align == Align::Right, |d| d.text_right())
        .when(para.props.list_kind.is_some(), |d| d.pl_4())
        .when(para.props.border_bottom, |d| {
            d.pb_2().border_b_1().border_color(cx.theme().border)
        });

    if is_h1 {
        el = el
            .pt_2()
            .pb_1()
            .text_xl()
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(display);
    } else if is_h2 {
        el = el
            .pt_2()
            .text_base()
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(display);
    } else if is_h3 {
        el = el
            .pt_1()
            .text_sm()
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(display);
    } else if display.trim().is_empty() {
        el = el.h(px(10.0));
    } else {
        el = el
            .text_sm()
            .when(has_bold, |d| d.font_semibold())
            .text_color(cx.theme().foreground)
            .child(display);
    }
    el
}

fn render_table(table: &Table, cx: &gpui_kit::App) -> impl IntoElement {
    let mut wrap = div()
        .v_flex()
        .w_full()
        .rounded(px(6.0))
        .border_1()
        .border_color(cx.theme().border)
        .overflow_hidden();

    for (r_idx, row) in table.rows.iter().enumerate() {
        let is_hdr = row.is_header || r_idx == 0;
        let mut r_div = div()
            .h_flex()
            .w_full()
            .when(r_idx > 0, |d| d.border_t_1().border_color(cx.theme().border))
            .when(is_hdr || (table.banded_rows && r_idx % 2 == 1), |d| {
                d.bg(cx.theme().secondary)
            });

        for (c_idx, cell) in row.cells.iter().enumerate() {
            let txt = cell.text();
            r_div = r_div.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px_3()
                    .py_2()
                    .when(c_idx > 0, |d| d.border_l_1().border_color(cx.theme().border))
                    .text_xs()
                    .when(is_hdr, |d| d.font_semibold())
                    .text_color(cx.theme().foreground)
                    .child(txt),
            );
        }
        wrap = wrap.child(r_div);
    }
    wrap
}

impl Render for WordViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                                    rust_i18n::t!("viewers.word.blank_doc").to_string()
                                } else {
                                    rust_i18n::t!("viewers.common.read_only").to_string()
                                }),
                        )
                        .when_some(self.loaded.as_ref(), |this, info| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(
                                        rust_i18n::t!(
                                            "viewers.word.summary",
                                            words = info.words,
                                            paragraphs = info.paragraphs,
                                            tables = info.tables
                                        )
                                        .to_string(),
                                    ),
                            )
                        }),
                )
                .when(!self.file_path.is_empty(), |bar| {
                    bar.child(
                        Button::new("word-reload")
                            .icon(Icon::new(IconName::RefreshCw).xsmall())
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload(cx);
                            })),
                    )
                }),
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
                    .child(rust_i18n::t!("viewers.word.loading").to_string()),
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
                            .child(rust_i18n::t!("viewers.word.render_error").to_string()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(err.clone()),
                    ),
            );
        }

        let Some(info) = &self.loaded else {
            return root;
        };

        let mut paper = div()
            .v_flex()
            .w_full()
            .max_w(px(780.0))
            .mx_auto()
            .p_6()
            .gap_3()
            .rounded(px(8.0))
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border);

        if !info.title.is_empty() || !info.author.is_empty() {
            paper = paper.child(
                div()
                    .v_flex()
                    .gap_0p5()
                    .pb_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(info.title.clone()),
                    )
                    .when(!info.author.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(rust_i18n::t!("viewers.word.author_prefix", author = info.author).to_string()),
                        )
                    }),
            );
        }

        let mut numbered_idx = 0usize;
        for block in &info.doc.blocks {
            match block {
                Block::Para(p) => {
                    if p.props.list_kind == Some(ListKind::Numbered) {
                        numbered_idx += 1;
                    } else {
                        numbered_idx = 0;
                    }
                    paper = paper.child(render_paragraph(p, numbered_idx, cx));
                }
                Block::Table(t) => {
                    numbered_idx = 0;
                    paper = paper.child(render_table(t, cx));
                }
                Block::PageBreak | Block::SectionBreak(_) => {
                    numbered_idx = 0;
                    paper = paper.child(
                        div()
                            .w_full()
                            .py_2()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().h(px(1.0)).bg(cx.theme().border))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(rust_i18n::t!("viewers.word.page_break").to_string()),
                            )
                            .child(div().flex_1().h(px(1.0)).bg(cx.theme().border)),
                    );
                }
                Block::Toc { title } => {
                    paper = paper.child(
                        div()
                            .p_3()
                            .rounded(px(6.0))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(if title.is_empty() {
                                rust_i18n::t!("viewers.word.toc_default").to_string()
                            } else {
                                title.clone()
                            }),
                    );
                }
                Block::Equation { latex } => {
                    paper = paper.child(
                        div()
                            .p_2()
                            .rounded(px(6.0))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(latex.clone()),
                    );
                }
                Block::Shape { text, .. } => {
                    if !text.trim().is_empty() {
                        paper = paper.child(
                            div()
                                .p_3()
                                .rounded(px(6.0))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().primary)
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(text.clone()),
                        );
                    }
                }
                Block::Chart {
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
                    paper = paper.child(cbox);
                }
                Block::SmartArt { items, .. } => {
                    paper = paper.child(
                        div()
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
                            })),
                    );
                }
                Block::Image { alt, media_id, .. } => {
                    paper = paper.child(
                        div()
                            .p_2()
                            .rounded(px(6.0))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(if alt.is_empty() {
                                rust_i18n::t!("viewers.word.embedded_image", id = media_id).to_string()
                            } else {
                                rust_i18n::t!("viewers.common.image_prefix", alt = alt).to_string()
                            }),
                    );
                }
                Block::ContentControl { alias, tag, value, .. } => {
                    paper = paper.child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(format!(
                                "{}: {}",
                                if alias.is_empty() { tag } else { alias },
                                value
                            )),
                    );
                }
                Block::Bibliography { title, .. } => {
                    paper = paper.child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().muted_foreground)
                            .child(title.clone()),
                    );
                }
                Block::Field { label, target, .. } => {
                    paper = paper.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().primary)
                            .child(if label.is_empty() { target.clone() } else { label.clone() }),
                    );
                }
            }
        }

        if !info.doc.footnotes.is_empty() || !info.doc.comments.is_empty() {
            let mut notes = div()
                .v_flex()
                .gap_1()
                .pt_3()
                .mt_2()
                .border_t_1()
                .border_color(cx.theme().border);
            for fn_item in &info.doc.footnotes {
                notes = notes.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("[{}] {}", fn_item.id, fn_item.text)),
                );
            }
            for c_item in &info.doc.comments {
                notes = notes.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(rust_i18n::t!("viewers.word.note_prefix", author = c_item.author, text = c_item.text).to_string()),
                );
            }
            paper = paper.child(notes);
        }

        root.child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .p_6()
                .child(paper)
                .overflow_y_scrollbar(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arunika_word::{ParaProps, Run, WordEngine, export_docx_bytes};

    #[test]
    fn word_viewer_loads_docx_readonly_summary_and_blocks() {
        let mut eng = WordEngine::new("Compliance Memo");
        eng.add_heading(1, "Policy Update");
        eng.add_paragraph(
            vec![Run::plain("All invoices require dual verification.")],
            ParaProps::default(),
            None,
        );
        eng.append_table_from_strings(
            vec![
                vec!["Step".to_string(), "Owner".to_string()],
                vec!["1".to_string(), "Finance".to_string()],
            ],
            true,
        );
        let bytes = export_docx_bytes(&eng.doc).unwrap();
        let loaded = load_word_bytes(&bytes, "Memo").unwrap();
        assert_eq!(loaded.title, "Compliance Memo");
        assert_eq!(loaded.tables, 1);
        assert!(loaded.words >= 7);
    }
}
