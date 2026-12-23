pub mod activity_bar;
pub mod dock_host;
pub mod status_bar;
pub mod title_bar;

use crate::engine_bridge::EngineBridge;
use crate::pages::history::{HistoryPage, HistoryPageEvent};
use crate::pages::knowledge::{KnowledgePage, KnowledgePageEvent};
use crate::pages::settings::{SettingsPage, SettingsPageEvent};
use crate::pages::tasks::{TasksBoardPage, TasksPageEvent};
use crate::panels::center::{CenterPanel, CenterPanelEvent};
use crate::panels::chat::{ChatPanel, ChatPanelEvent};
use crate::panels::explorer::{ExplorerEvent, ExplorerPanel};
use crate::panels::onboarding::{MemoryOnboardingEvent, MemoryOnboardingModal, should_show_onboarding};
use crate::panels::search::{QuickOpenEvent, QuickOpenModal, QuickOpenMode, SearchPanelEvent, WorkspaceSearchPanel};
use crate::panels::source_control::{SourceControlEvent, SourceControlPanel};
use crate::panels::workspace_settings::WorkspaceSettingsModal;
use crate::theme::{set_theme_mode, toggle_theme_mode};
use activity_bar::{SidebarView, render_activity_bar};
use dock_host::{CenterWorkspaceHost, LeftSidebarHost, RightChatHost};
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::dock::{DockArea, DockLayout, DockPlacement, DockSkin, PanelHandle};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, actions, div,
    prelude::FluentBuilder as _, px,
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
        SetThemeLight,
        SetThemeDark,
        ToggleFullscreen,
        ToggleWordWrap,
        NewSession,
        OpenFolder,
        CloseFolder,
        OpenQuickOpenFiles,
        OpenQuickOpenSessions,
        OpenWorkspaceSearch,
        SaveActiveTab,
        ExitWindow,
        NavigateWorkstation,
        NavigateTasks,
        NavigateKnowledge,
        NavigateHistory,
        NavigateSettings,
        OpenGridFile,
        OpenWordFile,
        OpenPdfFile,
        OpenDeckFile,
        OpenAbout,
        DismissOverlay,
        QuickOpenMoveUp,
        QuickOpenMoveDown
    ]
);

#[derive(Debug, Clone, Copy)]
pub struct ShortcutSpec {
    pub id: &'static str,
    pub default_key: &'static str,
}

pub const EDITABLE_SHORTCUTS: [ShortcutSpec; 12] = [
    ShortcutSpec { id: "new_session", default_key: "ctrl-n" },
    ShortcutSpec { id: "open_folder", default_key: "ctrl-o" },
    ShortcutSpec { id: "navigate_settings", default_key: "ctrl-," },
    ShortcutSpec { id: "toggle_left_panel", default_key: "ctrl-b" },
    ShortcutSpec { id: "toggle_right_panel", default_key: "ctrl-j" },
    ShortcutSpec { id: "toggle_theme", default_key: "ctrl-shift-l" },
    ShortcutSpec { id: "toggle_word_wrap", default_key: "alt-z" },
    ShortcutSpec { id: "toggle_fullscreen", default_key: "f11" },
    ShortcutSpec { id: "quick_open_files", default_key: "ctrl-p" },
    ShortcutSpec { id: "quick_open_sessions", default_key: "ctrl-k" },
    ShortcutSpec { id: "workspace_search", default_key: "ctrl-shift-f" },
    ShortcutSpec { id: "save_active_tab", default_key: "ctrl-s" },
];

fn shortcut_action(id: &str) -> Option<Box<dyn gpui_kit::Action>> {
    match id {
        "new_session" => Some(Box::new(NewSession)),
        "open_folder" => Some(Box::new(OpenFolder)),
        "navigate_settings" => Some(Box::new(NavigateSettings)),
        "toggle_left_panel" => Some(Box::new(ToggleLeftPanel)),
        "toggle_right_panel" => Some(Box::new(ToggleRightPanel)),
        "toggle_theme" => Some(Box::new(ToggleTheme)),
        "toggle_word_wrap" => Some(Box::new(ToggleWordWrap)),
        "toggle_fullscreen" => Some(Box::new(ToggleFullscreen)),
        "quick_open_files" => Some(Box::new(OpenQuickOpenFiles)),
        "quick_open_sessions" => Some(Box::new(OpenQuickOpenSessions)),
        "workspace_search" => Some(Box::new(OpenWorkspaceSearch)),
        "save_active_tab" => Some(Box::new(SaveActiveTab)),
        _ => None,
    }
}

pub fn apply_shell_keybindings(
    cx: &mut App,
    overrides: &std::collections::BTreeMap<String, String>,
) {
    let editable_names: Vec<&'static str> = EDITABLE_SHORTCUTS
        .iter()
        .filter_map(|spec| shortcut_action(spec.id).map(|a| a.name()))
        .collect();
    let kept: Vec<KeyBinding> = {
        let km = cx.key_bindings();
        let km_ref = km.borrow();
        km_ref
            .bindings()
            .filter(|b| !editable_names.contains(&b.action().name()))
            .cloned()
            .collect()
    };
    let mut new_bindings = Vec::with_capacity(EDITABLE_SHORTCUTS.len());
    for spec in EDITABLE_SHORTCUTS {
        let Some(action) = shortcut_action(spec.id) else {
            continue;
        };
        let key = overrides
            .get(spec.id)
            .map(|s| s.as_str())
            .unwrap_or(spec.default_key);
        let binding = KeyBinding::load(key, action.boxed_clone(), None, false, None, cx)
            .or_else(|_| KeyBinding::load(spec.default_key, action, None, false, None, cx));
        if let Ok(b) = binding {
            new_bindings.push(b);
        }
    }
    {
        let km = cx.key_bindings();
        let mut km_mut = km.borrow_mut();
        km_mut.clear();
        km_mut.add_bindings(kept);
    }
    cx.bind_keys(new_bindings);
}

pub fn register_shell_keybindings(cx: &mut App) {
    let overrides = crate::ui_state::load_shortcuts();
    apply_shell_keybindings(cx, &overrides);
    cx.bind_keys([
        KeyBinding::new("escape", DismissOverlay, Some("QuickOpen")),
        KeyBinding::new("up", QuickOpenMoveUp, Some("QuickOpen")),
        KeyBinding::new("down", QuickOpenMoveDown, Some("QuickOpen")),
    ]);
}

pub struct WorkstationShell {
    focus_handle: FocusHandle,
    window_handle: gpui_kit::AnyWindowHandle,
    engine: EngineBridge,
    dock_area: Entity<DockArea>,
    explorer: Entity<ExplorerPanel>,
    search_panel: Entity<WorkspaceSearchPanel>,
    source_control: Entity<SourceControlPanel>,
    center_panel: Entity<CenterPanel>,
    chat_panel: Entity<ChatPanel>,
    history_page: Option<Entity<HistoryPage>>,
    tasks_page: Option<Entity<TasksBoardPage>>,
    settings_page: Option<Entity<SettingsPage>>,
    knowledge_page: Option<Entity<KnowledgePage>>,
    quick_open: Entity<QuickOpenModal>,
    left_host: Entity<LeftSidebarHost>,
    _center_host: Entity<CenterWorkspaceHost>,
    _right_host: Entity<RightChatHost>,
    active_route: AppRoute,
    history_loaded: bool,
    tasks_loaded: bool,
    knowledge_loaded: bool,
    settings_loaded: bool,
    active_sidebar: SidebarView,
    workspace_path: SharedString,
    model_label: SharedString,
    session_count: usize,
    status: ShellStatusState,
    metrics_in_flight: bool,
    metrics_dirty: bool,
    metrics_last_run: Option<std::time::Instant>,
    about_open: bool,
    checkpoint_toast: Option<(String, Option<String>)>,
    onboarding_modal: Option<Entity<MemoryOnboardingModal>>,
    workspace_settings_modal: Option<Entity<WorkspaceSettingsModal>>,
    _event_listener: Option<gpui_kit::Task<()>>,
    _metrics_task: Option<gpui_kit::Task<()>>,
    _network_task: Option<gpui_kit::Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl WorkstationShell {
    pub fn new(engine: EngineBridge, window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::engine_api::perf::timed("ui.shell.new", || Self::new_inner(engine, window, cx))
    }

    fn new_inner(engine: EngineBridge, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (dock_area, dock_skin) = DockSkin::dock_area("arunika-workstation", Some(1), window, cx);
        dock_skin.set_toggle_button_visible(true, cx);

        let initial_ws: Option<String> = crate::ui_state::load_last_workspace();
        let explorer = cx.new(|cx| ExplorerPanel::new(engine.clone(), initial_ws.clone(), window, cx));
        let search_panel =
            cx.new(|cx| WorkspaceSearchPanel::new(engine.clone(), initial_ws.clone(), window, cx));
        let source_control =
            cx.new(|cx| SourceControlPanel::new(engine.clone(), initial_ws.clone(), cx));
        let center_panel = cx.new(|cx| {
            CenterPanel::new(engine.clone(), initial_ws.clone(), cx)
        });
        let chat_panel =
            cx.new(|cx| ChatPanel::new(engine.clone(), initial_ws.clone(), window, cx));
        let quick_open =
            cx.new(|cx| QuickOpenModal::new(engine.clone(), initial_ws.clone(), window, cx));
        let explorer_for_host = explorer.clone();
        let search_for_host = search_panel.clone();
        let sc_for_host = source_control.clone();
        let center_for_host = center_panel.clone();
        let chat_for_host = chat_panel.clone();
        let left_host = cx.new(|cx| {
            LeftSidebarHost::new(
                explorer_for_host,
                search_for_host,
                sc_for_host,
                cx,
            )
        });
        let center_host = cx.new(|cx| CenterWorkspaceHost::new(center_for_host, cx));
        let right_host = cx.new(|cx| RightChatHost::new(chat_for_host, cx));

        let explorer_sub = cx.subscribe_in(&explorer, window, |shell, _, event, window, cx| match event {
            ExplorerEvent::OpenFile { path, name } => {
                let p = path.clone();
                let n = name.clone();
                shell.center_panel.update(cx, |cp, cx| cp.open_file(p, n, window, cx));
                shell.quick_open.update(cx, |m, _| m.record_recent_file(path.clone()));
                shell.status.lang_mode = detect_lang_label(name).into();
                cx.notify();
            }
            ExplorerEvent::OpenCanvas(item) => {
                let item_c = item.clone();
                shell.center_panel.update(cx, |cp, cx| cp.open_canvas(item_c, window, cx));
                shell.status.lang_mode = item.title.clone().into();
                cx.notify();
            }
            ExplorerEvent::WorkspaceChanged(root_opt) => {
                let next_ws = root_opt.clone().unwrap_or_default();
                let next_label: SharedString = if next_ws.is_empty() {
                    SharedString::default()
                } else {
                    workspace_short_name(&next_ws)
                };
                shell.search_panel.update(cx, |sp, cx| sp.set_workspace(root_opt.clone(), cx));
                shell.source_control.update(cx, |sc, cx| sc.set_workspace(root_opt.clone(), cx));
                shell.center_panel.update(cx, |cp, cx| cp.set_workspace(root_opt.clone(), cx));
                shell.chat_panel.update(cx, |cp, cx| cp.set_workspace(root_opt.clone(), cx));
                if let Some(ref tasks_page) = shell.tasks_page {
                    tasks_page.update(cx, |tp, cx| tp.set_workspace_path(next_ws.clone().into(), cx));
                }
                if let Some(ref settings_page) = shell.settings_page {
                    settings_page.update(cx, |sp, cx| sp.set_workspace_path(next_ws.clone().into(), cx));
                }
                if let Some(ref knowledge_page) = shell.knowledge_page {
                    knowledge_page.update(cx, |kp, cx| {
                        kp.set_workspace_path(next_ws.clone().into(), window, cx)
                    });
                }
                shell.quick_open.update(cx, |qo, cx| qo.set_workspace(root_opt.clone(), cx));
                shell.workspace_path = next_ws.into();
                shell.status.workspace_label = next_label;
                shell.tasks_loaded = false;
                shell.knowledge_loaded = false;
                shell.settings_loaded = false;
                shell.sync_hosts(cx);
                shell.refresh_metrics_async("explorer.workspace_changed", cx);
                cx.notify();
            }
            ExplorerEvent::RequestClosePanel => {
                if shell.dock_area.read(cx).is_dock_open(DockPlacement::Left) {
                    shell.toggle_dock(DockPlacement::Left, window, cx);
                }
            }
        });

        let search_sub = cx.subscribe_in(&search_panel, window, |shell, _, event, window, cx| match event {
            SearchPanelEvent::OpenFileAtLine { path, name, line } => {
                let p = path.clone();
                let n = name.clone();
                shell.center_panel.update(cx, |cp, cx| cp.open_file(p, n, window, cx));
                shell.quick_open.update(cx, |m, _| m.record_recent_file(path.clone()));
                shell.status.lang_mode = detect_lang_label(name).into();
                if let Some(ln) = line {
                    shell.status.cursor_line = *ln;
                }
                cx.notify();
            }
            SearchPanelEvent::RequestClosePanel => {
                if shell.dock_area.read(cx).is_dock_open(DockPlacement::Left) {
                    shell.toggle_dock(DockPlacement::Left, window, cx);
                }
            }
        });

        let quick_open_sub = cx.subscribe_in(&quick_open, window, |shell, _, event, window, cx| match event {
            QuickOpenEvent::SelectFile { path, name } => {
                let p = path.clone();
                let n = name.clone();
                shell.center_panel.update(cx, |cp, cx| cp.open_file(p, n, window, cx));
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

        let sc_sub = cx.subscribe_in(&source_control, window, |shell, _, event, window, cx| match event {
            SourceControlEvent::OpenDiff(item) => {
                let it = item.clone();
                shell.center_panel.update(cx, |cp, cx| cp.open_diff(it, cx));
                shell.status.lang_mode = rust_i18n::t!("shell.status.diff_prefix", name = item.file_name).to_string().into();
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
                shell.refresh_metrics_async("source_control.reverted_or_accepted", cx);
            }
            SourceControlEvent::DiscardUnsaved { path } => {
                shell.center_panel.update(cx, |cp, cx| {
                    cp.discard_unsaved_for_path(&path, window, cx);
                });
            }
            SourceControlEvent::AcceptUnsaved { path } => {
                shell.center_panel.update(cx, |cp, cx| {
                    cp.save_tab_by_path(&path, cx);
                });
            }
            SourceControlEvent::RequestOpenFolder => {
                shell.explorer.update(cx, |exp, cx| exp.pick_folder_native(cx));
            }
            SourceControlEvent::RequestClosePanel => {
                if shell.dock_area.read(cx).is_dock_open(DockPlacement::Left) {
                    shell.toggle_dock(DockPlacement::Left, window, cx);
                }
            }
        });

        let center_sub = cx.subscribe_in(&center_panel, window, |shell, _, event, window, cx| match event {
            CenterPanelEvent::ActiveTabChanged { title, line, col } => {
                shell.status.lang_mode = detect_lang_label(title.as_ref()).into();
                shell.status.cursor_line = *line;
                shell.status.cursor_col = *col;
                cx.notify();
            }
            CenterPanelEvent::CursorMoved { line, col } => {
                shell.status.cursor_line = *line;
                shell.status.cursor_col = *col;
                cx.notify();
            }
            CenterPanelEvent::RequestOpenFolder => {
                shell.explorer.update(cx, |exp, cx| exp.pick_folder_native(cx));
            }
            CenterPanelEvent::RequestQuickOpen => {
                shell.quick_open.update(cx, |qo, cx| {
                    qo.open_mode(QuickOpenMode::Files, window, cx);
                });
            }
            CenterPanelEvent::RequestToggleMaximize => {
                let left_open = shell.dock_area.read(cx).is_dock_open(DockPlacement::Left);
                let right_open = shell.dock_area.read(cx).is_dock_open(DockPlacement::Right);
                if left_open || right_open {
                    if left_open {
                        shell.toggle_dock(DockPlacement::Left, window, cx);
                    }
                    if right_open {
                        shell.toggle_dock(DockPlacement::Right, window, cx);
                    }
                } else {
                    shell.toggle_dock(DockPlacement::Left, window, cx);
                    shell.toggle_dock(DockPlacement::Right, window, cx);
                }
            }
            CenterPanelEvent::RevertDiff(path) => {
                shell.center_panel.update(cx, |cp, cx| {
                    cp.discard_unsaved_for_path(&path, window, cx);
                });
                if shell.source_control.read(cx).has_disk_change(&path) {
                    let ws = shell.workspace_path.to_string();
                    let eng = shell.engine.clone();
                    let p = path.clone();
                    let _ = shell.engine.spawn_blocking(move || {
                        eng.engine().revert_workspace_file(std::path::Path::new(&ws), &p, None)
                    });
                    shell.source_control.update(cx, |sc, cx| sc.refresh(cx));
                    shell.explorer.update(cx, |e, cx| e.refresh(cx));
                }
            }
            CenterPanelEvent::AcceptDiff(path) => {
                if shell.center_panel.read(cx).has_unsaved_path(&path) {
                    shell.center_panel.update(cx, |cp, cx| {
                        cp.save_tab_by_path(&path, cx);
                    });
                } else {
                    let ws = shell.workspace_path.to_string();
                    let eng = shell.engine.clone();
                    let p = path.clone();
                    let _ = shell.engine.spawn_blocking(move || {
                        eng.engine().accept_workspace_file(std::path::Path::new(&ws), &p, None)
                    });
                    shell.source_control.update(cx, |sc, cx| sc.refresh(cx));
                }
            }
            CenterPanelEvent::UnsavedChanged => {
                let drafts = shell.center_panel.read(cx).unsaved_drafts();
                shell.source_control.update(cx, |sc, cx| sc.set_unsaved_drafts(drafts, cx));
            }
            CenterPanelEvent::FileSaved {
                path,
                had_pending_agent_change,
                undo_snapshot,
            } => {
                let drafts = shell.center_panel.read(cx).unsaved_drafts();
                shell.source_control.update(cx, |sc, cx| {
                    sc.set_unsaved_drafts(drafts, cx);
                    sc.refresh(cx);
                });
                if *had_pending_agent_change {
                    shell.checkpoint_toast = Some((path.clone(), undo_snapshot.clone()));
                    cx.notify();
                }
                let ws_refresh = shell.workspace_path.to_string();
                if !ws_refresh.trim().is_empty() {
                    let eng = shell.engine.clone();
                    let _ = shell.engine.spawn_blocking(move || {
                        eng.engine().schedule_graph_refresh(&ws_refresh);
                    });
                }
            }
        });

        let chat_sub = cx.subscribe_in(&chat_panel, window, |shell, _, event, window, cx| match event {
            ChatPanelEvent::ActiveSessionChanged(Some(sid)) => {
                shell.explorer.update(cx, |exp, cx| exp.load_canvases_for_session(sid, cx));
                shell.refresh_metrics_async("chat.active_session_changed", cx);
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
                shell.refresh_metrics_async("chat.messages_updated", cx);
            }
            ChatPanelEvent::RequestClosePanel => {
                if shell.dock_area.read(cx).is_dock_open(DockPlacement::Right) {
                    shell.toggle_dock(DockPlacement::Right, window, cx);
                }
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

        let workspace_path = initial_ws.unwrap_or_default();
        let workspace_name: SharedString = if workspace_path.is_empty() {
            SharedString::default()
        } else {
            workspace_short_name(&workspace_path)
        };
        let model_label: SharedString = "default/auto".into();

        let status = ShellStatusState {
            workspace_label: workspace_name.clone(),
            ..Default::default()
        };

        let mut shell = Self {
            focus_handle: cx.focus_handle(),
            window_handle: window.window_handle(),
            engine,
            dock_area,
            explorer,
            search_panel,
            source_control,
            center_panel,
            chat_panel,
            history_page: None,
            tasks_page: None,
            settings_page: None,
            knowledge_page: None,
            quick_open,
            left_host,
            _center_host: center_host,
            _right_host: right_host,
            active_route: AppRoute::Workstation,
            history_loaded: false,
            tasks_loaded: false,
            knowledge_loaded: false,
            settings_loaded: false,
            active_sidebar: SidebarView::Explorer,
            workspace_path: workspace_path.into(),
            model_label,
            session_count: 0,
            status,
            metrics_in_flight: false,
            metrics_dirty: false,
            metrics_last_run: None,
            about_open: false,
            checkpoint_toast: None,
            onboarding_modal: None,
            workspace_settings_modal: None,
            _event_listener: None,
            _metrics_task: None,
            _network_task: None,
            _subscriptions: vec![
                explorer_sub,
                search_sub,
                quick_open_sub,
                sc_sub,
                chat_sub,
                center_sub,
            ],
        };
        shell.sync_hosts(cx);
        shell.refresh_default_model_async(cx);
        shell.refresh_metrics_async("shell.new", cx);
        shell.check_memory_onboarding(window, cx);
        shell.start_event_listener(cx);
        shell.start_network_monitor(cx);
        shell
    }

    #[cfg(test)]
    fn start_network_monitor(&mut self, _cx: &mut Context<Self>) {}

    #[cfg(not(test))]
    fn start_network_monitor(&mut self, cx: &mut Context<Self>) {
        self._network_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let engine_opt = this.read_with(cx, |s, _| s.engine.clone()).ok();
                let Some(eng) = engine_opt else {
                    break;
                };
                let rx = eng.spawn_blocking(|| {
                    let timeout = std::time::Duration::from_millis(1200);
                    let targets = ["1.1.1.1:443", "8.8.8.8:53"];
                    targets.iter().any(|addr| {
                        addr.parse::<std::net::SocketAddr>()
                            .ok()
                            .is_some_and(|sa| std::net::TcpStream::connect_timeout(&sa, timeout).is_ok())
                    })
                });
                if let Ok(online) = rx.await {
                    let updated = this.update(cx, |shell, cx| {
                        if shell.status.is_online != online {
                            shell.status.is_online = online;
                            cx.notify();
                        }
                    });
                    if updated.is_err() {
                        break;
                    }
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(8))
                    .await;
            }
        }));
    }

    fn check_memory_onboarding(&self, window: &mut Window, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let win_handle = window.window_handle();
        let rx = self.engine.spawn_bg(async move {
            eng.dispatch_json("GET", "/api/memory", serde_json::Value::Null)
                .await
                .ok()
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(val)) = rx.await else {
                return;
            };
            let (show, soul_filled, user_filled) = should_show_onboarding(&val);
            if !show {
                return;
            }
            _ = cx.update_window(win_handle, |_, window, cx| {
                _ = this.update(cx, |shell, cx| {
                    if let Some(existing) = &shell.onboarding_modal {
                        existing.update(cx, |m, cx| m.sync_state(soul_filled, user_filled, cx));
                    } else {
                        let modal = cx.new(|cx| {
                            MemoryOnboardingModal::new(
                                shell.engine.clone(),
                                soul_filled,
                                user_filled,
                                window,
                                cx,
                            )
                        });
                        let sub = cx.subscribe(&modal, |shell, _, evt, cx| match evt {
                            MemoryOnboardingEvent::Dismissed | MemoryOnboardingEvent::Completed => {
                                shell.onboarding_modal = None;
                                cx.notify();
                            }
                        });
                        shell._subscriptions.push(sub);
                        shell.onboarding_modal = Some(modal);
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn refresh_default_model_async(&self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let rx = self.engine.spawn_blocking(move || {
            let model_val = eng.engine().default_model_ref();
            let ws_root = eng.engine().active_workspace_root();
            (model_val, ws_root)
        });
        cx.spawn(async move |this, cx| {
            if let Ok((model_val, ws_root)) = rx.await {
                _ = this.update(cx, |shell, cx| {
                    let next_label: SharedString = format!(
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
                    let mut changed = false;
                    if shell.model_label != next_label {
                        shell.model_label = next_label;
                        changed = true;
                    }
                    if shell.workspace_path.is_empty() {
                        if let Some(root) = ws_root.filter(|s| !s.trim().is_empty()) {
                            shell.explorer.update(cx, |exp, cx| exp.set_workspace(Some(root), cx));
                            changed = true;
                        }
                    }
                    if changed {
                        shell.sync_hosts(cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn sync_hosts(&self, cx: &mut Context<Self>) {
        let ws_label = self.status.workspace_label.clone();
        let sidebar = self.active_sidebar;
        let session_count = self.session_count;
        let diff_count = self.status.diff_count;

        self.left_host.update(cx, |host, cx| {
            host.set_state(sidebar, ws_label.clone(), session_count, diff_count, cx);
        });
    }

    fn refresh_metrics_async(&mut self, source: &str, cx: &mut Context<Self>) {
        static WINDOW_SEC: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static CALLS_IN_SEC: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sec = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let prev = WINDOW_SEC.swap(sec, std::sync::atomic::Ordering::Relaxed);
        let rate = if prev == sec {
            CALLS_IN_SEC.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
        } else {
            CALLS_IN_SEC.store(1, std::sync::atomic::Ordering::Relaxed);
            1
        };
        let note = format!("source={}, calls_in_sec={}", source, rate);
        crate::engine_api::perf::record_metric("ui.shell.refresh_metrics_async.trigger", 0.0, Some(&note));

        if self.metrics_in_flight {
            self.metrics_dirty = true;
            return;
        }
        let delay = self
            .metrics_last_run
            .map(|last| {
                std::time::Duration::from_millis(500).saturating_sub(last.elapsed())
            })
            .unwrap_or(std::time::Duration::ZERO);
        self.metrics_in_flight = true;
        self.metrics_dirty = false;

        let eng = self.engine.clone();
        let include_sessions = matches!(self.active_route, AppRoute::History | AppRoute::Tasks);
        let rx = self.engine.spawn_bg(async move {
            #[cfg(all(feature = "engine", not(feature = "no-engine")))]
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            #[cfg(any(not(feature = "engine"), feature = "no-engine"))]
            let _ = delay;
            let eng_blocking = eng.clone();
            eng.spawn_blocking(move || {
                let sessions = if include_sessions {
                    Some(eng_blocking.engine().list_sessions(None, 200).len())
                } else {
                    None
                };
                let runs = eng_blocking.engine().active_run_ids().len();
                (sessions, runs)
            })
            .await
            .unwrap_or((None, 0))
        });
        self._metrics_task = Some(cx.spawn(async move |this, cx| {
            if let Ok((sessions_opt, runs)) = rx.await {
                _ = this.update(cx, |shell, cx| {
                    shell.metrics_in_flight = false;
                    shell.metrics_last_run = Some(std::time::Instant::now());
                    let mut changed = false;
                    if let Some(sessions) = sessions_opt {
                        if shell.session_count != sessions {
                            shell.session_count = sessions;
                            changed = true;
                        }
                    }
                    if shell.status.active_runs != runs {
                        shell.status.active_runs = runs;
                        changed = true;
                    }
                    if changed {
                        shell.sync_hosts(cx);
                        cx.notify();
                    }
                    if shell.metrics_dirty {
                        shell.metrics_dirty = false;
                        shell.refresh_metrics_async("coalesced_dirty", cx);
                    }
                });
            }
        }));
    }

    #[cfg(any(not(feature = "engine"), feature = "no-engine"))]
    fn start_event_listener(&mut self, _cx: &mut Context<Self>) {}

    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
    fn start_event_listener(&mut self, cx: &mut Context<Self>) {
        let mut rx = self.engine.subscribe_events();
        self._event_listener = Some(cx.spawn(async move |this, cx| {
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
                            || evt_type == "open_document_app"
                        {
                            let evt_owned = evt_type.to_string();
                            let evt_props = evt
                                .pointer("/payload/properties")
                                .or_else(|| evt.get("properties"))
                                .cloned()
                                .unwrap_or(serde_json::Value::Null);
                            let is_delta = matches!(
                                evt_owned.as_str(),
                                "session.next.text.delta"
                                    | "session.next.reasoning.delta"
                                    | "session.next.text.started"
                                    | "session.next.text.ended"
                                    | "session.next.reasoning.started"
                                    | "session.next.reasoning.ended"
                            );
                            let ok = this
                                .update(cx, |shell, cx| {
                                    if !evt_owned.starts_with("message.") && !is_delta {
                                        shell.refresh_metrics_async(&format!("event:{}", evt_owned), cx);
                                    }
                                    shell.chat_panel.update(cx, |cp, cx| {
                                        cp.handle_engine_event_payload(&evt_owned, &evt_props, cx);
                                    });
                                    if evt_owned == "file.edited" {
                                        shell.explorer.update(cx, |exp, cx| exp.refresh(cx));
                                        shell.source_control.update(cx, |sc, cx| sc.refresh(cx));
                                        let mut changed_paths = Vec::new();
                                        if let Some(p) = evt_props
                                            .get("file")
                                            .or_else(|| evt_props.get("path"))
                                            .and_then(|v| v.as_str())
                                        {
                                            changed_paths.push(p.to_string());
                                        }
                                        if let Some(arr) = evt_props.get("files").and_then(|v| v.as_array()) {
                                            for item in arr {
                                                if let Some(p) = item.as_str() {
                                                    changed_paths.push(p.to_string());
                                                }
                                            }
                                        }
                                        let win_handle = shell.window_handle;
                                        shell.center_panel.update(cx, |cp, cx| {
                                            cp.reload_open_files(&changed_paths, Some(win_handle), cx);
                                        });
                                    }
                                    if evt_owned == "open_document_app" {
                                        shell.explorer.update(cx, |exp, cx| exp.refresh(cx));
                                        shell.source_control.update(cx, |sc, cx| sc.refresh(cx));
                                        let app = evt_props
                                            .get("app")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .to_lowercase();
                                        let kind = match app.as_str() {
                                            "gridcraft" | "grid" | "excel" => {
                                                Some(crate::panels::center::model::TabKind::Grid)
                                            }
                                            "wordcraft" | "word" | "docx" => {
                                                Some(crate::panels::center::model::TabKind::Word)
                                            }
                                            "pdfcraft" | "pdf" => {
                                                Some(crate::panels::center::model::TabKind::Pdf)
                                            }
                                            "deckcraft" | "deck" | "pptx" => {
                                                Some(crate::panels::center::model::TabKind::Deck)
                                            }
                                            _ => None,
                                        };
                                        let doc_path = evt_props
                                            .get("path")
                                            .and_then(|v| v.as_str())
                                            .map(str::trim)
                                            .filter(|s| !s.is_empty())
                                            .map(|s| s.to_string());
                                        let doc_title = evt_props
                                            .get("title")
                                            .and_then(|v| v.as_str())
                                            .map(str::trim)
                                            .filter(|s| !s.is_empty())
                                            .map(|s| s.to_string());
                                        if let Some(k) = kind {
                                            shell.center_panel.update(cx, |cp, cx| {
                                                if let Some(path) = doc_path {
                                                    let title = doc_title.unwrap_or_else(|| {
                                                        std::path::Path::new(&path)
                                                            .file_name()
                                                            .and_then(|n| n.to_str())
                                                            .unwrap_or(&path)
                                                            .to_string()
                                                    });
                                                    cp.open_doc_file(path, title, k, cx);
                                                } else {
                                                    cp.open_app_workspace(k, cx);
                                                }
                                            });
                                        }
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
        }));
    }

    pub fn active_route(&self) -> AppRoute {
        self.active_route
    }

    #[cfg(test)]
    pub fn chat_panel(&self) -> Entity<ChatPanel> {
        self.chat_panel.clone()
    }

    #[cfg(test)]
    pub fn explorer_panel(&self) -> Entity<ExplorerPanel> {
        self.explorer.clone()
    }

    #[cfg(test)]
    pub fn center_panel(&self) -> Entity<CenterPanel> {
        self.center_panel.clone()
    }

    #[cfg(test)]
    pub fn focus_handle_for_test(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    #[cfg(test)]
    pub fn dock_open_states(&self, cx: &App) -> (bool, bool) {
        let dock = self.dock_area.read(cx);
        (
            dock.is_dock_open(DockPlacement::Left),
            dock.is_dock_open(DockPlacement::Right),
        )
    }

    fn ensure_history_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<HistoryPage> {
        if let Some(ref page) = self.history_page {
            return page.clone();
        }
        let engine = self.engine.clone();
        let page = cx.new(|cx| HistoryPage::new(engine, window, cx));
        let sub = cx.subscribe(&page, |shell, _, event, cx| match event {
            HistoryPageEvent::CloseRequested => {
                shell.select_route(AppRoute::Workstation, cx);
            }
            HistoryPageEvent::OpenSession { session_id, .. } => {
                let sid = session_id.clone();
                shell.chat_panel.update(cx, |cp, cx| cp.select_session(sid, cx));
                shell.select_route(AppRoute::Workstation, cx);
            }
        });
        self._subscriptions.push(sub);
        self.history_page = Some(page.clone());
        page
    }

    fn ensure_tasks_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TasksBoardPage> {
        if let Some(ref page) = self.tasks_page {
            return page.clone();
        }
        let engine = self.engine.clone();
        let ws = if self.workspace_path.is_empty() {
            None
        } else {
            Some(self.workspace_path.to_string())
        };
        let page = cx.new(|cx| TasksBoardPage::new(engine, ws, window, cx));
        let sub = cx.subscribe_in(&page, window, |shell, _, event, window, cx| match event {
            TasksPageEvent::CloseRequested => {
                shell.select_route(AppRoute::Workstation, cx);
            }
            TasksPageEvent::OpenFile { path, name } => {
                let p = path.clone();
                let n = name.clone();
                shell.center_panel.update(cx, |cp, cx| cp.open_file(p, n, window, cx));
                shell.select_route(AppRoute::Workstation, cx);
            }
        });
        self._subscriptions.push(sub);
        self.tasks_page = Some(page.clone());
        page
    }

    fn ensure_knowledge_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<KnowledgePage> {
        if let Some(ref page) = self.knowledge_page {
            return page.clone();
        }
        let engine = self.engine.clone();
        let ws = if self.workspace_path.is_empty() {
            None
        } else {
            Some(self.workspace_path.to_string())
        };
        let page = cx.new(|cx| KnowledgePage::new(engine, ws, window, cx));
        let sub = cx.subscribe(&page, |shell, _, event, cx| match event {
            KnowledgePageEvent::CloseRequested => {
                shell.select_route(AppRoute::Workstation, cx);
            }
        });
        self._subscriptions.push(sub);
        self.knowledge_page = Some(page.clone());
        page
    }

    fn ensure_settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<SettingsPage> {
        if let Some(ref page) = self.settings_page {
            return page.clone();
        }
        let engine = self.engine.clone();
        let ws = if self.workspace_path.is_empty() {
            None
        } else {
            Some(self.workspace_path.to_string())
        };
        let page = cx.new(|cx| SettingsPage::new(engine, ws, window, cx));
        let sub = cx.subscribe(&page, |shell, _, event, cx| match event {
            SettingsPageEvent::CloseRequested => {
                shell.select_route(AppRoute::Workstation, cx);
            }
            SettingsPageEvent::ProviderUpdated => {
                shell.refresh_default_model_async(cx);
                shell.chat_panel.update(cx, |cp, cx| cp.refresh_models(cx));
            }
        });
        self._subscriptions.push(sub);
        self.settings_page = Some(page.clone());
        page
    }

    pub fn select_route(&mut self, route: AppRoute, cx: &mut Context<Self>) {
        let started = std::time::Instant::now();
        if self.active_route != route {
            self.active_route = route;
            if route == AppRoute::History && !self.history_loaded {
                if let Some(ref hp) = self.history_page {
                    self.history_loaded = true;
                    hp.update(cx, |hp, cx| hp.refresh(cx));
                }
            } else if route == AppRoute::Tasks && !self.tasks_loaded {
                if let Some(ref tp) = self.tasks_page {
                    self.tasks_loaded = true;
                    tp.update(cx, |tp, cx| tp.refresh(cx));
                }
            }
            cx.notify();
        }
        let note = format!("route={}", route.id_key());
        crate::engine_api::perf::record_metric(
            "ui.shell.select_route",
            started.elapsed().as_secs_f64() * 1000.0,
            Some(&note),
        );
    }

    pub fn select_route_in(&mut self, route: AppRoute, window: &mut Window, cx: &mut Context<Self>) {
        let started = std::time::Instant::now();
        if self.active_route != route {
            self.active_route = route;
            match route {
                AppRoute::History => {
                    let hp = self.ensure_history_page(window, cx);
                    if !self.history_loaded {
                        self.history_loaded = true;
                        hp.update(cx, |hp, cx| hp.refresh(cx));
                    }
                }
                AppRoute::Tasks => {
                    let tp = self.ensure_tasks_page(window, cx);
                    if !self.tasks_loaded {
                        self.tasks_loaded = true;
                        tp.update(cx, |tp, cx| tp.refresh(cx));
                    }
                }
                AppRoute::Knowledge => {
                    let kp = self.ensure_knowledge_page(window, cx);
                    if !self.knowledge_loaded {
                        self.knowledge_loaded = true;
                        kp.update(cx, |kp, cx| kp.refresh(window, cx));
                    }
                }
                AppRoute::Settings => {
                    let sp = self.ensure_settings_page(window, cx);
                    if !self.settings_loaded {
                        self.settings_loaded = true;
                        sp.update(cx, |sp, cx| sp.refresh_all(window, cx));
                    }
                }
                AppRoute::Workstation => {}
            }
            cx.notify();
        }
        let note = format!("route={}", route.id_key());
        crate::engine_api::perf::record_metric(
            "ui.shell.select_route_in",
            started.elapsed().as_secs_f64() * 1000.0,
            Some(&note),
        );
        window.refresh();
        window.on_next_frame(move |_, _| {
            crate::engine_api::perf::record_metric(
                "ui.shell.select_route_next_frame",
                started.elapsed().as_secs_f64() * 1000.0,
                Some(&note),
            );
        });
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

    pub fn toggle_word_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status.word_wrap = !self.status.word_wrap;
        let wrap = self.status.word_wrap;
        self.center_panel.update(cx, |cp, cx| cp.set_word_wrap(wrap, window, cx));
        cx.notify();
    }

    pub fn prompt_and_open_document(
        &mut self,
        prompt: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_route(AppRoute::Workstation, cx);
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(p) = paths.into_iter().next() {
                    let path = p.to_string_lossy().to_string();
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("document")
                        .to_string();
                    let _ = cx.update_window(win, |_, window, app| {
                        let _ = this.update(app, |shell, cx| {
                            shell.center_panel.update(cx, |cp, cx| {
                                cp.open_file(path.clone(), name.clone(), window, cx);
                            });
                            shell.status.lang_mode = detect_lang_label(&name).into();
                            cx.notify();
                        });
                    });
                }
            }
        })
        .detach();
    }
}

pub fn workspace_short_name(full: &str) -> SharedString {
    let trimmed = full.trim_end_matches(|c| c == '/' || c == '\\');
    if trimmed.is_empty() {
        return full.to_string().into();
    }
    trimmed
        .rsplit(|c| c == '/' || c == '\\')
        .next()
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left_open = self.dock_area.read(cx).is_dock_open(DockPlacement::Left);
        let right_open = self.dock_area.read(cx).is_dock_open(DockPlacement::Right);
        let view_entity = cx.entity().clone();

        let on_route = {
            let view = view_entity.clone();
            move |route: AppRoute, window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| shell.select_route_in(route, window, cx));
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
        let on_title_settings = {
            let view = view_entity.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| {
                    shell.select_route_in(AppRoute::Settings, window, cx)
                });
            }
        };
        let on_find_in_session = {
            let view = view_entity.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| {
                    shell.quick_open.update(cx, |m, cx| {
                        m.open_mode(QuickOpenMode::Sessions, window, cx);
                    });
                });
            }
        };
        let on_search_workspace = {
            let view = view_entity.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |shell, cx| {
                    shell.active_route = AppRoute::Workstation;
                    shell.active_sidebar = SidebarView::Search;
                    if !shell.dock_area.read(cx).is_dock_open(DockPlacement::Left) {
                        shell.toggle_dock(DockPlacement::Left, window, cx);
                    }
                    shell.sync_hosts(cx);
                    shell.search_panel.update(cx, |sp, cx| sp.focus_input(window, cx));
                    cx.notify();
                });
            }
        };
        let on_set_locale = {
            let view = view_entity.clone();
            move |code: &'static str, window: &mut Window, cx: &mut App| {
                crate::i18n::set_and_persist_locale(code);
                view.update(cx, |shell, cx| {
                    shell.explorer.update(cx, |_, cx| cx.notify());
                    shell.search_panel.update(cx, |_, cx| cx.notify());
                    shell.source_control.update(cx, |_, cx| cx.notify());
                    shell.center_panel.update(cx, |_, cx| cx.notify());
                    shell.chat_panel.update(cx, |_, cx| cx.notify());
                    shell.quick_open.update(cx, |_, cx| cx.notify());
                    if let Some(ref hp) = shell.history_page {
                        hp.update(cx, |_, cx| cx.notify());
                    }
                    if let Some(ref tp) = shell.tasks_page {
                        tp.update(cx, |_, cx| cx.notify());
                    }
                    if let Some(ref kp) = shell.knowledge_page {
                        kp.update(cx, |_, cx| cx.notify());
                    }
                    if let Some(ref sp) = shell.settings_page {
                        sp.update(cx, |_, cx| cx.notify());
                    }
                    cx.notify();
                });
                window.refresh();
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
            .on_action(cx.listener(|_, _: &SetThemeLight, window, cx| {
                set_theme_mode(gpui_kit::component::ThemeMode::Light, window, cx);
            }))
            .on_action(cx.listener(|_, _: &SetThemeDark, window, cx| {
                set_theme_mode(gpui_kit::component::ThemeMode::Dark, window, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleFullscreen, window, _| {
                window.toggle_fullscreen();
            }))
            .on_action(cx.listener(|shell, _: &ToggleWordWrap, window, cx| {
                shell.toggle_word_wrap(window, cx);
            }))
            .on_action(cx.listener(|shell, _: &NewSession, _, cx| {
                shell.select_route(AppRoute::Workstation, cx);
                shell.chat_panel.update(cx, |cp, cx| cp.create_new_chat(cx));
            }))
            .on_action(cx.listener(|shell, _: &OpenFolder, _, cx| {
                shell.explorer.update(cx, |exp, cx| exp.pick_folder_native(cx));
            }))
            .on_action(cx.listener(|shell, _: &CloseFolder, _, cx| {
                shell.explorer.update(cx, |exp, cx| exp.set_workspace_remembered(None, cx));
            }))
            .on_action(cx.listener(|_, _: &ExitWindow, window, _| {
                window.remove_window();
            }))
            .on_action(cx.listener(|shell, _: &NavigateWorkstation, _, cx| {
                shell.select_route(AppRoute::Workstation, cx);
            }))
            .on_action(cx.listener(|shell, _: &NavigateTasks, window, cx| {
                shell.select_route_in(AppRoute::Tasks, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &NavigateKnowledge, window, cx| {
                shell.select_route_in(AppRoute::Knowledge, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &NavigateHistory, window, cx| {
                shell.select_route_in(AppRoute::History, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &NavigateSettings, window, cx| {
                shell.select_route_in(AppRoute::Settings, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &OpenGridFile, _, cx| {
                shell.select_route(AppRoute::Workstation, cx);
                shell.center_panel.update(cx, |cp, cx| {
                    cp.open_app_workspace(crate::panels::center::model::TabKind::Grid, cx);
                });
                shell.status.lang_mode = "Spreadsheet".into();
                cx.notify();
            }))
            .on_action(cx.listener(|shell, _: &OpenWordFile, _, cx| {
                shell.select_route(AppRoute::Workstation, cx);
                shell.center_panel.update(cx, |cp, cx| {
                    cp.open_app_workspace(crate::panels::center::model::TabKind::Word, cx);
                });
                shell.status.lang_mode = "Document".into();
                cx.notify();
            }))
            .on_action(cx.listener(|shell, _: &OpenPdfFile, _, cx| {
                shell.select_route(AppRoute::Workstation, cx);
                shell.center_panel.update(cx, |cp, cx| {
                    cp.open_app_workspace(crate::panels::center::model::TabKind::Pdf, cx);
                });
                shell.status.lang_mode = "PDF".into();
                cx.notify();
            }))
            .on_action(cx.listener(|shell, _: &OpenDeckFile, _, cx| {
                shell.select_route(AppRoute::Workstation, cx);
                shell.center_panel.update(cx, |cp, cx| {
                    cp.open_app_workspace(crate::panels::center::model::TabKind::Deck, cx);
                });
                shell.status.lang_mode = "Presentation".into();
                cx.notify();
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
            .on_action(cx.listener(|shell, _: &SaveActiveTab, _, cx| {
                shell.center_panel.update(cx, |cp, cx| cp.save_active_tab(cx));
            }))
            .on_action(cx.listener(|shell, _: &OpenAbout, _, cx| {
                shell.about_open = true;
                cx.notify();
            }))
            .on_action(cx.listener(|shell, _: &DismissOverlay, _, cx| {
                shell.about_open = false;
                shell.quick_open.update(cx, |m, cx| m.close(cx));
                cx.notify();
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
                self.focus_handle.clone(),
                left_open,
                right_open,
                self.status.word_wrap,
                crate::i18n::current_locale(),
                TitleBarActions {
                    on_toggle_theme,
                    on_open_settings: on_title_settings,
                    on_find_in_session,
                    on_search_workspace,
                    on_set_locale,
                },
                window,
                cx,
            ))
            .child(
                div()
                    .h_flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .when(self.active_route == AppRoute::Workstation, |this| {
                        let on_open_ws_settings = {
                            let shell = cx.entity().clone();
                            move |window: &mut Window, cx: &mut gpui_kit::App| {
                                use gpui_kit::component::WindowExt as _;
                                let (ws, engine) = {
                                    let s = shell.read(cx);
                                    (s.workspace_path.to_string(), s.engine.clone())
                                };
                                let modal = cx.new(|cx| {
                                    WorkspaceSettingsModal::new(engine, ws, window, cx)
                                });
                                let shell_on_close = shell.clone();
                                let modal_view = modal.clone();
                                window.open_dialog(cx, move |dialog, _, _| {
                                    let shell_cb = shell_on_close.clone();
                                    dialog
                                        .w(px(900.))
                                        .title(rust_i18n::t!("shell.sidebar.workspace_settings").to_string())
                                        .overlay_closable(true)
                                        .on_close(move |_, _, cx| {
                                            shell_cb.update(cx, |s, _| {
                                                s.workspace_settings_modal = None;
                                            });
                                        })
                                        .child(modal_view.clone())
                                });
                                shell.update(cx, |shell, _| {
                                    shell.workspace_settings_modal = Some(modal);
                                });
                            }
                        };
                        this.child(render_activity_bar(
                            self.active_sidebar,
                            left_open,
                            self.status.diff_count,
                            on_select_sidebar,
                            on_open_ws_settings,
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
                    .when(self.active_route == AppRoute::History, |this| {
                        this.children(self.history_page.clone())
                    })
                    .when(self.active_route == AppRoute::Tasks, |this| {
                        this.children(self.tasks_page.clone())
                    })
                    .when(self.active_route == AppRoute::Settings, |this| {
                        this.children(self.settings_page.clone())
                    })
                    .when(self.active_route == AppRoute::Knowledge, |this| {
                        this.children(self.knowledge_page.clone())
                    }),
            )
            .child(render_status_bar(self.active_route, &self.status, on_route, cx))
            .when_some(self.checkpoint_toast.clone(), |this, (toast_path, undo_snap)| {
                let fname = std::path::Path::new(&toast_path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&toast_path)
                    .to_string();
                let undo_path = toast_path.clone();
                let undo_snap_clone = undo_snap.clone();
                this.child(
                    div()
                        .id("checkpoint-undo-toast")
                        .absolute()
                        .bottom(px(34.))
                        .right(px(16.))
                        .h_flex()
                        .items_center()
                        .gap_3()
                        .px_3p5()
                        .py_2()
                        .rounded_lg()
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(rust_i18n::t!("shell.toast.checkpoint_accepted", name = fname).to_string()),
                        )
                        .child(
                            Button::new("toast-undo-checkpoint")
                                .label(rust_i18n::t!("shell.toast.undo").to_string())
                                .primary()
                                .xsmall()
                                .on_click(cx.listener(move |shell, _, _, cx| {
                                    let ws = shell.workspace_path.to_string();
                                    let eng = shell.engine.clone();
                                    let p = undo_path.clone();
                                    let s = undo_snap_clone.clone();
                                    let rx = shell.engine.spawn_blocking(move || {
                                        eng.engine().undo_checkpoint(
                                            std::path::Path::new(&ws),
                                            &p,
                                            s.as_deref(),
                                        )
                                    });
                                    shell.checkpoint_toast = None;
                                    cx.notify();
                                    cx.spawn(async move |this, cx| {
                                        if rx.await.is_ok() {
                                            _ = this.update(cx, |shell, cx| {
                                                shell.source_control.update(cx, |sc, cx| sc.refresh(cx));
                                            });
                                        }
                                    })
                                    .detach();
                                })),
                        )
                        .child(
                            Button::new("toast-dismiss-checkpoint")
                                .icon(IconName::Close)
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(|shell, _, _, cx| {
                                    shell.checkpoint_toast = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(self.quick_open.clone())
            .when(self.about_open, |this| {
                let ws_label: String = if self.workspace_path.is_empty() {
                    rust_i18n::t!("shell.status.no_folder").to_string()
                } else {
                    self.workspace_path.to_string()
                };
                let about_rows: [(String, String); 8] = [
                    (rust_i18n::t!("shell.about.version").to_string(), env!("CARGO_PKG_VERSION").to_string()),
                    (rust_i18n::t!("shell.about.ui_framework").to_string(), "Native GPUI + gpui-component".to_string()),
                    (rust_i18n::t!("shell.about.rendering").to_string(), "gpui-pre (Direct3D 11 GPU)".to_string()),
                    (
                        rust_i18n::t!("shell.about.engine_runtime").to_string(),
                        "arunika-engine + arunika-llm-runtime + arunika-tool-runtime".to_string(),
                    ),
                    (
                        rust_i18n::t!("shell.about.document_suite").to_string(),
                        "arunika-grid, arunika-word, arunika-deck".to_string(),
                    ),
                    (rust_i18n::t!("shell.about.pdf_engine").to_string(), "arunika-pdf + arunika-krilla (Pure Rust)".to_string()),
                    (
                        rust_i18n::t!("shell.about.os").to_string(),
                        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
                    ),
                    (rust_i18n::t!("shell.about.workspace").to_string(), ws_label),
                ];
                let copy_text = std::iter::once("Arunika".to_string())
                    .chain(about_rows.iter().map(|(k, v)| format!("{}: {}", k, v)))
                    .collect::<Vec<_>>()
                    .join("\n");
                this.child(
                    div()
                        .id("about-modal-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(cx.theme().overlay)
                        .occlude()
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.about_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("about-modal-card")
                                .v_flex()
                                .w(px(500.))
                                .max_w_full()
                                .p_6()
                                .gap_4()
                                .rounded_xl()
                                .bg(cx.theme().popover)
                                .border_1()
                                .border_color(cx.theme().border)
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .h_flex()
                                        .items_start()
                                        .justify_between()
                                        .gap_3()
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .gap_3p5()
                                                .child(
                                                    div()
                                                        .w(px(38.))
                                                        .h(px(38.))
                                                        .flex_shrink_0()
                                                        .rounded_full()
                                                        .bg(cx.theme().info.opacity(0.14))
                                                        .border_2()
                                                        .border_color(cx.theme().info)
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            Icon::new(IconName::Info)
                                                                .size_4()
                                                                .text_color(cx.theme().info),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_lg()
                                                        .font_semibold()
                                                        .text_color(cx.theme().foreground)
                                                        .child("Arunika"),
                                                ),
                                        )
                                        .child(
                                            Button::new("about-x-btn")
                                                .icon(Icon::new(IconName::Close).size_3p5())
                                                .ghost()
                                                .w(px(30.))
                                                .h(px(30.))
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .tooltip(rust_i18n::t!("shell.about.close").to_string())
                                                .on_click(cx.listener(|shell, _, _, cx| {
                                                    shell.about_open = false;
                                                    cx.notify();
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .v_flex()
                                        .pl(px(52.))
                                        .gap_1()
                                        .children(about_rows.into_iter().map(|(label, val)| {
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().secondary_foreground)
                                                .child(format!("{}: {}", label, val))
                                        })),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .justify_end()
                                        .gap_2()
                                        .pt_1()
                                        .child(
                                            Button::new("about-copy-btn")
                                                .label(rust_i18n::t!("shell.about.copy").to_string())
                                                .secondary()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .px_4()
                                                .on_click(move |_, _, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                                        copy_text.clone(),
                                                    ));
                                                }),
                                        )
                                        .child(
                                            Button::new("about-ok-btn")
                                                .label(rust_i18n::t!("shell.about.ok").to_string())
                                                .primary()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .px_5()
                                                .on_click(cx.listener(|shell, _, _, cx| {
                                                    shell.about_open = false;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                )
            })
            .when_some(self.onboarding_modal.clone(), |this, modal| this.child(modal))
    }
}
