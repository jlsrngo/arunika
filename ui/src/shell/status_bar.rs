use crate::assets::{history_icon, kanban_icon, message_square_icon, wifi_icon};
use crate::shell::title_bar::AppRoute;
use crate::theme::tabular_nums;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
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

    div()
        .h_flex()
        .w_full()
        .h(px(48.))
        .px_4()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .bg(cx.theme().tab_bar)
        .border_t_1()
        .border_color(cx.theme().border)
        .text_xs()
        .child(
            div()
                .h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_start()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .h(px(30.))
                        .px_3()
                        .rounded_full()
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .max_w(px(190.))
                        .child(Icon::new(IconName::Folder).size_3())
                        .child(div().truncate().child(status.workspace_label.clone())),
                ),
        )
        .child(
            div()
                .h_flex()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .p_1()
                .rounded_full()
                .bg(cx.theme().sidebar)
                .border_1()
                .border_color(cx.theme().border)
                .children(AppRoute::all().into_iter().map(|route| {
                    let is_active = route == active_route;
                    let on_select = on_select_route.clone();
                    let id_str: SharedString = format!("nav-{}", route.label()).into();
                    let selector_str = id_str.to_string();
                    let icon_color = if is_active {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    };
                    let text_color = if is_active {
                        cx.theme().foreground
                    } else {
                        cx.theme().secondary_foreground
                    };
                    div()
                        .id(id_str)
                        .debug_selector(move || selector_str.clone())
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .h(px(28.))
                        .px_3()
                        .rounded_full()
                        .cursor_pointer()
                        .when(is_active, |d| {
                            d.bg(cx.theme().secondary)
                                .border_1()
                                .border_color(cx.theme().input)
                                .font_semibold()
                        })
                        .when(!is_active, |d| {
                            d.hover(|s| {
                                s.bg(cx.theme().list_hover)
                                    .text_color(cx.theme().foreground)
                            })
                        })
                        .text_xs()
                        .text_color(text_color)
                        .on_click(move |_, window, cx| on_select(route, window, cx))
                        .child(match route {
                            AppRoute::Workstation => message_square_icon(px(14.))
                                .text_color(icon_color)
                                .into_any_element(),
                            AppRoute::Tasks => kanban_icon(px(14.))
                                .text_color(icon_color)
                                .into_any_element(),
                            AppRoute::History => history_icon(px(14.))
                                .text_color(icon_color)
                                .into_any_element(),
                            _ => Icon::new(route.icon())
                                .size(px(14.))
                                .text_color(icon_color)
                                .into_any_element(),
                        })
                        .child(route.label())
                })),
        )
        .child(
            div()
                .h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_end()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .h(px(30.))
                        .px_3()
                        .rounded_full()
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .font_features(tabular_nums())
                        .child(
                            wifi_icon(px(14.))
                                .text_color(cx.theme().secondary_foreground),
                        )
                        .child(run_text),
                ),
        )
}
