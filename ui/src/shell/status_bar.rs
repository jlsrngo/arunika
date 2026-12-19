use crate::shell::title_bar::AppRoute;
use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, px,
};

#[derive(Debug, Clone)]
pub struct ShellStatusState {
    pub workspace_label: SharedString,
    pub diff_count: usize,
    pub active_runs: usize,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub word_wrap: bool,
    pub lang_mode: SharedString,
}

impl Default for ShellStatusState {
    fn default() -> Self {
        Self {
            workspace_label: "No Folder".into(),
            diff_count: 0,
            active_runs: 0,
            cursor_line: 1,
            cursor_col: 1,
            word_wrap: true,
            lang_mode: "Plain Text".into(),
        }
    }
}

pub fn render_status_bar<R>(
    active_route: AppRoute,
    status: &ShellStatusState,
    on_select_route: R,
    cx: &App,
) -> impl IntoElement
where
    R: Fn(AppRoute, &mut Window, &mut App) + Clone + 'static,
{
    let run_text: SharedString = if status.active_runs > 0 {
        format!("Running: {}", status.active_runs).into()
    } else {
        "Online".into()
    };

    StatusBar::new()
        .h(px(44.))
        .px_3()
        .py_1()
        .bg(cx.theme().tab_bar)
        .border_t_1()
        .border_color(cx.theme().border)
        .text_xs()
        .text_color(cx.theme().secondary_foreground)
        .left(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .h(px(28.))
                .px_3()
                .rounded_full()
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().secondary_foreground)
                .max_w(px(180.))
                .child(Icon::new(IconName::Folder).size_3())
                .child(div().truncate().child(status.workspace_label.clone())),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .p_1()
                .rounded_full()
                .bg(cx.theme().background)
                .children(AppRoute::all().into_iter().map(|route| {
                    let on_select = on_select_route.clone();
                    let id_str: SharedString = format!("nav-{}", route.label()).into();
                    let btn = Button::new(id_str)
                        .icon(route.icon())
                        .label(route.label())
                        .small()
                        .rounded(ButtonRounded::Size(px(999.)))
                        .on_click(move |_, window, cx| on_select(route, window, cx));
                    if route == active_route {
                        btn.secondary()
                    } else {
                        btn.ghost()
                    }
                })),
        )
        .right(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .h(px(28.))
                .px_3()
                .rounded_full()
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().secondary_foreground)
                .font_features(tabular_nums())
                .child(Icon::new(IconName::Globe).size_3())
                .child(run_text),
        )
}
