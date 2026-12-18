use crate::panels::center::CenterPanel;
use crate::panels::chat::ChatPanel;
use crate::panels::explorer::ExplorerPanel;
use crate::panels::search::WorkspaceSearchPanel;
use crate::panels::sop::SopPlaybookPanel;
use crate::panels::source_control::SourceControlPanel;
use crate::shell::activity_bar::SidebarView;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};

pub struct LeftSidebarHost {
    focus_handle: FocusHandle,
    active_view: SidebarView,
    explorer: Entity<ExplorerPanel>,
    search: Entity<WorkspaceSearchPanel>,
    source_control: Entity<SourceControlPanel>,
    sop: Entity<SopPlaybookPanel>,
    workspace_label: SharedString,
    session_count: usize,
    diff_count: usize,
}

impl LeftSidebarHost {
    pub fn new(
        explorer: Entity<ExplorerPanel>,
        search: Entity<WorkspaceSearchPanel>,
        source_control: Entity<SourceControlPanel>,
        sop: Entity<SopPlaybookPanel>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            active_view: SidebarView::Explorer,
            explorer,
            search,
            source_control,
            sop,
            workspace_label: "No Workspace".into(),
            session_count: 0,
            diff_count: 0,
        }
    }

    pub fn set_state(
        &mut self,
        view: SidebarView,
        workspace_label: SharedString,
        session_count: usize,
        diff_count: usize,
        cx: &mut Context<Self>,
    ) {
        self.active_view = view;
        self.workspace_label = workspace_label;
        self.session_count = session_count;
        self.diff_count = diff_count;
        cx.notify();
    }
}

impl EventEmitter<PanelEvent> for LeftSidebarHost {}

impl Focusable for LeftSidebarHost {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for LeftSidebarHost {
    fn panel_name(&self) -> &'static str {
        "ArunikaLeftSidebar"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }

    fn zoomable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for LeftSidebarHost {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.active_view.label()
    }

    fn title_bar(&self, _: &App) -> bool {
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for LeftSidebarHost {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        match self.active_view {
            SidebarView::Explorer => div()
                .size_full()
                .min_h_0()
                .child(self.explorer.clone()),
            SidebarView::SourceControl => div()
                .size_full()
                .min_h_0()
                .child(self.source_control.clone()),
            SidebarView::Search => div()
                .size_full()
                .min_h_0()
                .child(self.search.clone()),
            SidebarView::Sop => div()
                .size_full()
                .min_h_0()
                .child(self.sop.clone()),
        }
    }
}

pub struct CenterWorkspaceHost {
    focus_handle: FocusHandle,
    center: Entity<CenterPanel>,
}

impl CenterWorkspaceHost {
    pub fn new(center: Entity<CenterPanel>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            center,
        }
    }
}

impl EventEmitter<PanelEvent> for CenterWorkspaceHost {}

impl Focusable for CenterWorkspaceHost {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for CenterWorkspaceHost {
    fn panel_name(&self) -> &'static str {
        "ArunikaCenterWorkspace"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for CenterWorkspaceHost {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Workspace"
    }

    fn title_bar(&self, _: &App) -> bool {
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for CenterWorkspaceHost {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(self.center.clone())
    }
}

pub struct RightChatHost {
    focus_handle: FocusHandle,
    chat: Entity<ChatPanel>,
}

impl RightChatHost {
    pub fn new(chat: Entity<ChatPanel>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            chat,
        }
    }
}

impl EventEmitter<PanelEvent> for RightChatHost {}

impl Focusable for RightChatHost {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for RightChatHost {
    fn panel_name(&self) -> &'static str {
        "ArunikaRightChat"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for RightChatHost {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Chat"
    }

    fn title_bar(&self, _: &App) -> bool {
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for RightChatHost {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(self.chat.clone())
    }
}
