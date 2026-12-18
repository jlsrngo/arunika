pub mod activity_bar;
pub mod dock_host;
pub mod status_bar;
pub mod title_bar;

use crate::engine_bridge::EngineBridge;
use crate::panels::chat::{ChatPanel, ChatPanelEvent};
use crate::panels::explorer::{ExplorerEvent, ExplorerPanel};
use crate::panels::search::{QuickOpenEvent, QuickOpenModal, QuickOpenMode, SearchPanelEvent, WorkspaceSearchPanel};
use crate::panels::sop::{
    FolderIngestionBanner, FolderIngestionEvent, SopCenterEvent, SopCenterView, SopPanelEvent,
    SopPlaybookPanel,
};
use crate::panels::source_control::{SourceControlEvent, SourceControlPanel};
use crate::theme::toggle_theme_mode;
use activity_bar::{SidebarView, render_activity_bar};
use dock_host::{CenterWorkspaceHost, LeftSidebarHost, RightChatHost};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockLayout, DockPlacement, DockSkin, PanelHandle};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, KeyBinding, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    Window, actions, div, prelude::FluentBuilder as _, px,
};
use std::sync::Arc;
use status_bar::{ShellStatusState, render_status_bar};
use title_bar::{AppRoute, TitleBarActions, render_title_bar};

actions!(
    arunika_shell,
    [
        ToggleLeftPanel,
        ToggleRightPanel,
        ToggleTheme,
        OpenQuickOpenFiles,
        OpenQuickOpenSessions,
        OpenWorkspaceSearch,
        DismissOverlay,
        QuickOpenMoveUp,
        QuickOpenMoveDown
    ]
);

pub fn register_shell_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-b", ToggleLeftPanel, None),
        KeyBinding::new("ctrl-j", ToggleRightPanel, None),
        KeyBinding::new("ctrl-shift-l", ToggleTheme, None),
        KeyBinding::new("ctrl-p", OpenQuickOpenFiles, None),
        KeyBinding::new("ctrl-k", OpenQuickOpenSessions, None),
        KeyBinding::new("ctrl-shift-f", OpenWorkspaceSearch, None),
        KeyBinding::new("escape", DismissOverlay, None),
        KeyBinding::new("up", QuickOpenMoveUp, None),
        KeyBinding::new("down", QuickOpenMoveDown, None),
    ]);
}

pub struct WorkstationShell {
    focus_handle: FocusHandle,
    engine: EngineBridge,
    dock_area: Entity<DockArea>,
    explorer: Entity<ExplorerPanel>,
    search_panel: Entity<WorkspaceSearchPanel>,
    source_control: Entity<SourceControlPanel>,
    sop_panel: Entity<SopPlaybookPanel>,
    sop_center: Entity<SopCenterView>,
    chat_panel: Entity<ChatPanel>,
    ingestion_banner: Entity<FolderIngestionBanner>,
    quick_open: Entity<QuickOpenModal>,
    left_host: Entity<LeftSidebarHost>,
    center_host: Entity<CenterWorkspaceHost>,
    _right_host: Entity<RightChatHost>,
    active_route: AppRoute,
    active_sidebar: SidebarView,
    workspace_path: SharedString,
    model_label: SharedString,
    session_count: usize,
    status: ShellStatusState,
    _subscriptions: Vec<Subscription>,
}

impl WorkstationShell {
    pub fn new(engine: EngineBridge, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (dock_area, dock_skin) = DockSkin::dock_area("arunika-workstation", Some(1), window, cx);
        dock_skin.set_toggle_button_visible(true, cx);

        let initial_ws = engine
            .engine()
            .active_workspace_root()
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .map(|p| p.to_string_lossy().to_string())
            });
        let explorer = cx.new(|cx| ExplorerPanel::new(engine.clone(), initial_ws.clone(), window, cx));
        let search_panel =
            cx.new(|cx| WorkspaceSearchPanel::new(engine.clone(), initial_ws.clone(), window, cx));
        let source_control =
            cx.new(|cx| SourceControlPanel::new(engine.clone(), initial_ws.clone(), cx));
        let sop_panel =
            cx.new(|cx| SopPlaybookPanel::new(engine.clone(), initial_ws.clone(), cx));
        let sop_center =
            cx.new(|cx| SopCenterView::new(engine.clone(), initial_ws.clone(), window, cx));
        let chat_panel =
            cx.new(|cx| ChatPanel::new(engine.clone(), initial_ws.clone(), window, cx));
        let ingestion_banner =
            cx.new(|cx| FolderIngestionBanner::new(engine.clone(), initial_ws.clone(), cx));
        let quick_open =
            cx.new(|cx| QuickOpenModal::new(engine.clone(), initial_ws.clone(), window, cx));
        let explorer_for_host = explorer.clone();
        let search_for_host = search_panel.clone();
        let sc_for_host = source_control.clone();
        let sop_for_host = sop_panel.clone();
        let sop_center_for_host = sop_center.clone();
        let chat_for_host = chat_panel.clone();
        let left_host = cx.new(|cx| {
            LeftSidebarHost::new(
                explorer_for_host,
                search_for_host,
                sc_for_host,
                sop_for_host,
                cx,
            )
        });
        let center_host = cx.new(|cx| CenterWorkspaceHost::new(sop_center_for_host, cx));
        let right_host = cx.new(|cx| RightChatHost::new(chat_for_host, cx));

        let explorer_sub = cx.subscribe(&explorer, |shell, _, event, cx| match event {
            ExplorerEvent::OpenFile { path, name } => {
                shell.quick_open.update(cx, |m, _| m.record_recent_file(path.clone()));
                shell.status.lang_mode = detect_lang_label(name).into();
                cx.notify();
            }
            ExplorerEvent::OpenCanvas(item) => {
                shell.status.lang_mode = item.title.clone().into();
                cx.notify();
            }
            ExplorerEvent::WorkspaceChanged(root_opt) => {
                let next_ws = root_opt.clone().unwrap_or_default();
                let next_label = if next_ws.is_empty() {
                    "No Folder".into()
                } else {
                    workspace_short_name(&next_ws)
                };
                shell.search_panel.update(cx, |sp, cx| sp.set_workspace(root_opt.clone(), cx));
                shell.source_control.update(cx, |sc, cx| sc.set_workspace(root_opt.clone(), cx));
                shell.sop_panel.update(cx, |sop, cx| sop.set_workspace(root_opt.clone(), cx));
                shell.sop_center.update(cx, |sc, _| sc.set_workspace(root_opt.clone()));
                shell.chat_panel.update(cx, |cp, cx| cp.set_workspace(root_opt.clone(), cx));
                shell.ingestion_banner.update(cx, |b, cx| b.set_workspace(root_opt.clone(), cx));
                shell.quick_open.update(cx, |qo, cx| qo.set_workspace(root_opt.clone(), cx));
                shell.workspace_path = next_ws.into();
                shell.status.workspace_label = next_label;
                shell.sync_hosts(cx);
                shell.refresh_metrics_async(cx);
                cx.notify();
            }
        });

        let search_sub = cx.subscribe(&search_panel, |shell, _, event, cx| match event {
            SearchPanelEvent::OpenFileAtLine { path, name, line } => {
                shell.quick_open.update(cx, |m, _| m.record_recent_file(path.clone()));
                shell.status.lang_mode = detect_lang_label(name).into();
                if let Some(ln) = line {
                    shell.status.cursor_line = *ln;
                }
                cx.notify();
            }
        });

        let quick_open_sub = cx.subscribe(&quick_open, |shell, _, event, cx| match event {
            QuickOpenEvent::SelectFile { name, .. } => {
                shell.status.lang_mode = detect_lang_label(name).into();
                cx.notify();
            }
            QuickOpenEvent::SelectSession { session_id } => {
                shell.chat_panel.update(cx, |cp, cx| cp.select_session(session_id.clone(), cx));
                cx.notify();
            }
            QuickOpenEvent::Closed => {
                cx.notify();
            }
        });

        let sc_sub = cx.subscribe(&source_control, |shell, _, event, cx| match event {
            SourceControlEvent::OpenDiff(item) => {
                shell.center_host.update(cx, |c, cx| c.set_show_sop_center(false, cx));
                shell.status.lang_mode = format!("Diff: {}", item.file_name).into();
                cx.notify();
            }
            SourceControlEvent::CountChanged(count) => {
                if shell.status.diff_count != *count {
                    shell.status.diff_count = *count;
                    shell.sync_hosts(cx);
                    cx.notify();
                }
            }
            SourceControlEvent::Reverted { .. } | SourceControlEvent::Accepted { .. } => {
                shell.explorer.update(cx, |exp, cx| exp.refresh(cx));
                shell.refresh_metrics_async(cx);
            }
        });

        let sop_panel_sub = cx.subscribe_in(&sop_panel, window, |shell, _, event, window, cx| match event {
            SopPanelEvent::OpenCenter { mode, playbook } => {
                shell.sop_center.update(cx, |sc, cx| {
                    sc.open(*mode, playbook.clone(), window, cx);
                });
                shell.center_host.update(cx, |c, cx| c.set_show_sop_center(true, cx));
                cx.notify();
            }
        });

        let sop_center_sub = cx.subscribe(&sop_center, |shell, _, event, cx| match event {
            SopCenterEvent::PlaybooksChanged => {
                shell.sop_panel.update(cx, |p, cx| p.refresh(cx));
            }
            SopCenterEvent::OpenFile(path) => {
                shell.status.lang_mode = detect_lang_label(path).into();
                shell.explorer.update(cx, |e, cx| e.refresh(cx));
                cx.notify();
            }
            SopCenterEvent::CloseCenter => {
                shell.center_host.update(cx, |c, cx| c.set_show_sop_center(false, cx));
                cx.notify();
            }
        });

        let ingest_sub = cx.subscribe(&ingestion_banner, |shell, _, event, cx| match event {
            FolderIngestionEvent::OpenFile(path) => {
                shell.status.lang_mode = detect_lang_label(path).into();
                cx.notify();
            }
            FolderIngestionEvent::RefreshExplorer => {
                shell.explorer.update(cx, |e, cx| e.refresh(cx));
                shell.source_control.update(cx, |s, cx| s.refresh(cx));
            }
        });

        let chat_sub = cx.subscribe_in(&chat_panel, window, |shell, _, event, window, cx| match event {
            ChatPanelEvent::ActiveSessionChanged(Some(sid)) => {
                shell.explorer.update(cx, |exp, cx| exp.load_canvases_for_session(sid, cx));
                shell.refresh_metrics_async(cx);
            }
            ChatPanelEvent::ActiveSessionChanged(None) => {
                shell.explorer.update(cx, |exp, cx| exp.set_recent_canvases(Vec::new(), cx));
            }
            ChatPanelEvent::OpenSearchSessions => {
                shell.quick_open.update(cx, |m, cx| {
                    m.open_mode(QuickOpenMode::Sessions, window, cx);
                });
            }
            ChatPanelEvent::ModelChanged(label) => {
                shell.model_label = label.clone();
                shell.sync_hosts(cx);
                cx.notify();
            }
            ChatPanelEvent::MessagesUpdated => {
                shell.refresh_metrics_async(cx);
            }
        });

        let left_handle = Arc::new(PanelHandle::new(left_host.clone()));
        let center_handle = Arc::new(PanelHandle::new(center_host.clone()));
        let right_handle = Arc::new(PanelHandle::new(right_host.clone()));

        dock_area.update(cx, |area, cx| {
            area.set_dock(
                DockPlacement::Left,
                DockLayout::tabs().panel_view(left_handle, cx),
                window,
                cx,
            );
            area.set_dock_size(DockPlacement::Left, px(256.), window, cx);
            area.set_center(
                DockLayout::tabs().panel_view(center_handle, cx),
                window,
                cx,
            );
            area.set_dock(
                DockPlacement::Right,
                DockLayout::tabs().panel_view(right_handle, cx),
                window,
                cx,
            );
            area.set_dock_size(DockPlacement::Right, px(320.), window, cx);
        });

        let workspace_path = initial_ws.unwrap_or_else(|| "Workspace".to_string());
        let workspace_name = workspace_short_name(&workspace_path);
        let model_val = engine.engine().default_model_ref();
        let model_label: SharedString = format!(
            "{}/{}",
            model_val
                .get("providerID")
                .and_then(|v| v.as_str())
                .unwrap_or("default"),
            model_val
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("auto")
        )
        .into();

        let status = ShellStatusState {
            workspace_label: workspace_name.clone(),
            ..Default::default()
        };

        let shell = Self {
            focus_handle: cx.focus_handle(),
            engine,
            dock_area,
            explorer,
            search_panel,
            source_control,
            sop_panel,
            sop_center,
            chat_panel,
            ingestion_banner,
            quick_open,
            left_host,
            center_host,
            _right_host: right_host,
            active_route: AppRoute::Workstation,
            active_sidebar: SidebarView::Explorer,
            workspace_path: workspace_path.into(),
            model_label,
            session_count: 0,
            status,
            _subscriptions: vec![
                explorer_sub,
                search_sub,
                quick_open_sub,
                sc_sub,
                sop_panel_sub,
                sop_center_sub,
                ingest_sub,
                chat_sub,
            ],
        };
        shell.sync_hosts(cx);
        shell.refresh_metrics_async(cx);
        shell.start_event_listener(cx);
        shell
    }

    fn sync_hosts(&self, cx: &mut Context<Self>) {
        let ws_label = self.status.workspace_label.clone();
        let model_label = self.model_label.clone();
        let sidebar = self.active_sidebar;
        let session_count = self.session_count;
        let diff_count = self.status.diff_count;

        self.left_host.update(cx, |host, cx| {
            host.set_state(sidebar, ws_label.clone(), session_count, diff_count, cx);
        });
        self.center_host.update(cx, |host, cx| {
            host.set_summary(ws_label, model_label, cx);
        });
    }

    fn refresh_metrics_async(&self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let ws = self.workspace_path.to_string();
        let rx = self.engine.spawn_blocking(move || {
            let sessions = eng.engine().list_sessions(None, 200).len();
            let diffs = eng
                .engine()
                .compute_workspace_diffs(std::path::Path::new(&ws))
                .len();
            let runs = eng.engine().active_run_ids().len();
            (sessions, diffs, runs)
        });
        cx.spawn(async move |this, cx| {
            if let Ok((sessions, diffs, runs)) = rx.await {
                _ = this.update(cx, |shell, cx| {
                    if shell.session_count != sessions
                        || shell.status.diff_count != diffs
                        || shell.status.active_runs != runs
                    {
                        shell.session_count = sessions;
                        shell.status.diff_count = diffs;
                        shell.status.active_runs = runs;
                        shell.sync_hosts(cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn start_event_listener(&self, cx: &mut Context<Self>) {
        let mut rx = self.engine.subscribe_events();
        cx.spawn(async move |this, cx| {
            loop {
                match rx.recv().await {
                    Ok(evt) => {
                        let evt_type = evt
                            .pointer("/payload/type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        if evt_type.starts_with("session.")
                            || evt_type.starts_with("file.")
                            || evt_type.starts_with("message.")
                            || evt_type.starts_with("question.")
                            || evt_type.starts_with("permission.")
                        {
                            let evt_owned = evt_type.to_string();
                            let ok = this
                                .update(cx, |shell, cx| {
                                    shell.refresh_metrics_async(cx);
                                    shell.chat_panel.update(cx, |cp, cx| {
                                        cp.handle_engine_event(&evt_owned, cx);
                                    });
                                    if evt_owned == "file.edited" {
                                        shell.explorer.update(cx, |exp, cx| exp.refresh(cx));
                                        shell.source_control.update(cx, |sc, cx| sc.refresh(cx));
                                        shell.ingestion_banner.update(cx, |b, cx| b.scan_now(cx));
                                    }
                                })
                                .is_ok();
                            if !ok {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        })
        .detach();
    }

    pub fn select_route(&mut self, route: AppRoute, cx: &mut Context<Self>) {
        if self.active_route != route {
            self.active_route = route;
            cx.notify();
        }
    }

    pub fn select_sidebar_view(
        &mut self,
        view: SidebarView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left_open = self.dock_area.read(cx).is_dock_open(DockPlacement::Left);
        if !left_open {
            self.active_sidebar = view;
            self.dock_area.update(cx, |area, cx| {
                area.toggle_dock(DockPlacement::Left, window, cx);
            });
            self.sync_hosts(cx);
            cx.notify();
        } else if self.active_sidebar == view {
            self.dock_area.update(cx, |area, cx| {
                area.toggle_dock(DockPlacement::Left, window, cx);
            });
            cx.notify();
        } else {
            self.active_sidebar = view;
            self.sync_hosts(cx);
            cx.notify();
        }
    }

    pub fn toggle_dock(
        &mut self,
        placement: DockPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dock_area.update(cx, |area, cx| {
            area.toggle_dock(placement, window, cx);
        });
        cx.notify();
    }

    pub fn toggle_word_wrap(&mut self, cx: &mut Context<Self>) {
        self.status.word_wrap = !self.status.word_wrap;
        cx.notify();
    }
}

pub fn workspace_short_name(full: &str) -> SharedString {
    std::path::Path::new(full)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(full)
        .to_string()
        .into()
}

pub fn detect_lang_label(name: &str) -> &'static str {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => "Rust",
        "ts" | "tsx" => "TypeScript",
        "js" | "jsx" | "mjs" => "JavaScript",
        "json" => "JSON",
        "md" | "mdx" => "Markdown",
        "toml" => "TOML",
        "xlsx" | "xls" | "csv" => "Spreadsheet",
        "docx" | "doc" => "Word",
        "pptx" | "ppt" => "Deck",
        "pdf" => "PDF",
        _ => "Plain Text",
    }
}

impl Focusable for WorkstationShell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for WorkstationShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left_open = self.dock_area.read(cx).is_dock_open(DockPlacement::Left);
        let right_open = self.dock_area.read(cx).is_dock_open(DockPlacement::Right);
        let view_entity = cx.entity().clone();

        let on_route = {
            let view = view_entity.clone();
            move |route: AppRoute, _: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| shell.select_route(route, cx));
            }
        };
        let on_quick_open = {
            let view = view_entity.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| {
                    shell.quick_open.update(cx, |m, cx| {
                        m.open_mode(QuickOpenMode::Files, window, cx);
                    });
                });
            }
        };
        let on_toggle_left = {
            let view = view_entity.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| shell.toggle_dock(DockPlacement::Left, window, cx));
            }
        };
        let on_toggle_right = {
            let view = view_entity.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| {
                    shell.toggle_dock(DockPlacement::Right, window, cx)
                });
            }
        };
        let on_toggle_theme = |window: &mut Window, cx: &mut App| {
            toggle_theme_mode(window, cx);
        };
        let on_select_sidebar = {
            let view = view_entity.clone();
            move |sidebar: SidebarView, window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| shell.select_sidebar_view(sidebar, window, cx));
            }
        };
        let on_open_settings = {
            let view = view_entity.clone();
            move |_: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| shell.select_route(AppRoute::Settings, cx));
            }
        };
        let on_word_wrap = {
            let view = view_entity.clone();
            move |_: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| shell.toggle_word_wrap(cx));
            }
        };

        div()
            .relative()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|shell, _: &ToggleLeftPanel, window, cx| {
                shell.toggle_dock(DockPlacement::Left, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &ToggleRightPanel, window, cx| {
                shell.toggle_dock(DockPlacement::Right, window, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleTheme, window, cx| {
                toggle_theme_mode(window, cx);
            }))
            .on_action(cx.listener(|shell, _: &OpenQuickOpenFiles, window, cx| {
                shell.quick_open.update(cx, |m, cx| {
                    m.open_mode(QuickOpenMode::Files, window, cx);
                });
            }))
            .on_action(cx.listener(|shell, _: &OpenQuickOpenSessions, window, cx| {
                shell.quick_open.update(cx, |m, cx| {
                    m.open_mode(QuickOpenMode::Sessions, window, cx);
                });
            }))
            .on_action(cx.listener(|shell, _: &OpenWorkspaceSearch, window, cx| {
                shell.active_route = AppRoute::Workstation;
                shell.active_sidebar = SidebarView::Search;
                if !shell.dock_area.read(cx).is_dock_open(DockPlacement::Left) {
                    shell.toggle_dock(DockPlacement::Left, window, cx);
                }
                shell.sync_hosts(cx);
                shell.search_panel.update(cx, |sp, cx| sp.focus_input(window, cx));
                cx.notify();
            }))
            .on_action(cx.listener(|shell, _: &DismissOverlay, _, cx| {
                shell.quick_open.update(cx, |m, cx| m.close(cx));
            }))
            .on_action(cx.listener(|shell, _: &QuickOpenMoveUp, _, cx| {
                if shell.quick_open.read(cx).is_open() {
                    shell.quick_open.update(cx, |m, cx| m.move_selection(-1, cx));
                }
            }))
            .on_action(cx.listener(|shell, _: &QuickOpenMoveDown, _, cx| {
                if shell.quick_open.read(cx).is_open() {
                    shell.quick_open.update(cx, |m, cx| m.move_selection(1, cx));
                }
            }))
            .v_flex()
            .size_full()
            .overflow_hidden()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(render_title_bar(
                self.active_route,
                self.status.workspace_label.clone(),
                self.model_label.clone(),
                left_open,
                right_open,
                TitleBarActions {
                    on_select_route: on_route,
                    on_quick_open,
                    on_toggle_left,
                    on_toggle_right,
                    on_toggle_theme,
                },
                cx,
            ))
            .when(self.active_route == AppRoute::Workstation, |this| {
                this.child(self.ingestion_banner.clone())
            })
            .child(
                div()
                    .h_flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .when(self.active_route == AppRoute::Workstation, |this| {
                        this.child(render_activity_bar(
                            self.active_sidebar,
                            left_open,
                            self.status.diff_count,
                            on_select_sidebar,
                            on_open_settings,
                            cx,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .h_full()
                                .child(self.dock_area.clone()),
                        )
                    })
                    .when(self.active_route != AppRoute::Workstation, |this| {
                        let route_label = self.active_route.label();
                        let back_view = view_entity.clone();
                        this.child(
                            div()
                                .v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_xl()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(route_label),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().secondary_foreground)
                                        .child("Page module is scheduled in Batches 11-13."),
                                )
                                .child(
                                    Button::new("back-to-workstation")
                                        .label("Back to Workstation")
                                        .secondary()
                                        .small()
                                        .on_click(move |_, _, cx| {
                                            back_view.update(cx, |shell, cx| {
                                                shell.select_route(AppRoute::Workstation, cx);
                                            });
                                        }),
                                ),
                        )
                    }),
            )
            .child(render_status_bar(&self.status, on_word_wrap, cx))
            .child(self.quick_open.clone())
    }
}
