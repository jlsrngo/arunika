pub mod model;

use crate::assets::arunika_logo;
use crate::components::icon_pill_button;
use crate::engine_bridge::EngineBridge;
use crate::panels::explorer::model::RecentCanvasItem;
use crate::panels::source_control::model::{
    ChangeStatus, DocumentChangeItem, count_line_delta, normalize_diff_path,
};
use crate::theme::tabular_nums;
use crate::viewers::deck::DeckViewer;
use crate::viewers::grid::GridViewer;
use crate::viewers::pdf::PdfViewer;
use crate::viewers::word::WordViewer;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, EditorState, InputEvent};
use gpui_kit::component::label::Label;
use gpui_kit::component::scroll::{ScrollableElement as _, Scrollbar, ScrollbarMode};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle, Window,
    div, prelude::FluentBuilder as _, px, relative, uniform_list,
};
use model::{
    CenterTabItem, TabKind, breadcrumb_segments, build_split_diff_rows, classify_tab_kind,
    parse_grid_diff_sheets,
};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum CenterPanelEvent {
    ActiveTabChanged {
        title: SharedString,
        line: usize,
        col: usize,
    },
    CursorMoved {
        line: usize,
        col: usize,
    },
    RequestOpenFolder,
    RequestQuickOpen,
    RequestToggleMaximize,
    RevertDiff(String),
    AcceptDiff(String),
    UnsavedChanged,
    FileSaved {
        path: String,
        had_pending_agent_change: bool,
        undo_snapshot: Option<String>,
    },
}

pub struct CenterPanel {
    engine: EngineBridge,
    workspace_root: Option<String>,
    tabs: Vec<CenterTabItem>,
    active_tab_id: Option<String>,
    editor_states: HashMap<String, Entity<EditorState>>,
    editor_subs: HashMap<String, Subscription>,
    grid_viewers: HashMap<String, Entity<GridViewer>>,
    word_viewers: HashMap<String, Entity<WordViewer>>,
    deck_viewers: HashMap<String, Entity<DeckViewer>>,
    pdf_viewers: HashMap<String, Entity<PdfViewer>>,
    word_wrap: bool,
    copied_notice: bool,
    empty_state_hidden: bool,
    diff_v_scroll: UniformListScrollHandle,
}

const EMPTY_STATE_MIN_WIDTH: f32 = 220.0;

impl EventEmitter<CenterPanelEvent> for CenterPanel {}

impl CenterPanel {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            engine,
            workspace_root,
            tabs: Vec::new(),
            active_tab_id: None,
            editor_states: HashMap::new(),
            editor_subs: HashMap::new(),
            grid_viewers: HashMap::new(),
            word_viewers: HashMap::new(),
            deck_viewers: HashMap::new(),
            pdf_viewers: HashMap::new(),
            word_wrap: true,
            copied_notice: false,
            empty_state_hidden: false,
            diff_v_scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn set_workspace(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        self.workspace_root = root;
        cx.notify();
    }

    fn resolve_abs_path(&self, path: &str) -> String {
        let p = std::path::Path::new(path);
        if p.is_absolute() {
            return path.to_string();
        }
        if let Some(ws) = &self.workspace_root {
            return PathBuf::from(ws).join(p).to_string_lossy().to_string();
        }
        path.to_string()
    }

    pub fn set_word_wrap(&mut self, wrap: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.word_wrap == wrap {
            return;
        }
        self.word_wrap = wrap;
        for ed in self.editor_states.values() {
            ed.update(cx, |st, cx| {
                st.set_soft_wrap(wrap, window, cx);
            });
        }
        cx.notify();
    }

    pub fn active_tab(&self) -> Option<&CenterTabItem> {
        let id = self.active_tab_id.as_deref()?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn reload_open_files(
        &mut self,
        changed_paths: &[String],
        window_handle: Option<gpui_kit::AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        let targets: Vec<String> = changed_paths
            .iter()
            .map(|p| normalize_diff_path(p).to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        let ws_root = self.workspace_root.clone();

        for tab in &self.tabs {
            let Some(tab_path) = tab.path.as_deref() else {
                continue;
            };
            if matches!(tab.kind, TabKind::Diff | TabKind::Canvas) {
                continue;
            }
            let norm_tab = normalize_diff_path(tab_path).to_ascii_lowercase();
            let norm_abs = normalize_diff_path(&self.resolve_abs_path(tab_path)).to_ascii_lowercase();
            let matches = targets.is_empty()
                || targets.iter().any(|t| {
                    *t == norm_tab
                        || *t == norm_abs
                        || t.ends_with(&format!("/{}", norm_tab))
                        || norm_abs.ends_with(&format!("/{}", t))
                });
            if !matches {
                continue;
            }
            match tab.kind {
                TabKind::Grid => {
                    if let Some(gv) = self.grid_viewers.get(&tab.id).cloned() {
                        if !gv.read(cx).is_dirty() {
                            gv.update(cx, |v, cx| v.reload(cx));
                        }
                    }
                }
                TabKind::Word => {
                    if let Some(wv) = self.word_viewers.get(&tab.id).cloned() {
                        if !wv.read(cx).is_dirty() {
                            wv.update(cx, |v, cx| v.reload(cx));
                        }
                    }
                }
                TabKind::Deck => {
                    if let Some(dv) = self.deck_viewers.get(&tab.id).cloned() {
                        dv.update(cx, |v, cx| v.reload(cx));
                    }
                }
                TabKind::Pdf => {
                    if let Some(pv) = self.pdf_viewers.get(&tab.id).cloned() {
                        pv.update(cx, |v, cx| v.reload(cx));
                    }
                }
                TabKind::File if !tab.dirty => {
                    let Some(win_handle) = window_handle else {
                        continue;
                    };
                    let eng = self.engine.clone();
                    let ws = ws_root.clone();
                    let read_path = tab_path.to_string();
                    let tab_id_bg = tab.id.clone();
                    let rx = self.engine.spawn_blocking(move || {
                        let base = ws
                            .map(PathBuf::from)
                            .unwrap_or_else(|| {
                                PathBuf::from(&read_path)
                                    .parent()
                                    .unwrap_or(PathBuf::from(".").as_path())
                                    .to_path_buf()
                            });
                        eng.engine().read_file(&base, &read_path)
                    });
                    cx.spawn(async move |this, cx| {
                        if let Ok(Ok(payload)) = rx.await {
                            if payload.get("type").and_then(|v| v.as_str()) == Some("binary") {
                                return;
                            }
                            let text = payload
                                .get("content")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            _ = cx.update_window(win_handle, |_, window, app| {
                                _ = this.update(app, |panel, cx| {
                                    let changed = {
                                        let Some(tab) =
                                            panel.tabs.iter_mut().find(|t| t.id == tab_id_bg)
                                        else {
                                            return;
                                        };
                                        if tab.dirty || tab.original_content == text {
                                            false
                                        } else {
                                            tab.content = text.clone();
                                            tab.original_content = text.clone();
                                            tab.line_count = text.lines().count().max(1);
                                            true
                                        }
                                    };
                                    if changed {
                                        if let Some(ed) =
                                            panel.editor_states.get(&tab_id_bg).cloned()
                                        {
                                            ed.update(cx, |st, cx| {
                                                let prev_range = st.selected_range();
                                                let len = text.len();
                                                st.set_value(text, window, cx);
                                                let s = prev_range.start.min(len);
                                                let e = prev_range.end.min(len);
                                                st.set_selected_range(s..e, cx);
                                            });
                                        }
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    })
                    .detach();
                }
                _ => {}
            }
        }
    }

    pub fn open_file(
        &mut self,
        path: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab_id = format!("file:{}", path.replace('\\', "/").to_lowercase());
        if self.tabs.iter().any(|t| t.id == tab_id) {
            self.select_tab(tab_id, cx);
            return;
        }

        let kind = classify_tab_kind(&path);
        let title: SharedString = name.into();
        self.tabs.push(CenterTabItem {
            id: tab_id.clone(),
            kind,
            title: title.clone(),
            path: Some(path.clone()),
            content: String::new(),
            original_content: String::new(),
            before_content: String::new(),
            after_content: String::new(),
            diff_rows: Vec::new(),
            diff_added: 0,
            diff_deleted: 0,
            grid_diff: None,
            dirty: false,
            line_count: 1,
        });
        if kind == TabKind::Grid {
            let eng = self.engine.clone();
            let full_path = self.resolve_abs_path(&path);
            let gv_title: SharedString = title.clone();
            let viewer = cx.new(|cx| GridViewer::new(eng, full_path, gv_title, cx));
            self.grid_viewers.insert(tab_id.clone(), viewer);
        } else if kind == TabKind::Word {
            let eng = self.engine.clone();
            let full_path = self.resolve_abs_path(&path);
            let wv_title: SharedString = title.clone();
            let viewer = cx.new(|cx| WordViewer::new(eng, full_path, wv_title, cx));
            self.word_viewers.insert(tab_id.clone(), viewer);
        } else if kind == TabKind::Deck {
            let eng = self.engine.clone();
            let full_path = self.resolve_abs_path(&path);
            let dv_title: SharedString = title.clone();
            let viewer = cx.new(|cx| DeckViewer::new(eng, full_path, dv_title, cx));
            self.deck_viewers.insert(tab_id.clone(), viewer);
        } else if kind == TabKind::Pdf {
            let eng = self.engine.clone();
            let full_path = self.resolve_abs_path(&path);
            let pv_title: SharedString = title.clone();
            let viewer = cx.new(|cx| PdfViewer::new(eng, full_path, pv_title, cx));
            self.pdf_viewers.insert(tab_id.clone(), viewer);
        } else if kind == TabKind::File {
            self.ensure_editor(
                &tab_id,
                &rust_i18n::t!("workspace.center.loading").to_string(),
                false,
                window,
                cx,
            );
            let eng = self.engine.clone();
            let ws = self.workspace_root.clone();
            let read_path = path.clone();
            let rx = self.engine.spawn_blocking(move || {
                let base = ws
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(&read_path).parent().unwrap_or(PathBuf::from(".").as_path()).to_path_buf());
                eng.engine().read_file(&base, &read_path)
            });
            let win_handle = window.window_handle();
            let tab_id_bg = tab_id.clone();
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(payload)) = rx.await {
                    let is_bin = payload.get("type").and_then(|v| v.as_str()) == Some("binary");
                    let text = if is_bin {
                        rust_i18n::t!(
                            "workspace.center.binary_file",
                            mime = payload
                                .get("mimeType")
                                .and_then(|v| v.as_str())
                                .unwrap_or("application/octet-stream")
                        )
                        .to_string()
                    } else {
                        payload
                            .get("content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string()
                    };
                    _ = cx.update_window(win_handle, |_, window, app| {
                        _ = this.update(app, |panel, cx| {
                            if let Some(tab) = panel.tabs.iter_mut().find(|t| t.id == tab_id_bg) {
                                tab.content = text.clone();
                                tab.original_content = text.clone();
                                tab.dirty = false;
                                tab.line_count = text.lines().count().max(1);
                            }
                            if let Some(ed) = panel.editor_states.get(&tab_id_bg).cloned() {
                                ed.update(cx, |st, cx| {
                                    st.set_value(text, window, cx);
                                });
                            }
                            panel.emit_active_changed(cx);
                            cx.notify();
                        });
                    });
                }
            })
            .detach();
        }
        self.active_tab_id = Some(tab_id);
        self.emit_active_changed(cx);
        cx.notify();
    }

    pub fn open_doc_file(
        &mut self,
        path: String,
        name: String,
        kind: TabKind,
        cx: &mut Context<Self>,
    ) {
        if !matches!(kind, TabKind::Grid | TabKind::Word | TabKind::Deck | TabKind::Pdf) {
            return;
        }
        let tab_id = format!("file:{}", path.replace('\\', "/").to_lowercase());
        let title: SharedString = name.into();
        if !self.tabs.iter().any(|t| t.id == tab_id) {
            self.tabs.push(CenterTabItem {
                id: tab_id.clone(),
                kind,
                title: title.clone(),
                path: Some(path.clone()),
                content: String::new(),
                original_content: String::new(),
                before_content: String::new(),
                after_content: String::new(),
                diff_rows: Vec::new(),
                diff_added: 0,
                diff_deleted: 0,
                grid_diff: None,
                dirty: false,
                line_count: 1,
            });
        }
        let eng = self.engine.clone();
        let full_path = self.resolve_abs_path(&path);
        match kind {
            TabKind::Grid => {
                let viewer = cx.new(|cx| GridViewer::new(eng, full_path, title, cx));
                self.grid_viewers.insert(tab_id.clone(), viewer);
            }
            TabKind::Word => {
                let viewer = cx.new(|cx| WordViewer::new(eng, full_path, title, cx));
                self.word_viewers.insert(tab_id.clone(), viewer);
            }
            TabKind::Deck => {
                let viewer = cx.new(|cx| DeckViewer::new(eng, full_path, title, cx));
                self.deck_viewers.insert(tab_id.clone(), viewer);
            }
            TabKind::Pdf => {
                let viewer = cx.new(|cx| PdfViewer::new(eng, full_path, title, cx));
                self.pdf_viewers.insert(tab_id.clone(), viewer);
            }
            _ => return,
        }
        self.select_tab(tab_id, cx);
    }

    pub fn open_app_workspace(&mut self, kind: TabKind, cx: &mut Context<Self>) {
        let (tab_id, title_str) = match kind {
            TabKind::Grid => ("app:grid", rust_i18n::t!("workspace.center.untitled_grid").to_string()),
            TabKind::Word => ("app:word", rust_i18n::t!("workspace.center.untitled_word").to_string()),
            TabKind::Pdf => ("app:pdf", rust_i18n::t!("workspace.center.untitled_pdf").to_string()),
            TabKind::Deck => ("app:deck", rust_i18n::t!("workspace.center.untitled_deck").to_string()),
            _ => return,
        };
        let tab_id = tab_id.to_string();
        if self.tabs.iter().any(|t| t.id == tab_id) {
            self.select_tab(tab_id, cx);
            return;
        }
        let title: SharedString = title_str.into();
        self.tabs.push(CenterTabItem {
            id: tab_id.clone(),
            kind,
            title: title.clone(),
            path: None,
            content: String::new(),
            original_content: String::new(),
            before_content: String::new(),
            after_content: String::new(),
            diff_rows: Vec::new(),
            diff_added: 0,
            diff_deleted: 0,
            grid_diff: None,
            dirty: false,
            line_count: 1,
        });
        let eng = self.engine.clone();
        match kind {
            TabKind::Grid => {
                let viewer = cx.new(|cx| GridViewer::new_blank(eng, title, cx));
                self.grid_viewers.insert(tab_id.clone(), viewer);
            }
            TabKind::Word => {
                let viewer = cx.new(|cx| WordViewer::new_blank(eng, title, cx));
                self.word_viewers.insert(tab_id.clone(), viewer);
            }
            TabKind::Pdf => {
                let viewer = cx.new(|cx| PdfViewer::new_blank(eng, title, cx));
                self.pdf_viewers.insert(tab_id.clone(), viewer);
            }
            TabKind::Deck => {
                let viewer = cx.new(|cx| DeckViewer::new_blank(eng, title, cx));
                self.deck_viewers.insert(tab_id.clone(), viewer);
            }
            _ => {}
        }
        self.active_tab_id = Some(tab_id);
        self.emit_active_changed(cx);
        cx.notify();
    }

    pub fn open_canvas(
        &mut self,
        item: RecentCanvasItem,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab_id = format!("canvas:{}", item.id);
        if self.tabs.iter().any(|t| t.id == tab_id) {
            self.select_tab(tab_id, cx);
            return;
        }
        let line_count = item.content.lines().count().max(1);
        self.tabs.push(CenterTabItem {
            id: tab_id.clone(),
            kind: TabKind::Canvas,
            title: item.title.into(),
            path: None,
            content: item.content.clone(),
            original_content: item.content,
            before_content: String::new(),
            after_content: String::new(),
            diff_rows: Vec::new(),
            diff_added: 0,
            diff_deleted: 0,
            grid_diff: None,
            dirty: false,
            line_count,
        });
        self.active_tab_id = Some(tab_id);
        self.emit_active_changed(cx);
        cx.notify();
    }

    pub fn open_diff(&mut self, item: DocumentChangeItem, cx: &mut Context<Self>) {
        let tab_id = format!("diff:{}", item.file_path.replace('\\', "/").to_lowercase());
        let (rows, added, deleted) =
            build_split_diff_rows(&item.before_content, &item.after_content);
        if let Some(existing) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            existing.before_content = item.before_content;
            existing.after_content = item.after_content;
            existing.diff_rows = rows;
            existing.diff_added = added;
            existing.diff_deleted = deleted;
            existing.grid_diff = item.grid_diff;
        } else {
            self.tabs.push(CenterTabItem {
                id: tab_id.clone(),
                kind: TabKind::Diff,
                title: rust_i18n::t!("workspace.center.diff_title", name = item.file_name).to_string().into(),
                path: Some(item.file_path),
                content: String::new(),
                original_content: String::new(),
                before_content: item.before_content,
                after_content: item.after_content,
                diff_rows: rows,
                diff_added: added,
                diff_deleted: deleted,
                grid_diff: item.grid_diff,
                dirty: false,
                line_count: 1,
            });
        }
        self.active_tab_id = Some(tab_id);
        self.emit_active_changed(cx);
        cx.notify();
    }

    pub fn open_active_externally(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab().cloned() else {
            return;
        };
        let Some(path) = tab.path else {
            return;
        };
        let full_path = self.resolve_abs_path(&path);
        let endpoint = match tab.kind {
            TabKind::Grid => "/api/desktop/open-excel",
            TabKind::Word => "/api/desktop/open-word",
            TabKind::Deck => "/api/desktop/open-ppt",
            _ => "/api/desktop/open-path",
        };
        let engine = self.engine.clone();
        cx.spawn(async move |_, _| {
            let _ = engine
                .dispatch_json(
                    "POST",
                    endpoint,
                    serde_json::json!({ "filePath": full_path }),
                )
                .await;
        })
        .detach();
        cx.notify();
    }

    pub fn select_tab(&mut self, tab_id: String, cx: &mut Context<Self>) {
        if self.active_tab_id.as_deref() == Some(tab_id.as_str()) {
            return;
        }
        self.active_tab_id = Some(tab_id);
        self.emit_active_changed(cx);
        cx.notify();
    }

    pub fn close_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        let Some(pos) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let removed_dirty = self.tabs[pos].kind == TabKind::File && self.tabs[pos].dirty;
        self.tabs.remove(pos);
        self.editor_states.remove(tab_id);
        self.editor_subs.remove(tab_id);
        self.grid_viewers.remove(tab_id);
        self.word_viewers.remove(tab_id);
        self.deck_viewers.remove(tab_id);
        self.pdf_viewers.remove(tab_id);
        if self.active_tab_id.as_deref() == Some(tab_id) {
            self.active_tab_id = self
                .tabs
                .get(pos.min(self.tabs.len().saturating_sub(1)))
                .map(|t| t.id.clone());
        }
        if removed_dirty {
            cx.emit(CenterPanelEvent::UnsavedChanged);
        }
        self.emit_active_changed(cx);
        cx.notify();
    }

    pub fn relative_workspace_path(&self, path: &str) -> String {
        let norm_target = path.replace('\\', "/");
        if let Some(ws) = self.workspace_root.as_deref() {
            let norm_ws = ws.replace('\\', "/").trim_end_matches('/').to_string();
            let lower_ws = norm_ws.to_lowercase();
            let lower_t = norm_target.to_lowercase();
            if !norm_ws.is_empty() && lower_t.starts_with(&format!("{}/", lower_ws)) {
                return norm_target[norm_ws.len() + 1..].to_string();
            }
        }
        norm_target.trim_start_matches("./").to_string()
    }

    pub fn unsaved_drafts(&self) -> Vec<DocumentChangeItem> {
        self.tabs
            .iter()
            .filter(|tab| tab.kind == TabKind::File && tab.dirty)
            .filter_map(|tab| {
                let raw_path = tab.path.as_deref()?;
                let rel_path = self.relative_workspace_path(raw_path);
                let (added_count, deleted_count) =
                    count_line_delta(&tab.original_content, &tab.content);
                Some(DocumentChangeItem {
                    file_path: rel_path,
                    file_name: tab.title.clone(),
                    before_content: tab.original_content.clone(),
                    after_content: tab.content.clone(),
                    added_count,
                    deleted_count,
                    status: ChangeStatus::Modified,
                    grid_diff: None,
                    is_unsaved: true,
                })
            })
            .collect()
    }

    pub fn has_unsaved_path(&self, path: &str) -> bool {
        let key = normalize_diff_path(&self.relative_workspace_path(path));
        self.tabs.iter().any(|tab| {
            tab.kind == TabKind::File
                && tab.dirty
                && tab
                    .path
                    .as_deref()
                    .map(|p| normalize_diff_path(&self.relative_workspace_path(p)) == key)
                    .unwrap_or(false)
        })
    }

    pub fn discard_unsaved_for_path(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = normalize_diff_path(&self.relative_workspace_path(path));
        let ws = self.workspace_root.clone();
        let Some((tab_id, original)) = self.tabs.iter_mut().find_map(|tab| {
            if tab.kind != TabKind::File || !tab.dirty {
                return None;
            }
            let p = tab.path.as_deref()?;
            let norm_target = p.replace('\\', "/");
            let rel = if let Some(w) = ws.as_deref() {
                let norm_ws = w.replace('\\', "/").trim_end_matches('/').to_string();
                let lower_ws = norm_ws.to_lowercase();
                let lower_t = norm_target.to_lowercase();
                if !norm_ws.is_empty() && lower_t.starts_with(&format!("{}/", lower_ws)) {
                    norm_target[norm_ws.len() + 1..].to_string()
                } else {
                    norm_target.trim_start_matches("./").to_string()
                }
            } else {
                norm_target.trim_start_matches("./").to_string()
            };
            if normalize_diff_path(&rel) == key {
                tab.content = tab.original_content.clone();
                tab.dirty = false;
                Some((tab.id.clone(), tab.original_content.clone()))
            } else {
                None
            }
        }) else {
            return false;
        };
        if let Some(ed) = self.editor_states.get(&tab_id).cloned() {
            ed.update(cx, |st, cx| {
                st.set_value(original, window, cx);
            });
        }
        cx.emit(CenterPanelEvent::UnsavedChanged);
        cx.notify();
        true
    }

    pub fn save_tab_by_path(&mut self, path: &str, cx: &mut Context<Self>) -> bool {
        let key = normalize_diff_path(&self.relative_workspace_path(path));
        let Some(tab_id) = self.tabs.iter().find_map(|tab| {
            if tab.kind != TabKind::File {
                return None;
            }
            let p = tab.path.as_deref()?;
            (normalize_diff_path(&self.relative_workspace_path(p)) == key).then(|| tab.id.clone())
        }) else {
            return false;
        };
        self.save_tab_by_id(tab_id, cx);
        true
    }

    pub fn save_active_tab(&mut self, cx: &mut Context<Self>) {
        let Some(tab_id) = self.active_tab_id.clone() else {
            return;
        };
        self.save_tab_by_id(tab_id, cx);
    }

    fn save_tab_by_id(&mut self, tab_id: String, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == tab_id) else {
            return;
        };
        if tab.kind != TabKind::File {
            return;
        }
        let Some(path) = tab.path.clone() else {
            return;
        };
        let content = self
            .editor_states
            .get(&tab_id)
            .map(|ed| ed.read(cx).value().to_string())
            .unwrap_or_else(|| tab.content.clone());

        let eng = self.engine.clone();
        let ws = self.workspace_root.clone();
        let save_path = path.clone();
        let save_content = content.clone();
        let write_bytes = content.into_bytes();
        let rx = self.engine.spawn_blocking(move || {
            let base = ws
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(&save_path).parent().unwrap_or(PathBuf::from(".").as_path()).to_path_buf());
            eng.engine().write_file_with_origin(
                &base,
                &save_path,
                &write_bytes,
                crate::engine_api::files::WriteOrigin::User,
            )
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(outcome)) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    if let Some(t) = panel.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.original_content = save_content.clone();
                        t.content = save_content;
                        t.dirty = false;
                    }
                    cx.emit(CenterPanelEvent::UnsavedChanged);
                    cx.emit(CenterPanelEvent::FileSaved {
                        path: outcome.path,
                        had_pending_agent_change: outcome.had_pending_agent_change,
                        undo_snapshot: outcome.undo_snapshot,
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn copy_active_content(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let text = if let Some(ed) = self.editor_states.get(&tab.id) {
            ed.read(cx).value().to_string()
        } else if tab.kind == TabKind::Diff {
            tab.after_content.clone()
        } else {
            tab.content.clone()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied_notice = true;
        cx.notify();
    }

    fn ensure_editor(
        &mut self,
        tab_id: &str,
        initial_text: &str,
        read_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor_states.contains_key(tab_id) {
            return;
        }
        let soft_wrap = self.word_wrap;
        let text_owned = initial_text.to_string();
        let ed = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(true)
                .soft_wrap(soft_wrap)
                .default_value(text_owned)
        });
        let tid = tab_id.to_string();
        let sub = cx.subscribe(&ed, move |panel, state, event, cx| {
            if let InputEvent::Change = event {
                let st = state.read(cx);
                let pos = st.cursor_position();
                let mut emit_unsaved = false;
                if !read_only {
                    let val = st.value().to_string();
                    if let Some(tab) = panel.tabs.iter_mut().find(|t| t.id == tid) {
                        let was_dirty = tab.dirty;
                        let is_now_dirty = val != tab.original_content;
                        tab.dirty = is_now_dirty;
                        tab.content = val;
                        emit_unsaved = was_dirty || is_now_dirty;
                    }
                }
                if emit_unsaved {
                    cx.emit(CenterPanelEvent::UnsavedChanged);
                }
                cx.emit(CenterPanelEvent::CursorMoved {
                    line: (pos.line as usize) + 1,
                    col: (pos.character as usize) + 1,
                });
                cx.notify();
            }
        });
        self.editor_states.insert(tab_id.to_string(), ed);
        self.editor_subs.insert(tab_id.to_string(), sub);
    }

    fn emit_active_changed(&self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab() {
            let (line, col) = self
                .editor_states
                .get(&tab.id)
                .map(|ed| {
                    let pos = ed.read(cx).cursor_position();
                    ((pos.line as usize) + 1, (pos.character as usize) + 1)
                })
                .unwrap_or((1, 1));
            cx.emit(CenterPanelEvent::ActiveTabChanged {
                title: tab.title.clone(),
                line,
                col,
            });
        } else {
            cx.emit(CenterPanelEvent::ActiveTabChanged {
                title: "Plain Text".into(),
                line: 1,
                col: 1,
            });
        }
    }

    fn tab_icon(&self, tab: &CenterTabItem, fallback: gpui_kit::Hsla) -> Icon {
        let name = tab.path.as_deref().unwrap_or(tab.title.as_ref());
        match tab.kind {
            TabKind::Diff => Icon::new(AssetIcon::GitPullRequest).text_color(fallback),
            TabKind::Canvas => Icon::new(IconName::BookOpen).text_color(gpui_kit::rgb(0x38bdf8)),
            TabKind::Grid | TabKind::Word | TabKind::Pdf | TabKind::Deck | TabKind::File => {
                crate::assets::file_icon(name, "", fallback)
            }
        }
    }
}

impl Render for CenterPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_tab = self.active_tab().cloned();
        let active_id = self.active_tab_id.clone();

        div()
            .id("center-workspace-panel")
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .when(!self.tabs.is_empty(), |this| {
                let is_dirty = active_tab.as_ref().map(|t| t.dirty).unwrap_or(false);
                let is_text = active_tab
                    .as_ref()
                    .map(|t| t.kind == TabKind::File)
                    .unwrap_or(false);

                this.child(
                    div()
                        .h(px(34.))
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .bg(cx.theme().tab_bar)
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .id("center-tab-strip")
                                .h_flex()
                                .items_center()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .overflow_x_scroll()
                                .children(self.tabs.iter().enumerate().map(|(ix, tab)| {
                                    let is_active = active_id.as_deref() == Some(tab.id.as_str());
                                    let tid_sel = tab.id.clone();
                                    let tid_mid = tab.id.clone();
                                    let tid_cls = tab.id.clone();
                                    let icon = self.tab_icon(tab, cx.theme().muted_foreground);

                                    div()
                                        .id(("ctab", ix))
                                        .relative()
                                        .h_full()
                                        .px_3()
                                        .h_flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .border_r_1()
                                        .border_color(cx.theme().border)
                                        .when(is_active, |d| d.bg(cx.theme().background))
                                        .when(!is_active, |d| {
                                            d.hover(|s| s.bg(cx.theme().list_hover))
                                        })
                                        .on_mouse_down(
                                            MouseButton::Middle,
                                            cx.listener(move |p, _, _, cx| {
                                                cx.stop_propagation();
                                                p.close_tab(&tid_mid, cx);
                                            }),
                                        )
                                        .on_click(cx.listener(move |p, _, _, cx| {
                                            p.select_tab(tid_sel.clone(), cx);
                                        }))
                                        .child(icon.size_3())
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_medium()
                                                .text_color(cx.theme().foreground)
                                                .child(tab.title.clone()),
                                        )
                                        .when(tab.dirty, |d| {
                                            d.child(
                                                div()
                                                    .w(px(6.))
                                                    .h(px(6.))
                                                    .rounded_full()
                                                    .bg(cx.theme().primary),
                                            )
                                        })
                                        .child(
                                            Button::new(("ctab-x", ix))
                                                .icon(IconName::Close)
                                                .ghost()
                                                .xsmall()
                                                .on_click(cx.listener(move |p, _, _, cx| {
                                                    p.close_tab(&tid_cls, cx);
                                                })),
                                        )
                                        .when(is_active, |d| {
                                            d.child(
                                                div()
                                                    .absolute()
                                                    .bottom_0()
                                                    .left_4()
                                                    .right_4()
                                                    .h(px(2.))
                                                    .rounded_full()
                                                    .bg(cx.theme().primary),
                                            )
                                        })
                                })),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .px_2()
                                .when(is_text, |d| {
                                    d.child(
                                        Button::new("center-save-tab")
                                            .label(if is_dirty {
                                                rust_i18n::t!("workspace.center.save_dirty").to_string()
                                            } else {
                                                rust_i18n::t!("workspace.center.save").to_string()
                                            })
                                            .ghost()
                                            .xsmall()
                                            .on_click(cx.listener(|p, _, _, cx| {
                                                p.save_active_tab(cx);
                                            })),
                                    )
                                })
                                .when(
                                    active_tab.as_ref().and_then(|t| t.path.as_ref()).is_some(),
                                    |d| {
                                        d.child(
                                            Button::new("center-open-external")
                                                .icon(IconName::ExternalLink)
                                                .ghost()
                                                .xsmall()
                                                .tooltip(rust_i18n::t!("workspace.center.open_external").to_string())
                                                .on_click(cx.listener(|p, _, _, cx| {
                                                    p.open_active_externally(cx);
                                                })),
                                        )
                                    },
                                )
                                .child(
                                    Button::new("center-copy-tab")
                                        .icon(if self.copied_notice {
                                            IconName::Check
                                        } else {
                                            IconName::Copy
                                        })
                                        .ghost()
                                        .xsmall()
                                        .tooltip(rust_i18n::t!("workspace.center.copy_content").to_string())
                                        .on_click(cx.listener(|p, _, _, cx| {
                                            p.copy_active_content(cx);
                                        })),
                                )
                                .child(
                                    Button::new("center-maximize")
                                        .icon(IconName::Maximize)
                                        .ghost()
                                        .xsmall()
                                        .tooltip(rust_i18n::t!("workspace.center.toggle_maximize").to_string())
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(CenterPanelEvent::RequestToggleMaximize);
                                        })),
                                ),
                        ),
                )
            })
            .when_some(active_tab.clone(), |this, tab| {
                let crumbs = breadcrumb_segments(
                    self.workspace_root.as_deref(),
                    tab.path.as_deref().unwrap_or(tab.title.as_ref()),
                );
                let badge = tab.kind.app_badge();
                this.child(
                    div()
                        .h(px(24.))
                        .px_3()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .min_w_0()
                                .children(crumbs.into_iter().enumerate().map(|(i, seg)| {
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .when(i > 0, |d| d.child(Icon::new(IconName::ChevronRight).size_3()))
                                        .child(seg)
                                })),
                        )
                        .when_some(badge, |d, b| {
                            d.child(
                                Tag::secondary()
                                    .small()
                                    .rounded_full()
                                    .text_size(px(11.))
                                    .child(b),
                            )
                        }),
                )
            })
            .child({
                let center_entity = cx.entity();
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_children_prepainted(move |bounds, window, cx| {
                        let Some(first) = bounds.first() else {
                            return;
                        };
                        let width: f32 = first.size.width.into();
                        let should_hide = width < EMPTY_STATE_MIN_WIDTH;
                        let current = center_entity.read(cx).empty_state_hidden;
                        if should_hide != current {
                            let entity = center_entity.clone();
                            window.defer(cx, move |_, cx| {
                                entity.update(cx, |p, cx| {
                                    if p.empty_state_hidden != should_hide {
                                        p.empty_state_hidden = should_hide;
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    })
                    .map(|this| match active_tab {
                        None => this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_6()
                                .gap_4()
                                .when(!self.empty_state_hidden, |d| {
                                    d.child(
                                        arunika_logo(px(56.))
                                            .text_color(cx.theme().foreground),
                                    )
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_semibold()
                                            .whitespace_nowrap()
                                            .text_color(cx.theme().foreground)
                                            .child("Arunika Agent"),
                                    )
                                    .child(
                                        div()
                                            .mt_2()
                                            .font_family(cx.theme().mono_font_family.clone())
                                            .text_xs()
                                            .whitespace_nowrap()
                                            .text_color(cx.theme().secondary_foreground)
                                            .child(rust_i18n::t!("workspace.center.empty_subtitle").to_string()),
                                    )
                                }),
                        ),
                        Some(tab) if tab.kind == TabKind::Canvas => this.child(
                            div()
                                .id("canvas-markdown-scroll")
                                .size_full()
                                .overflow_y_scrollbar()
                                .px_6()
                                .py_5()
                                .child(
                                    div()
                                        .w_full()
                                        .max_w(px(960.))
                                        .mx_auto()
                                        .text_size(px(13.))
                                        .text_color(cx.theme().foreground)
                                        .child(
                                            TextView::markdown(
                                                SharedString::from(tab.id.clone()),
                                                tab.content.clone(),
                                            )
                                            .selectable(true),
                                        ),
                                ),
                        ),
                        Some(tab) if tab.is_text_editor() => {
                            if let Some(ed) = self.editor_states.get(&tab.id) {
                                this.child(
                                    Editor::new(ed)
                                        .h(relative(1.0))
                                        .appearance(false)
                                        .bordered(false),
                                )
                            } else {
                                this
                            }
                        }
                        Some(tab) if tab.kind == TabKind::Grid => {
                            if let Some(gv) = self.grid_viewers.get(&tab.id).cloned() {
                                this.child(gv)
                            } else {
                                this
                            }
                        }
                        Some(tab) if tab.kind == TabKind::Word => {
                            if let Some(wv) = self.word_viewers.get(&tab.id).cloned() {
                                this.child(wv)
                            } else {
                                this
                            }
                        }
                        Some(tab) if tab.kind == TabKind::Deck => {
                            if let Some(dv) = self.deck_viewers.get(&tab.id).cloned() {
                                this.child(dv)
                            } else {
                                this
                            }
                        }
                        Some(tab) if tab.kind == TabKind::Pdf => {
                            if let Some(pv) = self.pdf_viewers.get(&tab.id).cloned() {
                                this.child(pv)
                            } else {
                                this
                            }
                        }
                        Some(tab) if tab.kind == TabKind::Diff => {
                            let row_count = tab.diff_rows.len();
                            let is_new = tab.before_content.trim().is_empty();
                            let fpath_rev = tab.path.clone().unwrap_or_default();
                            let fpath_acc = tab.path.clone().unwrap_or_default();
                            let added_str: SharedString = format!("+{}", tab.diff_added).into();
                            let del_str: SharedString = format!("-{}", tab.diff_deleted).into();
                            let grid_sheets = tab
                                .grid_diff
                                .as_ref()
                                .map(parse_grid_diff_sheets)
                                .unwrap_or_default();
                            let has_grid_diff = !grid_sheets.is_empty();

                            this.child(
                                div()
                                    .v_flex()
                                    .size_full()
                                    .min_h_0()
                                    .child(
                                        div()
                                            .h(px(36.))
                                            .px_3()
                                            .h_flex()
                                            .items_center()
                                            .justify_between()
                                            .bg(cx.theme().tab_bar)
                                            .border_b_1()
                                            .border_color(cx.theme().border)
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        Label::new(tab.title.clone())
                                                            .text_xs()
                                                            .font_semibold()
                                                            .text_color(cx.theme().foreground),
                                                    )
                                                    .child(if is_new {
                                                        Tag::secondary()
                                                    } else {
                                                        Tag::primary()
                                                    }
                                                    .small()
                                                    .w(px(18.))
                                                    .h(px(18.))
                                                    .px_0()
                                                    .py_0()
                                                    .justify_center()
                                                    .rounded_full()
                                                    .text_size(px(11.))
                                                    .child(if is_new { "N" } else { "M" }))
                                                    .child(
                                                        Label::new(format!("{} {}", added_str, del_str))
                                                            .text_size(px(11.))
                                                            .font_features(tabular_nums())
                                                            .text_color(cx.theme().secondary_foreground),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .h_flex()
                                                    .gap_1p5()
                                                    .child(
                                                        icon_pill_button(
                                                            "diff-revert",
                                                            IconName::Undo2,
                                                            rust_i18n::t!("workspace.center.discard_changes").to_string(),
                                                        )
                                                        .danger()
                                                        .xsmall()
                                                        .on_click(cx.listener(
                                                            move |_, _, _, cx| {
                                                                cx.emit(
                                                                    CenterPanelEvent::RevertDiff(
                                                                        fpath_rev.clone(),
                                                                    ),
                                                                );
                                                            },
                                                        )),
                                                    )
                                                    .child(
                                                        icon_pill_button(
                                                            "diff-accept",
                                                            IconName::Check,
                                                            rust_i18n::t!("workspace.center.accept_save").to_string(),
                                                        )
                                                        .primary()
                                                        .xsmall()
                                                        .on_click(cx.listener(
                                                            move |_, _, _, cx| {
                                                                cx.emit(
                                                                    CenterPanelEvent::AcceptDiff(
                                                                        fpath_acc.clone(),
                                                                    ),
                                                                );
                                                            },
                                                        )),
                                                    ),
                                            ),
                                    )
                                    .when(has_grid_diff, |parent| {
                                        let mut container = div()
                                            .id("grid-diff-scroll")
                                            .flex_1()
                                            .min_h_0()
                                            .overflow_scroll()
                                            .p_3()
                                            .v_flex()
                                            .gap_4();
                                        for (s_idx, sheet) in grid_sheets.iter().enumerate() {
                                            let mut table = div()
                                                .v_flex()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .rounded_md()
                                                .overflow_hidden();
                                            let mut header_row = div()
                                                .h_flex()
                                                .h(px(26.))
                                                .bg(cx.theme().tab_bar)
                                                .border_b_1()
                                                .border_color(cx.theme().border)
                                                .child(
                                                    div()
                                                        .w(px(48.))
                                                        .flex_shrink_0()
                                                        .h_full()
                                                        .px_2()
                                                        .h_flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .border_r_1()
                                                        .border_color(cx.theme().border)
                                                        .text_size(px(10.))
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child("#"),
                                                );
                                            for h in &sheet.headers {
                                                header_row = header_row.child(
                                                    div()
                                                        .w(px(160.))
                                                        .flex_shrink_0()
                                                        .h_full()
                                                        .px_2()
                                                        .h_flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .border_r_1()
                                                        .border_color(cx.theme().border)
                                                        .text_size(px(11.))
                                                        .font_semibold()
                                                        .text_color(cx.theme().foreground)
                                                        .child(h.clone()),
                                                );
                                            }
                                            table = table.child(header_row);
                                            for grow in &sheet.rows {
                                                let mut row_el = div()
                                                    .h_flex()
                                                    .min_h(px(28.))
                                                    .border_b_1()
                                                    .border_color(cx.theme().border)
                                                    .child(
                                                        div()
                                                            .w(px(48.))
                                                            .flex_shrink_0()
                                                            .px_2()
                                                            .py_1()
                                                            .h_flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .bg(cx.theme().tab_bar)
                                                            .border_r_1()
                                                            .border_color(cx.theme().border)
                                                            .text_size(px(11.))
                                                            .font_features(tabular_nums())
                                                            .text_color(cx.theme().muted_foreground)
                                                            .child(grow.row.to_string()),
                                                    );
                                                for cell in &grow.cells {
                                                    let bg = match cell.kind.as_str() {
                                                        "added" => Some(gpui_kit::rgba(0x22c55e28)),
                                                        "removed" => Some(gpui_kit::rgba(0xef444428)),
                                                        "modified" => Some(gpui_kit::rgba(0xf59e0b28)),
                                                        _ => None,
                                                    };
                                                    let display = match cell.kind.as_str() {
                                                        "added" => {
                                                            if !cell.after_formula.is_empty() {
                                                                format!("={} ({})", cell.after_formula, cell.after)
                                                            } else {
                                                                cell.after.clone()
                                                            }
                                                        }
                                                        "removed" => {
                                                            if !cell.before_formula.is_empty() {
                                                                format!("={} ({})", cell.before_formula, cell.before)
                                                            } else {
                                                                cell.before.clone()
                                                            }
                                                        }
                                                        "modified" => {
                                                            let b = if !cell.before_formula.is_empty() {
                                                                format!("={} ({})", cell.before_formula, cell.before)
                                                            } else {
                                                                cell.before.clone()
                                                            };
                                                            let a = if !cell.after_formula.is_empty() {
                                                                format!("={} ({})", cell.after_formula, cell.after)
                                                            } else {
                                                                cell.after.clone()
                                                            };
                                                            format!("{} → {}", b, a)
                                                        }
                                                        _ => cell.after.clone(),
                                                    };
                                                    let mut cell_el = div()
                                                        .w(px(160.))
                                                        .flex_shrink_0()
                                                        .px_2()
                                                        .py_1()
                                                        .h_flex()
                                                        .items_center()
                                                        .border_r_1()
                                                        .border_color(cx.theme().border)
                                                        .text_xs()
                                                        .font_features(tabular_nums())
                                                        .text_color(cx.theme().foreground)
                                                        .truncate();
                                                    if let Some(c) = bg {
                                                        cell_el = cell_el.bg(c);
                                                    }
                                                    row_el = row_el.child(cell_el.child(display));
                                                }
                                                table = table.child(row_el);
                                            }
                                            container = container.child(
                                                div()
                                                    .id(("grid-diff-sheet", s_idx))
                                                    .v_flex()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_semibold()
                                                                    .text_color(cx.theme().foreground)
                                                                    .child(rust_i18n::t!("workspace.center.sheet_prefix", name = sheet.name).to_string()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .px_1p5()
                                                                    .py(px(1.))
                                                                    .rounded_sm()
                                                                    .bg(cx.theme().secondary)
                                                                    .text_size(px(10.))
                                                                    .font_features(tabular_nums())
                                                                    .text_color(cx.theme().secondary_foreground)
                                                                    .child(rust_i18n::t!("workspace.center.changed_count", count = sheet.changed_count).to_string()),
                                                            ),
                                                    )
                                                    .child(table),
                                            );
                                        }
                                        parent.child(container.overflow_scrollbar())
                                    })
                                    .when(!has_grid_diff, |parent| {
                                        let diff_scroll_list = self.diff_v_scroll.clone();
                                        let diff_scroll_bar = self.diff_v_scroll.clone();
                                        parent.child(
                                            div()
                                                .relative()
                                                .flex_1()
                                                .min_h_0()
                                                .overflow_hidden()
                                                .child(
                                                    uniform_list(
                                                        "split-diff-rows",
                                                        row_count,
                                                        cx.processor(
                                                        |panel, range: std::ops::Range<usize>, _, cx| {
                                                            let Some(tab) = panel.active_tab() else {
                                                                return Vec::new();
                                                            };
                                                            range
                                                                .filter_map(|ix| {
                                                                    let row = tab.diff_rows.get(ix)?;
                                                                    let l_del = row.left.kind == "deleted";
                                                                    let r_add = row.right.kind == "added";
                                                                    let l_num: SharedString = row
                                                                        .left
                                                                        .line_number
                                                                        .map(|n| n.to_string())
                                                                        .unwrap_or_default()
                                                                        .into();
                                                                    let r_num: SharedString = row
                                                                        .right
                                                                        .line_number
                                                                        .map(|n| n.to_string())
                                                                        .unwrap_or_default()
                                                                        .into();
                                                                    Some(
                                                                        div()
                                                                            .id(("sdiff-row", ix))
                                                                            .h(px(22.))
                                                                            .w_full()
                                                                            .h_flex()
                                                                            .border_b_1()
                                                                            .border_color(cx.theme().border)
                                                                            .child(
                                                                                div()
                                                                                    .w_1_2()
                                                                                    .h_full()
                                                                                    .h_flex()
                                                                                    .items_center()
                                                                                    .px_2()
                                                                                    .gap_2()
                                                                                    .border_r_1()
                                                                                    .border_color(cx.theme().border)
                                                                                    .when(l_del, |d| {
                                                                                        d.bg(cx.theme().secondary)
                                                                                    })
                                                                                    .child(
                                                                                        div()
                                                                                            .w(px(36.))
                                                                                            .text_size(px(11.))
                                                                                            .font_features(tabular_nums())
                                                                                            .text_color(if l_del {
                                                                                                cx.theme().danger
                                                                                            } else {
                                                                                                cx.theme().muted_foreground
                                                                                            })
                                                                                            .child(l_num),
                                                                                    )
                                                                                    .child(
                                                                                        div()
                                                                                            .flex_1()
                                                                                            .min_w_0()
                                                                                            .truncate()
                                                                                            .text_xs()
                                                                                            .text_color(cx.theme().foreground)
                                                                                            .child(row.left.content.clone()),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .w_1_2()
                                                                                    .h_full()
                                                                                    .h_flex()
                                                                                    .items_center()
                                                                                    .px_2()
                                                                                    .gap_2()
                                                                                    .when(r_add, |d| {
                                                                                        d.bg(cx.theme().secondary)
                                                                                    })
                                                                                    .child(
                                                                                        div()
                                                                                            .w(px(36.))
                                                                                            .text_size(px(11.))
                                                                                            .font_features(tabular_nums())
                                                                                            .text_color(if r_add {
                                                                                                cx.theme().primary
                                                                                            } else {
                                                                                                cx.theme().muted_foreground
                                                                                            })
                                                                                            .child(r_num),
                                                                                    )
                                                                                    .child(
                                                                                        div()
                                                                                            .flex_1()
                                                                                            .min_w_0()
                                                                                            .truncate()
                                                                                            .text_xs()
                                                                                            .text_color(cx.theme().foreground)
                                                                                            .child(row.right.content.clone()),
                                                                                    ),
                                                                            ),
                                                                    )
                                                                })
                                                                .collect()
                                                        },
                                                    ),
                                                )
                                                .track_scroll(&diff_scroll_list)
                                                .size_full(),
                                                )
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .inset_0()
                                                        .child(
                                                            Scrollbar::vertical(&diff_scroll_bar)
                                                                .id("split-diff-v-scrollbar")
                                                                .mode(ScrollbarMode::Always)
                                                                .viewport_from_layout(),
                                                        ),
                                                ),
                                        )
                                    }),
                            )
                        }
                        Some(_) => this,
                    })
            })
            .when_some(self.active_tab().cloned(), |this, tab| {
                let items: Vec<SharedString> = match tab.kind {
                    TabKind::Grid => self
                        .grid_viewers
                        .get(&tab.id)
                        .map(|v| v.read(cx).status_items())
                        .unwrap_or_else(|| vec!["Spreadsheet".into()]),
                    TabKind::Word => self
                        .word_viewers
                        .get(&tab.id)
                        .map(|v| v.read(cx).status_items())
                        .unwrap_or_else(|| vec!["Document".into()]),
                    TabKind::Deck => self
                        .deck_viewers
                        .get(&tab.id)
                        .map(|v| v.read(cx).status_items())
                        .unwrap_or_else(|| vec!["Presentation".into()]),
                    TabKind::Pdf => self
                        .pdf_viewers
                        .get(&tab.id)
                        .map(|v| v.read(cx).status_items())
                        .unwrap_or_else(|| vec!["PDF".into()]),
                    TabKind::Diff => vec![
                        format!("+{} -{}", tab.diff_added, tab.diff_deleted).into(),
                        rust_i18n::t!("shell.status.diff_prefix", name = tab.title)
                            .to_string()
                            .into(),
                    ],
                    TabKind::File | TabKind::Canvas => {
                        let (cursor_line, cursor_col, char_count, sel_len, has_crlf) = self
                            .editor_states
                            .get(&tab.id)
                            .map(|ed| {
                                let st = ed.read(cx);
                                let pos = st.cursor_position();
                                let val = st.value();
                                let total = val.chars().count();
                                let sr = st.selected_range();
                                let sel = if sr.end > sr.start && sr.end <= val.len() {
                                    val.get(sr.start..sr.end)
                                        .map(|s| s.chars().count())
                                        .unwrap_or(0)
                                } else {
                                    0
                                };
                                let crlf = val.contains("\r\n");
                                ((pos.line as usize) + 1, (pos.character as usize) + 1, total, sel, crlf)
                            })
                            .unwrap_or((1, 1, 0, 0, true));
                        let name = tab.path.as_deref().unwrap_or(tab.title.as_ref());
                        let lang_label: SharedString = if tab.kind == TabKind::Canvas {
                            "Canvas".into()
                        } else {
                            crate::shell::detect_lang_label(name).into()
                        };
                        let chars_label: SharedString = if sel_len > 0 {
                            format!("{} of {} chars", sel_len, char_count).into()
                        } else {
                            format!("{} chars", char_count).into()
                        };
                        let wrap_label: SharedString = if self.word_wrap {
                            rust_i18n::t!("shell.status.wrap").to_string().into()
                        } else {
                            rust_i18n::t!("shell.status.no_wrap").to_string().into()
                        };
                        let eol = if has_crlf {
                            "Windows (CRLF)"
                        } else {
                            "Unix (LF)"
                        };
                        vec![
                            format!("Ln {}, Col {}", cursor_line, cursor_col).into(),
                            chars_label,
                            lang_label,
                            wrap_label,
                            eol.into(),
                            "UTF-8".into(),
                        ]
                    }
                };
                this.child(crate::shell::status_bar::render_editor_status_bar(
                    items, cx,
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::model::*;

    #[test]
    fn classify_tab_kind_detects_document_apps_and_plain_files() {
        assert_eq!(classify_tab_kind("budget.xlsx"), TabKind::Grid);
        assert_eq!(classify_tab_kind("memo.docx"), TabKind::Word);
        assert_eq!(classify_tab_kind("slides.pptx"), TabKind::Deck);
        assert_eq!(classify_tab_kind("invoice.pdf"), TabKind::Pdf);
        assert_eq!(classify_tab_kind("src/main.rs"), TabKind::File);
    }

    #[test]
    fn split_diff_and_breadcrumbs_compute_cleanly() {
        let (rows, added, deleted) = build_split_diff_rows("a\nb\nc", "a\nx\nc\nd");
        assert!(added >= 2);
        assert!(deleted >= 1);
        assert!(!rows.is_empty());

        let crumbs = breadcrumb_segments(Some("E:\\Work\\Project"), "E:/Work/Project/docs/plan.md");
        let joined: Vec<&str> = crumbs.iter().map(|s| s.as_ref()).collect();
        assert_eq!(joined, vec!["docs", "plan.md"]);
    }

    #[test]
    fn parse_grid_diff_sheets_reads_changed_cells_and_headers() {
        let raw = serde_json::json!({
            "sheets": [{
                "name": "Budget",
                "headers": ["A", "B"],
                "changed_count": 1,
                "rows": [{
                    "row": 3,
                    "cells": [
                        { "ref": "A3", "col": 1, "before": "Rent", "after": "Rent", "kind": "unchanged" },
                        { "ref": "B3", "col": 2, "before": "100", "after": "250", "before_formula": "", "after_formula": "SUM(B1:B2)", "kind": "modified" }
                    ]
                }]
            }]
        });
        let sheets = parse_grid_diff_sheets(&raw);
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0].name, "Budget");
        assert_eq!(sheets[0].headers, vec!["A", "B"]);
        assert_eq!(sheets[0].changed_count, 1);
        assert_eq!(sheets[0].rows[0].row, 3);
        assert_eq!(sheets[0].rows[0].cells[1].kind, "modified");
        assert_eq!(sheets[0].rows[0].cells[1].after_formula, "SUM(B1:B2)");
    }

    #[gpui_kit::test]
    async fn middle_click_on_tab_closes_only_target_tab(cx: &mut gpui_kit::TestAppContext) {
        use super::CenterPanel;
        use crate::engine_bridge::EngineBridge;
        use crate::panels::center::model::TabKind;
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::TestWindowExt;
        use gpui_kit::{AppContext as _, Bounds, MouseButton, MouseDownEvent, PlatformInput, WindowBounds, WindowOptions, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
        });

        let (handle, panel) = cx
            .update(|cx| {
                let b = bridge.clone();
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(900.), px(600.)),
                        ))),
                        ..Default::default()
                    },
                    cx,
                    move |_, cx| cx.new(|cx| CenterPanel::new(b, None, cx)),
                )
            })
            .await
            .expect("open center panel window");

        cx.update_window(handle.into(), |_, window, cx| {
            panel.update(cx, |p, cx| {
                p.open_app_workspace(TabKind::Grid, cx);
                p.open_app_workspace(TabKind::Word, cx);
            });
            window.render_frame(cx);
            assert_eq!(panel.read(cx).tabs.len(), 2);

            let close_bounds = window.find(("ctab-x", 0usize)).bounds();
            let pos = gpui_kit::point(close_bounds.left() - px(16.), close_bounds.center().y);
            let _ = window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Middle,
                    position: pos,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.render_frame(cx);

            assert_eq!(panel.read(cx).tabs.len(), 1);
            assert_eq!(panel.read(cx).tabs[0].kind, TabKind::Word);
        })
        .unwrap();
    }
}
