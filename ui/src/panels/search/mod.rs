pub mod model;

use crate::components::search_input_box;
use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window, div, prelude::FluentBuilder as _, px, uniform_list,
};
use model::{
    ContentMatchGroup, QuickOpenEntry, SearchFlatRow, SessionQuickEntry, filter_quick_open_entries,
    filter_session_entries, flatten_search_rows, group_text_matches,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum SearchPanelEvent {
    OpenFileAtLine {
        path: String,
        name: String,
        line: Option<usize>,
    },
    RequestClosePanel,
}

#[derive(Debug, Clone)]
pub enum QuickOpenEvent {
    SelectFile { path: String, name: String },
    SelectSession { session_id: String },
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickOpenMode {
    #[default]
    Files,
    Sessions,
}

pub struct WorkspaceSearchPanel {
    engine: EngineBridge,
    workspace_root: Option<String>,
    query_input: Entity<InputState>,
    case_sensitive: bool,
    is_searching: bool,
    groups: Vec<ContentMatchGroup>,
    collapsed_files: HashSet<String>,
    flat_rows: Vec<SearchFlatRow>,
    file_matches: Vec<String>,
    total_line_matches: usize,
    search_generation: u64,
    debounce_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SearchPanelEvent> for WorkspaceSearchPanel {}

impl WorkspaceSearchPanel {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("workspace.search.placeholder").to_string())
        });
        let sub = cx.subscribe_in(&query_input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => this.schedule_debounced_search(cx),
            InputEvent::PressEnter { .. } => this.run_search_now(cx),
            _ => {}
        });

        Self {
            engine,
            workspace_root,
            query_input,
            case_sensitive: false,
            is_searching: false,
            groups: Vec::new(),
            collapsed_files: HashSet::new(),
            flat_rows: Vec::new(),
            file_matches: Vec::new(),
            total_line_matches: 0,
            search_generation: 0,
            debounce_task: None,
            _subscriptions: vec![sub],
        }
    }

    pub fn set_workspace(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        if self.workspace_root == root {
            return;
        }
        self.workspace_root = root;
        self.groups.clear();
        self.flat_rows.clear();
        self.file_matches.clear();
        self.total_line_matches = 0;
        self.run_search_now(cx);
    }

    pub fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.query_input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn toggle_case_sensitive(&mut self, cx: &mut Context<Self>) {
        self.case_sensitive = !self.case_sensitive;
        self.run_search_now(cx);
    }

    fn schedule_debounced_search(&mut self, cx: &mut Context<Self>) {
        self.debounce_task = None;
        self.debounce_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(160))
                .await;
            _ = this.update(cx, |panel, cx| {
                panel.run_search_now(cx);
            });
        }));
    }

    pub fn run_search_now(&mut self, cx: &mut Context<Self>) {
        let query = self.query_input.read(cx).value().trim().to_string();
        self.search_generation = self.search_generation.wrapping_add(1);
        let gen_id = self.search_generation;

        let Some(root) = self.workspace_root.clone() else {
            self.groups.clear();
            self.flat_rows.clear();
            self.file_matches.clear();
            self.total_line_matches = 0;
            self.is_searching = false;
            cx.notify();
            return;
        };

        if query.is_empty() {
            self.groups.clear();
            self.flat_rows.clear();
            self.file_matches.clear();
            self.total_line_matches = 0;
            self.is_searching = false;
            cx.notify();
            return;
        }

        self.is_searching = true;
        cx.notify();

        let eng = self.engine.clone();
        let case_sensitive = self.case_sensitive;
        let rx = self.engine.spawn_blocking(move || {
            let root_path = PathBuf::from(&root);
            let files = eng.engine().find_files(&root_path, &query, 40);
            let text_hits = eng
                .engine()
                .find_text(&root_path, &query, case_sensitive, 150);
            (files, group_text_matches(&text_hits))
        });

        cx.spawn(async move |this, cx| {
            if let Ok((files, groups)) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    if panel.search_generation != gen_id {
                        return;
                    }
                    panel.total_line_matches = groups.iter().map(|g| g.lines.len()).sum();
                    panel.groups = groups;
                    panel.file_matches = files;
                    panel.flat_rows = flatten_search_rows(&panel.groups, &panel.collapsed_files);
                    panel.is_searching = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn toggle_group(&mut self, file_path: String, cx: &mut Context<Self>) {
        if self.collapsed_files.contains(&file_path) {
            self.collapsed_files.remove(&file_path);
        } else {
            self.collapsed_files.insert(file_path);
        }
        self.flat_rows = flatten_search_rows(&self.groups, &self.collapsed_files);
        cx.notify();
    }

    fn resolve_abs_path(&self, rel: &str) -> String {
        match self.workspace_root {
            Some(ref root) => PathBuf::from(root)
                .join(rel)
                .to_string_lossy()
                .to_string(),
            None => rel.to_string(),
        }
    }
}

impl Render for WorkspaceSearchPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query_empty = self.query_input.read(cx).value().trim().is_empty();
        let row_count = self.flat_rows.len();
        let summary: SharedString = if self.is_searching {
            rust_i18n::t!("workspace.search.searching").to_string().into()
        } else if query_empty {
            rust_i18n::t!("workspace.search.type_to_search").to_string().into()
        } else {
            rust_i18n::t!(
                "workspace.search.summary",
                matches = self.total_line_matches,
                files = self.groups.len(),
                names = self.file_matches.len()
            )
            .to_string()
            .into()
        };

        div()
            .id("workspace-search-panel")
            .v_flex()
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .h(px(34.))
                    .px_3()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Search).size_3())
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(rust_i18n::t!("workspace.search.title").to_string()),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("search-case-toggle")
                                    .icon(IconName::CaseSensitive)
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("workspace.search.match_case").to_string())
                                    .with_variant(if self.case_sensitive {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Ghost
                                    })
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.toggle_case_sensitive(cx);
                                    })),
                            )
                            .child(
                                Button::new("search-refresh")
                                    .icon(IconName::RefreshCw)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("workspace.search.refresh").to_string())
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.run_search_now(cx);
                                    })),
                            )
                            .child(
                                Button::new("search-close-panel")
                                    .icon(IconName::PanelLeftClose)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("workspace.search.hide_panel").to_string())
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(SearchPanelEvent::RequestClosePanel);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .v_flex()
                    .p_2()
                    .gap_1()
                    .border_b_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(search_input_box(&self.query_input, cx))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .font_features(tabular_nums())
                            .child(summary),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(row_count == 0 && !self.is_searching, |this| {
                        let has_ws = self
                            .workspace_root
                            .as_deref()
                            .map(|s| !s.trim().is_empty())
                            .unwrap_or(false);
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .text_xs()
                                .text_center()
                                .text_color(cx.theme().muted_foreground)
                                .child(if !has_ws {
                                    rust_i18n::t!("workspace.search.no_workspace").to_string()
                                } else if query_empty {
                                    rust_i18n::t!("workspace.search.enter_text").to_string()
                                } else {
                                    rust_i18n::t!("workspace.search.no_matches").to_string()
                                }),
                        )
                    })
                    .when(row_count > 0, |this| {
                        this.child(
                            uniform_list(
                                "workspace-search-results",
                                row_count,
                                cx.processor(|panel, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .filter_map(|ix| {
                                            let row = panel.flat_rows.get(ix)?.clone();
                                            Some(match row {
                                                SearchFlatRow::FileHeader {
                                                    file_path,
                                                    file_name,
                                                    count,
                                                    collapsed,
                                                } => {
                                                    let fp = file_path.clone();
                                                    let chev = if collapsed {
                                                        IconName::ChevronRight
                                                    } else {
                                                        IconName::ChevronDown
                                                    };
                                                    div()
                                                        .id(("search-hdr", ix))
                                                        .h(px(24.))
                                                        .px_2()
                                                        .h_flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .rounded_sm()
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(cx.theme().list_hover))
                                                        .on_click(cx.listener(move |p, _, _, cx| {
                                                            p.toggle_group(fp.clone(), cx);
                                                        }))
                                                        .child(
                                                            div()
                                                                .h_flex()
                                                                .items_center()
                                                                .gap_1()
                                                                .min_w_0()
                                                                .child(Icon::new(chev).size_3())
                                                                .child(
                                                                    crate::assets::file_icon(
                                                                        file_name.as_ref(),
                                                                        "",
                                                                        cx.theme().muted_foreground,
                                                                    )
                                                                    .size_3()
                                                                    .flex_shrink_0(),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .font_semibold()
                                                                        .text_color(cx.theme().foreground)
                                                                        .truncate()
                                                                        .child(file_name),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .px_1()
                                                                .rounded_full()
                                                                .bg(cx.theme().secondary)
                                                                .text_size(px(11.))
                                                                .font_features(tabular_nums())
                                                                .child(count.to_string()),
                                                        )
                                                }
                                                SearchFlatRow::MatchLine {
                                                    file_path,
                                                    file_name,
                                                    line_number,
                                                    text,
                                                } => {
                                                    let abs = panel.resolve_abs_path(&file_path);
                                                    let fname = file_name.to_string();
                                                    div()
                                                        .id(("search-line", ix))
                                                        .h(px(22.))
                                                        .pl_5()
                                                        .pr_2()
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .rounded_sm()
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(cx.theme().list_hover))
                                                        .on_click(cx.listener(move |_, _, _, cx| {
                                                            cx.emit(SearchPanelEvent::OpenFileAtLine {
                                                                path: abs.clone(),
                                                                name: fname.clone(),
                                                                line: Some(line_number),
                                                            });
                                                        }))
                                                        .child(
                                                            div()
                                                                .text_size(px(11.))
                                                                .text_color(cx.theme().muted_foreground)
                                                                .font_features(tabular_nums())
                                                                .child(format!("{}:", line_number)),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_size(px(11.))
                                                                .text_color(cx.theme().secondary_foreground)
                                                                .child(text),
                                                        )
                                                }
                                            })
                                        })
                                        .collect()
                                }),
                            )
                            .size_full()
                            .p_1(),
                        )
                    }),
            )
    }
}

pub struct QuickOpenModal {
    engine: EngineBridge,
    workspace_root: Option<String>,
    is_open: bool,
    mode: QuickOpenMode,
    query_input: Entity<InputState>,
    indexed_files: Vec<String>,
    recent_paths: Vec<String>,
    filtered_files: Vec<QuickOpenEntry>,
    sessions: Vec<serde_json::Value>,
    filtered_sessions: Vec<SessionQuickEntry>,
    selected_index: usize,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<QuickOpenEvent> for QuickOpenModal {}

impl QuickOpenModal {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("workspace.quick_open.placeholder_default").to_string())
        });
        let sub = cx.subscribe_in(&query_input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => {
                this.selected_index = 0;
                this.recompute_filtered(cx);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                this.activate_selected(cx);
            }
            _ => {}
        });

        Self {
            engine,
            workspace_root,
            is_open: false,
            mode: QuickOpenMode::Files,
            query_input,
            indexed_files: Vec::new(),
            recent_paths: Vec::new(),
            filtered_files: Vec::new(),
            sessions: Vec::new(),
            filtered_sessions: Vec::new(),
            selected_index: 0,
            _subscriptions: vec![sub],
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn set_workspace(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        self.workspace_root = root;
        if self.is_open {
            self.load_data(cx);
        }
    }

    pub fn record_recent_file(&mut self, path: String) {
        self.recent_paths.retain(|p| p != &path);
        self.recent_paths.insert(0, path);
        self.recent_paths.truncate(20);
    }

    pub fn open_mode(&mut self, mode: QuickOpenMode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        self.is_open = true;
        self.selected_index = 0;
        let placeholder = match mode {
            QuickOpenMode::Files => rust_i18n::t!("workspace.quick_open.placeholder_files").to_string(),
            QuickOpenMode::Sessions => rust_i18n::t!("workspace.quick_open.placeholder_sessions").to_string(),
        };
        self.query_input.update(cx, |input, cx| {
            *input = InputState::new(window, cx).placeholder(placeholder);
            input.focus(window, cx);
        });
        self.load_data(cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.is_open {
            self.is_open = false;
            cx.emit(QuickOpenEvent::Closed);
            cx.notify();
        }
    }

    pub fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = match self.mode {
            QuickOpenMode::Files => self.filtered_files.len(),
            QuickOpenMode::Sessions => self.filtered_sessions.len(),
        };
        if count == 0 {
            return;
        }
        let next = ((self.selected_index as isize) + delta).rem_euclid(count as isize) as usize;
        self.selected_index = next;
        cx.notify();
    }

    pub fn activate_selected(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            QuickOpenMode::Files => {
                if let Some(entry) = self.filtered_files.get(self.selected_index).cloned() {
                    let abs = match self.workspace_root {
                        Some(ref r) if !PathBuf::from(&entry.path).is_absolute() => {
                            PathBuf::from(r).join(&entry.path).to_string_lossy().to_string()
                        }
                        _ => entry.path.clone(),
                    };
                    self.record_recent_file(entry.path.clone());
                    self.is_open = false;
                    cx.emit(QuickOpenEvent::SelectFile {
                        path: abs,
                        name: entry.name.to_string(),
                    });
                    cx.notify();
                }
            }
            QuickOpenMode::Sessions => {
                if let Some(entry) = self.filtered_sessions.get(self.selected_index).cloned() {
                    self.is_open = false;
                    cx.emit(QuickOpenEvent::SelectSession {
                        session_id: entry.id,
                    });
                    cx.notify();
                }
            }
        }
    }

    fn load_data(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let ws = self.workspace_root.clone();
        let rx = self.engine.spawn_blocking(move || {
            let files = ws
                .as_deref()
                .map(|r| eng.engine().find_files(std::path::Path::new(r), "", 300))
                .unwrap_or_default();
            let sessions = eng.engine().list_sessions(None, 200);
            (files, sessions)
        });
        cx.spawn(async move |this, cx| {
            if let Ok((files, sessions)) = rx.await {
                _ = this.update(cx, |modal, cx| {
                    modal.indexed_files = files;
                    modal.sessions = sessions;
                    modal.recompute_filtered(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn recompute_filtered(&mut self, cx: &gpui_kit::App) {
        let query = self.query_input.read(cx).value().to_string();
        match self.mode {
            QuickOpenMode::Files => {
                self.filtered_files =
                    filter_quick_open_entries(&query, &self.recent_paths, &self.indexed_files, 60);
            }
            QuickOpenMode::Sessions => {
                self.filtered_sessions = filter_session_entries(&query, &self.sessions);
            }
        }
    }
}

impl Render for QuickOpenModal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_open {
            return div().into_any_element();
        }
        let item_count = match self.mode {
            QuickOpenMode::Files => self.filtered_files.len(),
            QuickOpenMode::Sessions => self.filtered_sessions.len(),
        };
        let is_files = self.mode == QuickOpenMode::Files;

        div()
            .id("quick-open-overlay")
            .key_context("QuickOpen")
            .absolute()
            .inset_0()
            .bg(cx.theme().overlay)
            .flex()
            .justify_center()
            .pt(px(64.))
            .on_click(cx.listener(|modal, _, _, cx| {
                modal.close(cx);
            }))
            .child(
                div()
                    .id("quick-open-card")
                    .v_flex()
                    .w(px(620.))
                    .max_h(px(460.))
                    .rounded_xl()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .px_3()
                            .py_2p5()
                            .h_flex()
                            .items_center()
                            .gap_2p5()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .child(
                                Icon::new(IconName::Search)
                                    .size(px(15.))
                                    .text_color(cx.theme().muted_foreground)
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        Input::new(&self.query_input)
                                            .appearance(false)
                                            .small()
                                            .cleanable(true),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_0p5()
                                    .p_0p5()
                                    .rounded_lg()
                                    .bg(cx.theme().sidebar)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id("qo-mode-files")
                                            .h(px(24.))
                                            .px_2p5()
                                            .h_flex()
                                            .items_center()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .when(is_files, |d| {
                                                d.bg(cx.theme().secondary)
                                                    .text_color(cx.theme().foreground)
                                                    .font_semibold()
                                            })
                                            .when(!is_files, |d| {
                                                d.text_color(cx.theme().muted_foreground)
                                                    .hover(|s| {
                                                        s.text_color(cx.theme().foreground)
                                                    })
                                            })
                                            .on_click(cx.listener(|modal, _, window, cx| {
                                                modal.open_mode(QuickOpenMode::Files, window, cx);
                                            }))
                                            .child(
                                                rust_i18n::t!("workspace.quick_open.files")
                                                    .to_string(),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("qo-mode-sessions")
                                            .h(px(24.))
                                            .px_2p5()
                                            .h_flex()
                                            .items_center()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .when(!is_files, |d| {
                                                d.bg(cx.theme().secondary)
                                                    .text_color(cx.theme().foreground)
                                                    .font_semibold()
                                            })
                                            .when(is_files, |d| {
                                                d.text_color(cx.theme().muted_foreground)
                                                    .hover(|s| {
                                                        s.text_color(cx.theme().foreground)
                                                    })
                                            })
                                            .on_click(cx.listener(|modal, _, window, cx| {
                                                modal.open_mode(
                                                    QuickOpenMode::Sessions,
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(
                                                rust_i18n::t!("workspace.quick_open.sessions")
                                                    .to_string(),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("qo-close")
                                    .icon(IconName::Close)
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|modal, _, _, cx| {
                                        modal.close(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(240.))
                            .max_h(px(360.))
                            .overflow_hidden()
                            .when(item_count == 0, |this| {
                                this.child(
                                    div()
                                        .size_full()
                                        .v_flex()
                                        .items_center()
                                        .justify_center()
                                        .gap_1p5()
                                        .p_8()
                                        .child(
                                            Icon::new(IconName::Search)
                                                .size(px(20.))
                                                .text_color(cx.theme().muted_foreground),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(
                                                    rust_i18n::t!(
                                                        "workspace.quick_open.no_matches"
                                                    )
                                                    .to_string(),
                                                ),
                                        ),
                                )
                            })
                            .when(item_count > 0, |this| {
                                this.child(
                                    uniform_list(
                                        "quick-open-list",
                                        item_count,
                                        cx.processor(|modal, range: std::ops::Range<usize>, _, cx| {
                                            range
                                                .filter_map(|ix| {
                                                    let selected = ix == modal.selected_index;
                                                    match modal.mode {
                                                        QuickOpenMode::Files => {
                                                            let item = modal.filtered_files.get(ix)?.clone();
                                                            Some(
                                                                div()
                                                                    .id(("qo-file", ix))
                                                                    .w_full()
                                                                    .h(px(34.))
                                                                    .px_3()
                                                                    .rounded_md()
                                                                    .h_flex()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .gap_2()
                                                                    .cursor_pointer()
                                                                    .when(selected, |d| {
                                                                        d.bg(cx.theme().list_active)
                                                                    })
                                                                    .when(!selected, |d| {
                                                                        d.hover(|s| {
                                                                            s.bg(cx.theme().list_hover)
                                                                        })
                                                                    })
                                                                    .on_click(cx.listener(
                                                                        move |m, _, _, cx| {
                                                                            m.selected_index = ix;
                                                                            m.activate_selected(cx);
                                                                        },
                                                                    ))
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .flex_1()
                                                                            .items_center()
                                                                            .gap_2()
                                                                            .min_w_0()
                                                                            .child(
                                                                                crate::assets::file_icon(
                                                                                    item.name.as_ref(),
                                                                                    "",
                                                                                    if selected {
                                                                                        cx.theme().foreground
                                                                                    } else {
                                                                                        cx.theme().muted_foreground
                                                                                    },
                                                                                )
                                                                                .size_3p5()
                                                                                .flex_shrink_0(),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_xs()
                                                                                    .font_medium()
                                                                                    .text_color(cx.theme().foreground)
                                                                                    .truncate()
                                                                                    .child(item.name),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_size(px(11.))
                                                                                    .text_color(cx.theme().muted_foreground)
                                                                                    .truncate()
                                                                                    .child(item.dir_path),
                                                                            ),
                                                                    )
                                                                    .when(item.is_recent, |d| {
                                                                        d.child(
                                                                            div()
                                                                                .px_1p5()
                                                                                .py(px(1.))
                                                                                .rounded_sm()
                                                                                .bg(cx.theme().secondary)
                                                                                .border_1()
                                                                                .border_color(cx.theme().border)
                                                                                .text_size(px(10.5))
                                                                                .text_color(cx.theme().secondary_foreground)
                                                                                .flex_shrink_0()
                                                                                .child(rust_i18n::t!("workspace.quick_open.recent").to_string()),
                                                                        )
                                                                    }),
                                                            )
                                                        }
                                                        QuickOpenMode::Sessions => {
                                                            let item = modal.filtered_sessions.get(ix)?.clone();
                                                            let sub_text = if !item.folder.is_empty() {
                                                                item.folder.clone()
                                                            } else {
                                                                item.preview.clone()
                                                            };
                                                            Some(
                                                                div()
                                                                    .id(("qo-ses", ix))
                                                                    .w_full()
                                                                    .h(px(44.))
                                                                    .px_3()
                                                                    .rounded_md()
                                                                    .h_flex()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .gap_3()
                                                                    .cursor_pointer()
                                                                    .when(selected, |d| {
                                                                        d.bg(cx.theme().list_active)
                                                                    })
                                                                    .when(!selected, |d| {
                                                                        d.hover(|s| {
                                                                            s.bg(cx.theme().list_hover)
                                                                        })
                                                                    })
                                                                    .on_click(cx.listener(
                                                                        move |m, _, _, cx| {
                                                                            m.selected_index = ix;
                                                                            m.activate_selected(cx);
                                                                        },
                                                                    ))
                                                                    .child(
                                                                        div()
                                                                            .h_flex()
                                                                            .flex_1()
                                                                            .items_center()
                                                                            .gap_2p5()
                                                                            .min_w_0()
                                                                            .child(
                                                                                div()
                                                                                    .w(px(26.))
                                                                                    .h(px(26.))
                                                                                    .rounded_md()
                                                                                    .bg(cx.theme().secondary)
                                                                                    .border_1()
                                                                                    .border_color(cx.theme().border)
                                                                                    .flex()
                                                                                    .items_center()
                                                                                    .justify_center()
                                                                                    .flex_shrink_0()
                                                                                    .child(
                                                                                        Icon::new(AssetIcon::MessageSquare)
                                                                                            .size(px(13.))
                                                                                            .text_color(if selected {
                                                                                                cx.theme().foreground
                                                                                            } else {
                                                                                                cx.theme().muted_foreground
                                                                                            }),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .v_flex()
                                                                                    .flex_1()
                                                                                    .min_w_0()
                                                                                    .gap_0p5()
                                                                                    .child(
                                                                                        div()
                                                                                            .text_xs()
                                                                                            .font_medium()
                                                                                            .text_color(cx.theme().foreground)
                                                                                            .truncate()
                                                                                            .child(item.title),
                                                                                    )
                                                                                    .when(!sub_text.is_empty(), |d| {
                                                                                        d.child(
                                                                                            div()
                                                                                                .text_size(px(11.))
                                                                                                .text_color(cx.theme().muted_foreground)
                                                                                                .truncate()
                                                                                                .child(sub_text),
                                                                                        )
                                                                                    }),
                                                                            ),
                                                                    )
                                                                    .when(item.message_count > 0, |d| {
                                                                        d.child(
                                                                            div()
                                                                                .px_1p5()
                                                                                .py(px(1.))
                                                                                .rounded_sm()
                                                                                .bg(cx.theme().secondary)
                                                                                .border_1()
                                                                                .border_color(cx.theme().border)
                                                                                .text_size(px(10.5))
                                                                                .text_color(cx.theme().muted_foreground)
                                                                                .flex_shrink_0()
                                                                                .child(format!("{} msgs", item.message_count)),
                                                                        )
                                                                    }),
                                                            )
                                                        }
                                                    }
                                                })
                                                .collect()
                                        }),
                                    )
                                    .size_full()
                                    .p_2(),
                                )
                            }),
                    )
                    .child(
                        div()
                            .h(px(30.))
                            .px_3()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .bg(cx.theme().sidebar)
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{} {}",
                                item_count,
                                if is_files { "files" } else { "sessions" }
                            ))
                            .child("↑↓ Navigate  ·  Enter Open  ·  Esc Close"),
                    )
                    .into_any_element(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::model::*;
    use crate::engine_api::api::TextSearchMatch;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn group_and_flatten_text_matches_respects_collapse_state() {
        let hits = vec![
            TextSearchMatch {
                path: "src/main.rs".to_string(),
                line_number: 10,
                line_text: "  fn main() {} ".to_string(),
            },
            TextSearchMatch {
                path: "src/main.rs".to_string(),
                line_number: 22,
                line_text: "println!(\"ok\");".to_string(),
            },
            TextSearchMatch {
                path: "README.md".to_string(),
                line_number: 1,
                line_text: "# Arunika".to_string(),
            },
        ];

        let groups = group_text_matches(&hits);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].lines.len(), 2);

        let mut collapsed = HashSet::new();
        let all_rows = flatten_search_rows(&groups, &collapsed);
        assert_eq!(all_rows.len(), 5);

        collapsed.insert("src/main.rs".to_string());
        let collapsed_rows = flatten_search_rows(&groups, &collapsed);
        assert_eq!(collapsed_rows.len(), 3);
    }

    #[test]
    fn quick_open_prioritizes_prefix_and_recent_entries() {
        let recent = vec!["docs/DESIGN.md".to_string()];
        let indexed = vec![
            "docs/README.md".to_string(),
            "ui/src/lib.rs".to_string(),
            "docs/DESIGN.md".to_string(),
        ];
        let ranked = filter_quick_open_entries("de", &recent, &indexed, 10);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].path, "docs/DESIGN.md");
        assert!(ranked[0].is_recent);
    }

    #[test]
    fn filter_session_entries_matches_title_case_insensitively() {
        let sessions = vec![
            json!({ "id": "ses_1", "title": "Quarterly Audit", "lastMessagePreview": "done" }),
            json!({ "id": "ses_2", "title": "UI Migration", "lastMessagePreview": "gpui" }),
        ];
        let filtered = filter_session_entries("audit", &sessions);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "ses_1");
    }
}

