use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, TitleBar};
use gpui_kit::{
    App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, px,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppRoute {
    #[default]
    Workstation,
    Knowledge,
    History,
    Tasks,
    Settings,
}

impl AppRoute {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Workstation => "Workstation",
            Self::Knowledge => "Knowledge",
            Self::History => "History",
            Self::Tasks => "Tasks",
            Self::Settings => "Settings",
        }
    }

    pub fn all() -> [Self; 5] {
        [
            Self::Workstation,
            Self::Knowledge,
            Self::History,
            Self::Tasks,
            Self::Settings,
        ]
    }
}

pub struct TitleBarActions<R, Q, L, C, T> {
    pub on_select_route: R,
    pub on_quick_open: Q,
    pub on_toggle_left: L,
    pub on_toggle_right: C,
    pub on_toggle_theme: T,
}

pub fn render_title_bar<R, Q, L, C, T>(
    active_route: AppRoute,
    workspace_name: SharedString,
    model_label: SharedString,
    left_open: bool,
    right_open: bool,
    actions: TitleBarActions<R, Q, L, C, T>,
    cx: &App,
) -> impl IntoElement
where
    R: Fn(AppRoute, &mut Window, &mut App) + Clone + 'static,
    Q: Fn(&mut Window, &mut App) + 'static,
    L: Fn(&mut Window, &mut App) + 'static,
    C: Fn(&mut Window, &mut App) + 'static,
    T: Fn(&mut Window, &mut App) + 'static,
{
    let is_dark = cx.theme().mode.is_dark();
    let left_icon = if left_open {
        IconName::PanelLeftClose
    } else {
        IconName::PanelLeftOpen
    };
    let right_icon = if right_open {
        IconName::PanelRightClose
    } else {
        IconName::PanelRightOpen
    };
    let theme_icon = if is_dark {
        IconName::Sun
    } else {
        IconName::Moon
    };

    TitleBar::new()
        .bg(cx.theme().title_bar)
        .border_b_1()
        .border_color(cx.theme().title_bar_border)
        .child(
            div()
                .h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .pr_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .child(Icon::new(IconName::Bot).size_4())
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child("Arunika"),
                                ),
                        )
                        .child(
                            div()
                                .px_2()
                                .py(px(2.))
                                .rounded_md()
                                .bg(cx.theme().secondary)
                                .text_xs()
                                .text_color(cx.theme().secondary_foreground)
                                .truncate()
                                .max_w(px(200.))
                                .child(workspace_name),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .children(AppRoute::all().into_iter().map(|route| {
                                    let on_select = actions.on_select_route.clone();
                                    let id_str: SharedString =
                                        format!("nav-{}", route.label()).into();
                                    let btn = Button::new(id_str)
                                        .label(route.label())
                                        .xsmall()
                                        .on_click(move |_, window, cx| on_select(route, window, cx));
                                    if route == active_route {
                                        btn.secondary()
                                    } else {
                                        btn.ghost()
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .px_2()
                                .py(px(2.))
                                .rounded_full()
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_size(px(11.))
                                .text_color(cx.theme().secondary_foreground)
                                .truncate()
                                .max_w(px(180.))
                                .child(model_label),
                        )
                        .child(
                            Button::new("title-quick-open")
                                .icon(IconName::Search)
                                .ghost()
                                .xsmall()
                                .tooltip("Quick Open (Ctrl+P)")
                                .on_click(move |_, window, cx| (actions.on_quick_open)(window, cx)),
                        )
                        .child(
                            Button::new("title-toggle-left")
                                .icon(left_icon)
                                .ghost()
                                .xsmall()
                                .tooltip("Toggle Left Sidebar")
                                .on_click(move |_, window, cx| (actions.on_toggle_left)(window, cx)),
                        )
                        .child(
                            Button::new("title-toggle-right")
                                .icon(right_icon)
                                .ghost()
                                .xsmall()
                                .tooltip("Toggle Chat Panel")
                                .on_click(move |_, window, cx| (actions.on_toggle_right)(window, cx)),
                        )
                        .child(
                            Button::new("title-toggle-theme")
                                .icon(theme_icon)
                                .ghost()
                                .xsmall()
                                .tooltip("Toggle Theme")
                                .on_click(move |_, window, cx| (actions.on_toggle_theme)(window, cx)),
                        ),
                ),
        )
}
