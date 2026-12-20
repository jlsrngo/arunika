use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, StyledExt as _};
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
    Sop,
}

impl SidebarView {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Explorer => "Explorer",
            Self::SourceControl => "Document Changes",
            Self::Search => "Workspace Search",
            Self::Sop => "SOP Playbooks",
        }
    }

    pub fn icon(&self) -> IconName {
        match self {
            Self::Explorer => IconName::Folder,
            Self::SourceControl => IconName::Network,
            Self::Search => IconName::Search,
            Self::Sop => IconName::CircleCheck,
        }
    }

    pub fn all() -> [Self; 4] {
        [Self::Explorer, Self::SourceControl, Self::Search, Self::Sop]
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
                    let id_str: SharedString = format!("activity-{}", view.label()).into();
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
                            this.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right_1()
                                    .px_1()
                                    .rounded_full()
                                    .bg(cx.theme().primary)
                                    .text_color(cx.theme().primary_foreground)
                                    .text_size(px(11.))
                                    .font_medium()
                                    .font_features(tabular_nums())
                                    .child(badge_text.clone()),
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
                    Button::new("activity-workspace-settings")
                        .icon(IconName::Settings)
                        .small()
                        .ghost()
                        .tooltip("Workspace Settings")
                        .on_click(move |_, window, cx| on_open_workspace_settings(window, cx)),
                ),
        )
}
