use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use arunika_word::{
    Align, Block, ListKind, Paragraph, Run, Table, WordDocument, export_docx_bytes,
    import_docx_bytes,
};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordEditTarget {
    Para(usize),
    TableCell {
        block: usize,
        row: usize,
        col: usize,
    },
}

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
    editing: bool,
    dirty: bool,
    saving: bool,
    save_status: Option<(bool, String)>,
    edit_target: Option<WordEditTarget>,
    edit_input: Option<Entity<InputState>>,
    _edit_sub: Option<Subscription>,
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
            editing: false,
            dirty: false,
            saving: false,
            save_status: None,
            edit_target: None,
            edit_input: None,
            _edit_sub: None,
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
            editing: true,
            dirty: false,
            saving: false,
            save_status: None,
            edit_target: None,
            edit_input: None,
            _edit_sub: None,
            loading: false,
            error_msg: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn status_items(&self) -> Vec<SharedString> {
        let mut items = Vec::new();
        if let Some(s) = &self.loaded {
            items.push(format!("{} words", s.words).into());
            items.push(format!("{} paragraphs", s.paragraphs).into());
            if s.tables > 0 {
                items.push(format!("{} tables", s.tables).into());
            }
        }
        items.push(if self.dirty { "Modified" } else { "Saved" }.into());
        items.push("Document".into());
        items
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
                    v.dirty = false;
                    v.save_status = None;
                    v.edit_target = None;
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

    fn ensure_edit_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(existing) = &self.edit_input {
            return existing.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        let sub = cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            match event {
                InputEvent::Change => {
                    if let (Some(target), Some(inp)) = (this.edit_target, this.edit_input.as_ref()) {
                        let current = this.target_text(target);
                        let val = inp.read(cx).value().to_string();
                        if val != current {
                            this.dirty = true;
                            this.save_status = None;
                            cx.notify();
                        }
                    }
                }
                InputEvent::PressEnter { .. } => {
                    this.commit_active_edit(cx);
                    this.edit_target = None;
                    cx.notify();
                }
                _ => {}
            }
        });
        self.edit_input = Some(input.clone());
        self._edit_sub = Some(sub);
        input
    }

    fn target_text(&self, target: WordEditTarget) -> String {
        let Some(info) = &self.loaded else {
            return String::new();
        };
        read_word_target_text(&info.doc, target)
    }

    fn commit_active_edit(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.edit_target else {
            return;
        };
        let Some(inp) = self.edit_input.as_ref() else {
            return;
        };
        let new_val = inp.read(cx).value().to_string();
        let prev_val = self.target_text(target);
        if new_val == prev_val {
            return;
        }
        if let Some(info) = self.loaded.as_mut() {
            if apply_word_edit(&mut info.doc, target, &new_val) {
                info.words = info.doc.word_count();
                info.paragraphs = info.doc.paragraph_count();
                info.tables = info.doc.table_count();
                self.dirty = true;
                self.save_status = None;
            }
        }
    }

    fn begin_target_edit(
        &mut self,
        target: WordEditTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.edit_target.is_some() && self.edit_target != Some(target) {
            self.commit_active_edit(cx);
        }
        self.edit_target = Some(target);
        let val = self.target_text(target);
        let inp = self.ensure_edit_input(window, cx);
        inp.update(cx, |st, cx| {
            st.set_value(val, window, cx);
            st.focus(window, cx);
        });
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.file_path.is_empty() || self.saving {
            return;
        }
        self.commit_active_edit(cx);
        let Some(info) = &self.loaded else {
            return;
        };
        let doc = info.doc.clone();
        let path = self.file_path.clone();
        self.saving = true;
        self.save_status = None;
        cx.notify();
        let rx = self
            .engine
            .spawn_blocking(move || save_word_to_path(&doc, &path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.saving = false;
                    match res {
                        Ok(()) => {
                            v.dirty = false;
                            v.save_status = Some((
                                true,
                                rust_i18n::t!("viewers.common.saved").to_string(),
                            ));
                        }
                        Err(err) => {
                            v.save_status = Some((
                                false,
                                rust_i18n::t!("viewers.common.save_error", err = err).to_string(),
                            ));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

fn set_paragraph_text(para: &mut Paragraph, text: &str) {
    if let Some(first) = para.runs.first_mut() {
        first.text = text.to_string();
        para.runs.truncate(1);
    } else {
        para.runs.push(Run::plain(text));
    }
}

pub fn read_word_target_text(doc: &WordDocument, target: WordEditTarget) -> String {
    match target {
        WordEditTarget::Para(bi) => match doc.blocks.get(bi) {
            Some(Block::Para(p)) => p.text(),
            _ => String::new(),
        },
        WordEditTarget::TableCell { block, row, col } => match doc.blocks.get(block) {
            Some(Block::Table(t)) => t
                .rows
                .get(row)
                .and_then(|r| r.cells.get(col))
                .map(|c| c.text())
                .unwrap_or_default(),
            _ => String::new(),
        },
    }
}

pub fn apply_word_edit(doc: &mut WordDocument, target: WordEditTarget, text: &str) -> bool {
    match target {
        WordEditTarget::Para(bi) => {
            if let Some(Block::Para(p)) = doc.blocks.get_mut(bi) {
                set_paragraph_text(p, text);
                return true;
            }
            false
        }
        WordEditTarget::TableCell { block, row, col } => {
            let Some(Block::Table(t)) = doc.blocks.get_mut(block) else {
                return false;
            };
            let Some(cell) = t.rows.get_mut(row).and_then(|r| r.cells.get_mut(col)) else {
                return false;
            };
            if let Some(Block::Para(p)) = cell.blocks.iter_mut().find(|b| matches!(b, Block::Para(_))) {
                set_paragraph_text(p, text);
            } else {
                cell.blocks.push(Block::Para(Paragraph::with_text(text)));
            }
            true
        }
    }
}

pub fn save_word_to_path(doc: &WordDocument, path: &str) -> Result<(), String> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let bytes = if ext == "docx" {
        export_docx_bytes(doc)?
    } else {
        doc.plain_text().into_bytes()
    };
    std::fs::write(path, bytes).map_err(|e| e.to_string())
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

fn render_paragraph(
    para: &Paragraph,
    block_idx: usize,
    list_index: usize,
    editing: bool,
    edit_target: Option<WordEditTarget>,
    edit_input: Option<&Entity<InputState>>,
    cx: &mut Context<WordViewer>,
) -> impl IntoElement {
    let style_id = para.props.style_id.as_deref().unwrap_or("");
    let is_h1 = style_id.eq_ignore_ascii_case("Heading1") || style_id == "1";
    let is_h2 = style_id.eq_ignore_ascii_case("Heading2") || style_id == "2";
    let is_h3 = style_id.eq_ignore_ascii_case("Heading3") || style_id == "3";

    let target = WordEditTarget::Para(block_idx);
    if editing && edit_target == Some(target) {
        if let Some(inp) = edit_input {
            return div()
                .id(SharedString::from(format!("wv-p-edit-{}", block_idx)))
                .w_full()
                .px_2()
                .py_1()
                .rounded(px(4.0))
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().primary)
                .child(
                    Input::new(inp)
                        .appearance(false)
                        .bordered(false)
                        .small()
                        .w_full(),
                );
        }
    }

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
        .id(SharedString::from(format!("wv-p-{}", block_idx)))
        .w_full()
        .when(para.props.align == Align::Center, |d| d.text_center())
        .when(para.props.align == Align::Right, |d| d.text_right())
        .when(para.props.list_kind.is_some(), |d| d.pl_4())
        .when(para.props.border_bottom, |d| {
            d.pb_2().border_b_1().border_color(cx.theme().border)
        })
        .when(editing, |d| {
            d.rounded(px(4.0))
                .px_1()
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().background))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.begin_target_edit(target, window, cx);
                }))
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
        el = el.h(px(if editing { 20.0 } else { 10.0 }));
    } else {
        el = el
            .text_sm()
            .when(has_bold, |d| d.font_semibold())
            .text_color(cx.theme().foreground)
            .child(display);
    }
    el
}

fn render_table(
    table: &Table,
    block_idx: usize,
    editing: bool,
    edit_target: Option<WordEditTarget>,
    edit_input: Option<&Entity<InputState>>,
    cx: &mut Context<WordViewer>,
) -> impl IntoElement {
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
            let target = WordEditTarget::TableCell {
                block: block_idx,
                row: r_idx,
                col: c_idx,
            };
            let is_cell_edit = editing && edit_target == Some(target);
            let txt = cell.text();
            let cell_el = div()
                .id(SharedString::from(format!(
                    "wv-t-{}-{}-{}",
                    block_idx, r_idx, c_idx
                )))
                .flex_1()
                .min_w_0()
                .px_3()
                .py_2()
                .when(c_idx > 0, |d| d.border_l_1().border_color(cx.theme().border))
                .when(is_cell_edit, |d| {
                    d.px_1()
                        .py_1()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().primary)
                })
                .when(editing && !is_cell_edit, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(cx.theme().background))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.begin_target_edit(target, window, cx);
                        }))
                })
                .text_xs()
                .when(is_hdr, |d| d.font_semibold())
                .text_color(cx.theme().foreground);
            let cell_el = if is_cell_edit {
                if let Some(inp) = edit_input {
                    cell_el.child(
                        Input::new(inp)
                            .appearance(false)
                            .bordered(false)
                            .xsmall()
                            .w_full(),
                    )
                } else {
                    cell_el.child(txt)
                }
            } else {
                cell_el.child(txt)
            };
            r_div = r_div.child(cell_el);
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
                                .text_color(if self.dirty {
                                    cx.theme().primary
                                } else {
                                    cx.theme().muted_foreground
                                })
                                .child(if self.dirty {
                                    rust_i18n::t!("viewers.common.unsaved").to_string()
                                } else if self.editing {
                                    rust_i18n::t!("viewers.common.editing").to_string()
                                } else if self.file_path.is_empty() {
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
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .when_some(self.save_status.as_ref(), |bar, (ok, msg)| {
                            bar.child(
                                div()
                                    .text_xs()
                                    .text_color(if *ok {
                                        cx.theme().primary
                                    } else {
                                        cx.theme().danger
                                    })
                                    .child(msg.clone()),
                            )
                        })
                        .when(self.editing && !self.file_path.is_empty(), |bar| {
                            let btn = Button::new("word-save")
                                .icon(Icon::new(AssetIcon::Save).xsmall())
                                .label(rust_i18n::t!("viewers.common.save").to_string())
                                .xsmall()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save(cx);
                                }));
                            bar.child(if self.dirty { btn.primary() } else { btn.secondary() })
                        })
                        .child(
                            Button::new("word-toggle-edit")
                                .icon(if self.editing {
                                    Icon::new(IconName::Eye).xsmall()
                                } else {
                                    Icon::new(AssetIcon::Pencil).xsmall()
                                })
                                .label(if self.editing {
                                    rust_i18n::t!("viewers.common.view").to_string()
                                } else {
                                    rust_i18n::t!("viewers.common.edit").to_string()
                                })
                                .secondary()
                                .xsmall()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.editing {
                                        this.commit_active_edit(cx);
                                        this.edit_target = None;
                                        this.editing = false;
                                    } else {
                                        this.editing = true;
                                    }
                                    cx.notify();
                                })),
                        )
                        .when(!self.file_path.is_empty() && !self.editing, |bar| {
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

        let Some(info) = self.loaded.clone() else {
            return root;
        };
        let is_editing = self.editing;
        let edit_target = self.edit_target;
        let edit_input = self.edit_input.clone();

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
        for (block_idx, block) in info.doc.blocks.iter().enumerate() {
            match block {
                Block::Para(p) => {
                    if p.props.list_kind == Some(ListKind::Numbered) {
                        numbered_idx += 1;
                    } else {
                        numbered_idx = 0;
                    }
                    paper = paper.child(render_paragraph(
                        p,
                        block_idx,
                        numbered_idx,
                        is_editing,
                        edit_target,
                        edit_input.as_ref(),
                        cx,
                    ));
                }
                Block::Table(t) => {
                    numbered_idx = 0;
                    paper = paper.child(render_table(
                        t,
                        block_idx,
                        is_editing,
                        edit_target,
                        edit_input.as_ref(),
                        cx,
                    ));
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

    #[test]
    fn word_viewer_edits_and_saves_docx_roundtrip() {
        let mut eng = WordEngine::new("Surat");
        eng.add_heading(1, "Penawaran");
        eng.add_paragraph(
            vec![Run::plain("Harga awal Rp 100.000")],
            ParaProps::default(),
            None,
        );
        eng.append_table_from_strings(
            vec![
                vec!["Item".to_string(), "Qty".to_string()],
                vec!["Kursi".to_string(), "2".to_string()],
            ],
            true,
        );

        assert!(apply_word_edit(&mut eng.doc, WordEditTarget::Para(1), "Harga baru Rp 150.000"));
        assert!(apply_word_edit(
            &mut eng.doc,
            WordEditTarget::TableCell {
                block: 2,
                row: 1,
                col: 1,
            },
            "5",
        ));

        let tmp = std::env::temp_dir().join(format!("arunika_word_edit_{}.docx", std::process::id()));
        let tmp_str = tmp.to_string_lossy().to_string();
        save_word_to_path(&eng.doc, &tmp_str).unwrap();
        let reloaded = load_word_file(&tmp_str).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(read_word_target_text(&reloaded.doc, WordEditTarget::Para(1)), "Harga baru Rp 150.000");
        assert_eq!(
            read_word_target_text(
                &reloaded.doc,
                WordEditTarget::TableCell {
                    block: 2,
                    row: 1,
                    col: 1,
                },
            ),
            "5"
        );
    }
}
