pub mod model;

use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, relative, uniform_list,
};
use model::{
    ExplorerNode, FlatTreeRow, RecentCanvasItem, flatten_visible_rows, format_canvas_title,
    parse_recent_canvases, parse_tree_nodes,
};
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone)]
pub enum ExplorerEvent {
    OpenFile { path: String, name: String },
    OpenCanvas(RecentCanvasItem),
    WorkspaceChanged(Option<String>),
    RequestClosePanel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PromptMode {
    NewFile { base_dir: String },
    NewFolder { base_dir: String },
    Rename { path: String, old_name: String },
    ConnectFolder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LoadStatus {
    Idle,
    Loading,
    Ready,
    Error(SharedString),
}

pub struct ExplorerPanel {
    engine: EngineBridge,
    workspace_root: Option<String>,
    nodes: Vec<ExplorerNode>,
    visible_rows: Vec<FlatTreeRow>,
    expanded_dirs: HashSet<String>,
    selected_path: Option<String>,
    recent_canvases: Vec<RecentCanvasItem>,
    workspace_section_open: bool,
    canvas_section_open: bool,
    load_status: LoadStatus,
    prompt_mode: Option<PromptMode>,
    prompt_input: Entity<InputState>,
    delete_confirm: Option<(String, String)>,
    status_notice: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ExplorerEvent> for ExplorerPanel {}

impl ExplorerPanel {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let prompt_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("workspace.explorer.placeholder_default").to_string())
        });
        let sub = cx.subscribe_in(&prompt_input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit_prompt(window, cx);
            }
        });

        let mut panel = Self {
            engine,
            workspace_root: workspace_root.clone(),
            nodes: Vec::new(),
            visible_rows: Vec::new(),
            expanded_dirs: HashSet::new(),
            selected_path: None,
            recent_canvases: Vec::new(),
            workspace_section_open: true,
            canvas_section_open: true,
            load_status: LoadStatus::Idle,
            prompt_mode: None,
            prompt_input,
            delete_confirm: None,
            status_notice: None,
            _subscriptions: vec![sub],
        };
        if workspace_root.is_some() {
            panel.refresh(cx);
        }
        panel
    }

    pub fn set_workspace(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        if self.workspace_root == root {
            return;
        }
        self.workspace_root = root.clone();
        self.selected_path = None;
        self.expanded_dirs.clear();
        self.delete_confirm = None;
        self.prompt_mode = None;
        self.status_notice = None;
        if let Some(ref r) = root {
            let eng = self.engine.clone();
            let dir = r.clone();
            let _ = self.engine.spawn_blocking(move || {
                eng.engine().set_active_workspace_root(&dir);
            });
            self.refresh(cx);
        } else {
            let eng = self.engine.clone();
            let _ = self.engine.spawn_blocking(move || {
                eng.engine().clear_active_workspace_root();
            });
            self.nodes.clear();
            self.visible_rows.clear();
            self.load_status = LoadStatus::Idle;
            cx.notify();
        }
        cx.emit(ExplorerEvent::WorkspaceChanged(root));
    }

    pub fn set_workspace_remembered(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        crate::ui_state::save_last_workspace(root.as_deref());
        self.set_workspace(root, cx);
    }

    pub fn set_recent_canvases(&mut self, items: Vec<RecentCanvasItem>, cx: &mut Context<Self>) {
        if self.recent_canvases != items {
            self.recent_canvases = items;
            cx.notify();
        }
    }

    pub fn load_canvases_for_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let sid = session_id.to_string();
        let rx = self.engine.spawn_blocking(move || {
            let (_, recent) = eng.engine().get_session_canvases(&sid);
            parse_recent_canvases(&recent)
        });
        cx.spawn(async move |this, cx| {
            if let Ok(canvases) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    panel.set_recent_canvases(canvases, cx);
                });
            }
        })
        .detach();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        self.load_status = LoadStatus::Loading;
        cx.notify();
        let eng = self.engine.clone();
        let rx = self.engine.spawn_blocking(move || {
            eng.engine()
                .folder_tree(&root)
                .map(|raw| parse_tree_nodes(&raw))
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    match res {
                        Ok(nodes) => {
                            panel.nodes = nodes;
                            panel.rebuild_visible_rows();
                            panel.load_status = LoadStatus::Ready;
                        }
                        Err(err) => {
                            panel.nodes.clear();
                            panel.visible_rows.clear();
                            panel.load_status = LoadStatus::Error(err.into());
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn rebuild_visible_rows(&mut self) {
        self.visible_rows = flatten_visible_rows(&self.nodes, &self.expanded_dirs);
    }

    fn toggle_row(&mut self, row_ix: usize, cx: &mut Context<Self>) {
        let Some(row) = self.visible_rows.get(row_ix).cloned() else {
            return;
        };
        self.selected_path = Some(row.path.clone());
        self.delete_confirm = None;
        if row.is_dir {
            if self.expanded_dirs.contains(&row.path) {
                self.expanded_dirs.remove(&row.path);
            } else {
                self.expanded_dirs.insert(row.path);
            }
            self.rebuild_visible_rows();
            cx.notify();
        } else {
            cx.emit(ExplorerEvent::OpenFile {
                path: row.path,
                name: row.name.to_string(),
            });
            cx.notify();
        }
    }

    fn selected_parent_dir(&self) -> Option<String> {
        let root = self.workspace_root.as_ref()?;
        let Some(sel) = self.selected_path.as_ref() else {
            return Some(root.clone());
        };
        if self.visible_rows.iter().any(|r| r.path == *sel && r.is_dir) {
            return Some(sel.clone());
        }
        Path::new(sel)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .or_else(|| Some(root.clone()))
    }

    fn begin_prompt(&mut self, mode: PromptMode, window: &mut Window, cx: &mut Context<Self>) {
        let initial = match &mode {
            PromptMode::Rename { old_name, .. } => old_name.clone(),
            PromptMode::ConnectFolder => self.workspace_root.clone().unwrap_or_default(),
            _ => String::new(),
        };
        let placeholder = match &mode {
            PromptMode::NewFile { .. } => rust_i18n::t!("workspace.explorer.placeholder_new_file").to_string(),
            PromptMode::NewFolder { .. } => rust_i18n::t!("workspace.explorer.placeholder_new_folder").to_string(),
            PromptMode::Rename { .. } => rust_i18n::t!("workspace.explorer.placeholder_rename").to_string(),
            PromptMode::ConnectFolder => rust_i18n::t!("workspace.explorer.placeholder_connect_folder").to_string(),
        };
        self.delete_confirm = None;
        self.status_notice = None;
        self.prompt_mode = Some(mode);
        self.prompt_input.update(cx, |input, cx| {
            *input = InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(initial);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn cancel_prompt(&mut self, cx: &mut Context<Self>) {
        self.prompt_mode = None;
        self.status_notice = None;
        cx.notify();
    }

    fn submit_prompt(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.prompt_mode.clone() else {
            return;
        };
        let val = self.prompt_input.read(cx).value().trim().to_string();
        if val.is_empty() {
            return;
        }
        match mode {
            PromptMode::ConnectFolder => {
                self.prompt_mode = None;
                self.set_workspace_remembered(Some(val), cx);
            }
            PromptMode::NewFile { base_dir } => {
                let target = Path::new(&base_dir).join(&val).to_string_lossy().to_string();
                let Some(root) = self.workspace_root.clone() else {
                    return;
                };
                let eng = self.engine.clone();
                let rx = self.engine.spawn_blocking(move || {
                    eng.engine()
                        .write_file(Path::new(&root), &target, b"")
                        .map(|_| target)
                });
                self.prompt_mode = None;
                cx.spawn(async move |this, cx| {
                    if let Ok(res) = rx.await {
                        _ = this.update(cx, |panel, cx| {
                            match res {
                                Ok(path) => {
                                    panel.refresh(cx);
                                    cx.emit(ExplorerEvent::OpenFile { path, name: val });
                                }
                                Err(err) => {
                                    panel.status_notice = Some(err.into());
                                    cx.notify();
                                }
                            }
                        });
                    }
                })
                .detach();
            }
            PromptMode::NewFolder { base_dir } => {
                let target = Path::new(&base_dir).join(&val).to_string_lossy().to_string();
                let Some(root) = self.workspace_root.clone() else {
                    return;
                };
                let eng = self.engine.clone();
                let rx = self.engine.spawn_blocking(move || {
                    eng.engine().create_directory(Path::new(&root), &target)
                });
                self.prompt_mode = None;
                cx.spawn(async move |this, cx| {
                    if let Ok(res) = rx.await {
                        _ = this.update(cx, |panel, cx| {
                            match res {
                                Ok(_) => panel.refresh(cx),
                                Err(err) => {
                                    panel.status_notice = Some(err.into());
                                    cx.notify();
                                }
                            }
                        });
                    }
                })
                .detach();
            }
            PromptMode::Rename { path, old_name } => {
                if val == old_name {
                    self.prompt_mode = None;
                    cx.notify();
                    return;
                }
                let Some(root) = self.workspace_root.clone() else {
                    return;
                };
                let eng = self.engine.clone();
                let rx = self.engine.spawn_blocking(move || {
                    eng.engine()
                        .rename_workspace_path(Path::new(&root), &path, &val)
                });
                self.prompt_mode = None;
                cx.spawn(async move |this, cx| {
                    if let Ok(res) = rx.await {
                        _ = this.update(cx, |panel, cx| {
                            match res {
                                Ok(_) => panel.refresh(cx),
                                Err(err) => {
                                    panel.status_notice = Some(err.into());
                                    cx.notify();
                                }
                            }
                        });
                    }
                })
                .detach();
            }
        }
    }

    fn request_delete_selected(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected_path.clone() else {
            return;
        };
        let name = Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&path)
            .to_string();
        self.prompt_mode = None;
        self.delete_confirm = Some((path, name));
        cx.notify();
    }

    fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some((path, _)) = self.delete_confirm.take() else {
            return;
        };
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        let eng = self.engine.clone();
        let rx = self
            .engine
            .spawn_blocking(move || eng.engine().delete_workspace_path(Path::new(&root), &path));
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                _ = this.update(cx, |panel, cx| {
                    match res {
                        Ok(()) => {
                            panel.selected_path = None;
                            panel.refresh(cx);
                        }
                        Err(err) => {
                            panel.status_notice = Some(err.into());
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub fn pick_folder_native(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(rust_i18n::t!("workspace.explorer.pick_folder_prompt").to_string().into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(first) = paths.into_iter().next() {
                    let chosen = first.to_string_lossy().to_string();
                    _ = this.update(cx, |panel, cx| {
                        panel.set_workspace_remembered(Some(chosen), cx);
                    });
                }
            }
        })
        .detach();
    }

    fn render_tree_row(&self, row: &FlatTreeRow, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let is_selected = self.selected_path.as_deref() == Some(row.path.as_str());
        let item_icon = if row.is_dir {
            let folder_icon = if row.is_expanded {
                IconName::FolderOpen
            } else {
                IconName::FolderClosed
            };
            Icon::new(folder_icon)
                .size_3()
                .flex_shrink_0()
                .text_color(gpui_kit::rgb(crate::assets::FOLDER_ICON_COLOR))
        } else {
            crate::assets::file_icon(
                row.name.as_ref(),
                row.ext.as_ref(),
                cx.theme().muted_foreground,
            )
            .size_3()
            .flex_shrink_0()
        };
        let chevron = if row.is_dir {
            Some(if row.is_expanded {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
        } else {
            None
        };
        let indent = px((row.depth as f32) * 12.0 + 8.0);

        div()
            .id(("explorer-row", ix))
            .h(px(24.))
            .w_full()
            .h_flex()
            .items_center()
            .gap_1()
            .pl(indent)
            .pr_2()
            .rounded_sm()
            .cursor_pointer()
            .when(is_selected, |this| this.bg(cx.theme().list_active))
            .when(!is_selected, |this| {
                this.hover(|s| s.bg(cx.theme().list_hover))
            })
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.toggle_row(ix, cx);
            }))
            .when_some(chevron, |this, chev| {
                this.child(
                    Icon::new(chev)
                        .size_3()
                        .text_color(cx.theme().muted_foreground),
                )
            })
            .when(!row.is_dir, |this| this.child(div().w(px(12.)).flex_shrink_0()))
            .child(item_icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(cx.theme().foreground)
                    .child(row.name.clone()),
            )
    }
}

impl Render for ExplorerPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_ws = self.workspace_root.is_some();
        let ws_section_title: SharedString = self
            .workspace_root
            .as_deref()
            .map(|r| crate::shell::workspace_short_name(r))
            .unwrap_or_default()
            .into();
        let has_selected = self.selected_path.is_some();
        let canvas_count: SharedString = self.recent_canvases.len().to_string().into();
        let row_count = self.visible_rows.len();

        div()
            .id("explorer-panel-root")
            .v_flex()
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .h(px(34.))
                    .px_3()
                    .h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .min_w_0()
                            .child(Icon::new(IconName::Folder).size_3().flex_shrink_0())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(rust_i18n::t!("workspace.explorer.title").to_string()),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .when(has_ws, |this| {
                                this.child(
                                    Button::new("exp-close-folder")
                                        .icon(AssetIcon::FolderX)
                                        .ghost()
                                        .xsmall()
                                        .tooltip(rust_i18n::t!("workspace.explorer.close_folder").to_string())
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.set_workspace_remembered(None, cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("exp-open-folder")
                                    .icon(IconName::FolderOpen)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("workspace.explorer.open_folder").to_string())
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.pick_folder_native(cx);
                                    })),
                            )
                            .child(
                                Button::new("exp-close-panel")
                                    .debug_selector(|| "exp-close-panel".into())
                                    .icon(IconName::PanelLeftClose)
                                    .ghost()
                                    .xsmall()
                                    .tooltip(rust_i18n::t!("workspace.explorer.hide_panel").to_string())
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(ExplorerEvent::RequestClosePanel);
                                    })),
                            ),
                    ),
            )
            .when(has_ws, |this| {
                this.child(
                    div()
                        .id("exp-ws-section-header")
                        .h(px(28.))
                        .px_2()
                        .h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .bg(cx.theme().tab_bar)
                        .border_b_1()
                        .border_color(cx.theme().sidebar_border)
                        .child(
                            div()
                                .id("exp-ws-section-toggle")
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .cursor_pointer()
                                .hover(|s| s.text_color(cx.theme().foreground))
                                .on_click(cx.listener(|panel, _, _, cx| {
                                    panel.workspace_section_open = !panel.workspace_section_open;
                                    cx.notify();
                                }))
                                .child(
                                    Icon::new(if self.workspace_section_open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size_3()
                                    .flex_shrink_0()
                                    .text_color(cx.theme().muted_foreground),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(11.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(ws_section_title),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    Button::new("exp-new-file")
                                        .icon(AssetIcon::FilePlus)
                                        .ghost()
                                        .xsmall()
                                        .tooltip(rust_i18n::t!("workspace.explorer.new_file").to_string())
                                        .on_click(cx.listener(|panel, _, window, cx| {
                                            if let Some(base_dir) = panel.selected_parent_dir() {
                                                panel.workspace_section_open = true;
                                                panel.begin_prompt(
                                                    PromptMode::NewFile { base_dir },
                                                    window,
                                                    cx,
                                                );
                                            }
                                        })),
                                )
                                .child(
                                    Button::new("exp-new-folder")
                                        .icon(AssetIcon::FolderPlus)
                                        .ghost()
                                        .xsmall()
                                        .tooltip(rust_i18n::t!("workspace.explorer.new_folder").to_string())
                                        .on_click(cx.listener(|panel, _, window, cx| {
                                            if let Some(base_dir) = panel.selected_parent_dir() {
                                                panel.workspace_section_open = true;
                                                panel.begin_prompt(
                                                    PromptMode::NewFolder { base_dir },
                                                    window,
                                                    cx,
                                                );
                                            }
                                        })),
                                )
                                .when(has_selected, |row| {
                                    row.child(
                                        Button::new("exp-rename")
                                            .icon(AssetIcon::Pencil)
                                            .ghost()
                                            .xsmall()
                                            .tooltip(rust_i18n::t!("workspace.explorer.rename_selected").to_string())
                                            .on_click(cx.listener(|panel, _, window, cx| {
                                                if let Some(path) = panel.selected_path.clone() {
                                                    let old_name = Path::new(&path)
                                                        .file_name()
                                                        .and_then(|n| n.to_str())
                                                        .unwrap_or(&path)
                                                        .to_string();
                                                    panel.begin_prompt(
                                                        PromptMode::Rename { path, old_name },
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("exp-delete")
                                            .icon(AssetIcon::Trash)
                                            .ghost()
                                            .xsmall()
                                            .tooltip(rust_i18n::t!("workspace.explorer.delete_selected").to_string())
                                            .on_click(cx.listener(|panel, _, _, cx| {
                                                panel.request_delete_selected(cx);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("exp-refresh")
                                        .icon(IconName::RefreshCw)
                                        .ghost()
                                        .xsmall()
                                        .tooltip(rust_i18n::t!("workspace.explorer.refresh").to_string())
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.refresh(cx);
                                        })),
                                ),
                        ),
                )
            })
            .when_some(self.prompt_mode.clone(), |this, _| {
                this.child(
                    div()
                        .v_flex()
                        .p_2()
                        .gap_1()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .child(Input::new(&self.prompt_input).xsmall().cleanable(true))
                        .child(
                            div()
                                .h_flex()
                                .justify_end()
                                .gap_1()
                                .child(
                                    Button::new("exp-prompt-cancel")
                                        .label(rust_i18n::t!("workspace.explorer.cancel").to_string())
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.cancel_prompt(cx);
                                        })),
                                )
                                .child(
                                    Button::new("exp-prompt-ok")
                                        .label(rust_i18n::t!("workspace.explorer.confirm").to_string())
                                        .primary()
                                        .xsmall()
                                        .on_click(cx.listener(|panel, _, window, cx| {
                                            panel.submit_prompt(window, cx);
                                        })),
                                ),
                        ),
                )
            })
            .when_some(self.delete_confirm.clone(), |this, (_, name)| {
                this.child(
                    div()
                        .v_flex()
                        .p_2()
                        .gap_2()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(rust_i18n::t!("workspace.explorer.delete_confirm_msg", name = name).to_string()),
                        )
                        .child(
                            div()
                                .h_flex()
                                .justify_end()
                                .gap_1()
                                .child(
                                    Button::new("exp-del-cancel")
                                        .label(rust_i18n::t!("workspace.explorer.cancel").to_string())
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.delete_confirm = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("exp-del-confirm")
                                        .label(rust_i18n::t!("workspace.explorer.delete").to_string())
                                        .danger()
                                        .xsmall()
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.confirm_delete(cx);
                                        })),
                                ),
                        ),
                )
            })
            .when_some(self.status_notice.clone(), |this, msg| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .text_color(cx.theme().danger_foreground)
                        .bg(cx.theme().danger)
                        .child(msg),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(!has_ws, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .gap_2()
                                .child(
                                    Icon::new(IconName::Folder)
                                        .size_6()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .text_xs()
                                        .font_semibold()
                                        .text_center()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("workspace.explorer.empty_title").to_string()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .text_size(px(11.))
                                        .text_center()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("workspace.explorer.empty_desc").to_string()),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .justify_center()
                                        .gap_1p5()
                                        .mt_1()
                                        .child(
                                            Button::new("exp-empty-open")
                                                .label(rust_i18n::t!("workspace.explorer.open_folder").to_string())
                                                .secondary()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .px_3p5()
                                                .on_click(cx.listener(|panel, _, _, cx| {
                                                    panel.pick_folder_native(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("exp-empty-connect")
                                                .label(rust_i18n::t!("workspace.explorer.path_btn").to_string())
                                                .ghost()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .px_3()
                                                .on_click(cx.listener(|panel, _, window, cx| {
                                                    panel.begin_prompt(
                                                        PromptMode::ConnectFolder,
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        ),
                                ),
                        )
                    })
                    .when(has_ws && self.workspace_section_open, |this| match &self.load_status {
                        LoadStatus::Loading if row_count == 0 => this.child(
                            div()
                                .v_flex()
                                .p_3()
                                .gap_2()
                                .children([0.62_f32, 0.88, 0.70, 0.56, 0.78, 0.48].into_iter().map(
                                    |ratio| {
                                        div()
                                            .h(px(14.))
                                            .w(relative(ratio))
                                            .rounded_md()
                                            .bg(cx.theme().secondary)
                                    },
                                )),
                        ),
                        LoadStatus::Error(err) => this.child(
                            div()
                                .v_flex()
                                .p_4()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("workspace.explorer.read_error", err = err).to_string()),
                                )
                                .child(
                                    Button::new("exp-retry")
                                        .label(rust_i18n::t!("workspace.explorer.try_again").to_string())
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.refresh(cx);
                                        })),
                                ),
                        ),
                        _ => this.child(
                            uniform_list(
                                "explorer-file-tree",
                                row_count,
                                cx.processor(|panel, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .filter_map(|ix| {
                                            panel
                                                .visible_rows
                                                .get(ix)
                                                .map(|row| panel.render_tree_row(row, ix, cx))
                                        })
                                        .collect()
                                }),
                            )
                            .size_full()
                            .p_1(),
                        ),
                    }),
            )
            .child(
                div()
                    .v_flex()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        div()
                            .id("exp-canvas-header")
                            .h(px(28.))
                            .px_3()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().list_hover))
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.canvas_section_open = !panel.canvas_section_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Icon::new(if self.canvas_section_open {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .size_3(),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child(rust_i18n::t!("workspace.explorer.canvas").to_string()),
                                    )
                                    .when(!self.recent_canvases.is_empty(), |this| {
                                        this.child(
                                            div()
                                                .px_1()
                                                .rounded_full()
                                                .bg(cx.theme().secondary)
                                                .text_size(px(11.))
                                                .font_features(tabular_nums())
                                                .child(canvas_count.clone()),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(rust_i18n::t!("workspace.explorer.top_5").to_string()),
                            ),
                    )
                    .when(self.canvas_section_open, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .p_1()
                                .gap_1()
                                .max_h(px(160.))
                                .when(self.recent_canvases.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .px_3()
                                            .py_1()
                                            .text_size(px(11.))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(rust_i18n::t!("workspace.explorer.no_recent_canvas").to_string()),
                                    )
                                })
                                .children(self.recent_canvases.iter().enumerate().map(
                                    |(ix, item)| {
                                        let formatted: SharedString =
                                            format_canvas_title(&item.title).into();
                                        let time_str: SharedString = item.time_str.clone().into();
                                        let cloned = item.clone();
                                        div()
                                            .id(("exp-canvas-item", ix))
                                            .h_flex()
                                            .items_center()
                                            .justify_between()
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(cx.theme().list_hover))
                                            .on_click(cx.listener(move |_panel, _, _, cx| {
                                                cx.emit(ExplorerEvent::OpenCanvas(cloned.clone()));
                                            }))
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .truncate()
                                                    .min_w_0()
                                                    .child(formatted),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(cx.theme().muted_foreground)
                                                    .font_features(tabular_nums())
                                                    .child(time_str),
                                            )
                                    },
                                )),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatten_visible_rows_respects_collapsed_and_expanded_dirs() {
        let tree = vec![
            ExplorerNode {
                name: "docs".to_string(),
                path: "e:/ws/docs".to_string(),
                is_dir: true,
                ext: String::new(),
                children: vec![ExplorerNode {
                    name: "readme.md".to_string(),
                    path: "e:/ws/docs/readme.md".to_string(),
                    is_dir: false,
                    ext: ".md".to_string(),
                    children: vec![],
                }],
            },
            ExplorerNode {
                name: "budget.xlsx".to_string(),
                path: "e:/ws/budget.xlsx".to_string(),
                is_dir: false,
                ext: ".xlsx".to_string(),
                children: vec![],
            },
        ];

        let mut expanded = HashSet::new();
        let collapsed = flatten_visible_rows(&tree, &expanded);
        assert_eq!(collapsed.len(), 2);

        expanded.insert("e:/ws/docs".to_string());
        let open = flatten_visible_rows(&tree, &expanded);
        assert_eq!(open.len(), 3);
        assert_eq!(open[1].name.as_ref(), "readme.md");
        assert_eq!(open[1].depth, 1);
    }

    #[test]
    fn format_canvas_title_strips_markdown_symbols_and_emojis() {
        assert_eq!(format_canvas_title("### **FINANCIAL REPORT**"), "Financial Report");
        assert_eq!(format_canvas_title("   "), "Document Canvas");
        assert_eq!(format_canvas_title("## 📊 Q1 Sales_Summary"), "Q1 SalesSummary");
    }
}
