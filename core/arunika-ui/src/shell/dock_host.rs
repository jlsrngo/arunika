use crate::panels::explorer::ExplorerPanel;
use crate::panels::search::WorkspaceSearchPanel;
use crate::panels::source_control::SourceControlPanel;
use crate::shell::activity_bar::SidebarView;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div, px,
};

pub struct LeftSidebarHost {
    focus_handle: FocusHandle,
    active_view: SidebarView,
    explorer: Entity<ExplorerPanel>,
    search: Entity<WorkspaceSearchPanel>,
    source_control: Entity<SourceControlPanel>,
    workspace_label: SharedString,
    session_count: usize,
    diff_count: usize,
}

impl LeftSidebarHost {
    pub fn new(
        explorer: Entity<ExplorerPanel>,
        search: Entity<WorkspaceSearchPanel>,
        source_control: Entity<SourceControlPanel>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            active_view: SidebarView::Explorer,
            explorer,
            search,
            source_control,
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            _ => div()
                .v_flex()
                .size_full()
                .bg(cx.theme().sidebar)
                .p_3()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().secondary_foreground)
                        .child(self.active_view.label()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .truncate()
                        .child(self.workspace_label.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "Sessions: {} | Changes: {}",
                            self.session_count, self.diff_count
                        )),
                ),
        }
    }
}

pub struct CenterWorkspaceHost {
    focus_handle: FocusHandle,
    workspace_label: SharedString,
    model_label: SharedString,
}

impl CenterWorkspaceHost {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            workspace_label: "No Workspace Selected".into(),
            model_label: "default".into(),
        }
    }

    pub fn set_summary(
        &mut self,
        workspace_label: SharedString,
        model_label: SharedString,
        cx: &mut Context<Self>,
    ) {
        self.workspace_label = workspace_label;
        self.model_label = model_label;
        cx.notify();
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .min_w_0()
            .items_center()
            .justify_center()
            .bg(cx.theme().background)
            .p_4()
            .gap_2()
            .child(
                div()
                    .text_base()
                    .font_semibold()
                    .text_color(cx.theme().foreground)
                    .child("Arunika Native Workstation"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().secondary_foreground)
                    .child(format!("Workspace: {}", self.workspace_label)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Active Model: {} (In-Process Engine)", self.model_label)),
            )
            .child(
                div()
                    .mt_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .max_w(px(480.))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Center tab bar, text editor, split diff, and document viewers connect here in Batches 10 & 14-17."),
            )
    }
}

pub struct RightChatHost {
    focus_handle: FocusHandle,
    session_count: usize,
    active_runs: usize,
}

impl RightChatHost {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            session_count: 0,
            active_runs: 0,
        }
    }

    pub fn set_metrics(&mut self, session_count: usize, active_runs: usize, cx: &mut Context<Self>) {
        self.session_count = session_count;
        self.active_runs = active_runs;
        cx.notify();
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .bg(cx.theme().sidebar)
            .p_3()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().secondary_foreground)
                    .child("AI Chat"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .child(format!("Sessions loaded: {}", self.session_count)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Active turns: {}", self.active_runs)),
            )
    }
}
