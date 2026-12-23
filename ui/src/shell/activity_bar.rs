use crate::components::icon_pill_button;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarView {
    #[default]
    Explorer,
    SourceControl,
    Search,
}

impl SidebarView {
    pub fn id_key(&self) -> &'static str {
        match self {
            Self::Explorer => "Explorer",
            Self::SourceControl => "Document Changes",
            Self::Search => "Workspace Search",
        }
    }

    pub fn label(&self) -> SharedString {
        match self {
            Self::Explorer => rust_i18n::t!("shell.sidebar.explorer").to_string().into(),
            Self::SourceControl => rust_i18n::t!("shell.sidebar.source_control").to_string().into(),
            Self::Search => rust_i18n::t!("shell.sidebar.search").to_string().into(),
        }
    }

    pub fn icon(&self) -> Icon {
        match self {
            Self::Explorer => Icon::new(IconName::Folder),
            Self::SourceControl => Icon::new(AssetIcon::GitPullRequest),
            Self::Search => Icon::new(IconName::Search),
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::Explorer, Self::SourceControl, Self::Search]
    }
}

pub fn render_activity_bar<F, G>(
    active_view: SidebarView,
    left_open: bool,
    changes_count: usize,
    on_select: F,
    on_open_workspace_settings: G,
    cx: &App,
) -> impl IntoElement
where
    F: Fn(SidebarView, &mut Window, &mut App) + Clone + 'static,
    G: Fn(&mut Window, &mut App) + 'static,
{
    let badge_text: SharedString = if changes_count > 99 {
        "99+".into()
    } else {
        changes_count.to_string().into()
    };

    div()
        .id("workstation-activity-bar")
        .v_flex()
        .w(px(48.))
        .h_full()
        .flex_shrink_0()
        .bg(cx.theme().sidebar)
        .border_r_1()
        .border_color(cx.theme().sidebar_border)
        .py_2()
        .child(
            div()
                .v_flex()
                .items_center()
                .gap_2()
                .children(SidebarView::all().into_iter().map(|view| {
                    let is_active = left_open && active_view == view;
                    let on_select = on_select.clone();
                    let id_str: SharedString = format!("activity-{}", view.id_key()).into();
                    let btn = Button::new(id_str)
                        .icon(view.icon())
                        .small()
                        .tooltip(view.label())
                        .on_click(move |_, window, cx| on_select(view, window, cx));
                    let styled_btn = if is_active { btn.secondary() } else { btn.ghost() };

                    div()
                        .relative()
                        .w_full()
                        .h_flex()
                        .justify_center()
                        .when(is_active, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_1()
                                    .bottom_1()
                                    .w(px(2.))
                                    .bg(cx.theme().primary),
                            )
                        })
                        .child(styled_btn)
                        .when(view == SidebarView::SourceControl && changes_count > 0, |this| {
                            let wide_badge = badge_text.chars().count() > 1;
                            this.child(
                                div()
                                    .absolute()
                                    .top(px(-1.))
                                    .right(px(2.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(16.))
                                    .when(!wide_badge, |d| d.w(px(16.)))
                                    .when(wide_badge, |d| d.min_w(px(16.)).px_1())
                                    .rounded_full()
                                    .bg(cx.theme().primary)
                                    .text_color(cx.theme().primary_foreground)
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .line_height(px(10.))
                                            .font_semibold()
                                            .text_center()
                                            .child(badge_text.clone()),
                                    ),
                            )
                        })
                })),
        )
        .child(div().flex_1())
        .child(
            div()
                .w_full()
                .h_flex()
                .justify_center()
                .child(
                    icon_pill_button(
                        "activity-workspace-settings",
                        IconName::Settings,
                        rust_i18n::t!("shell.sidebar.workspace_settings").to_string(),
                    )
                        .on_click(move |_, window, cx| on_open_workspace_settings(window, cx)),
                ),
        )
}
