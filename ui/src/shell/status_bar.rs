use crate::shell::title_bar::AppRoute;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

#[derive(Debug, Clone)]
pub struct ShellStatusState {
    pub workspace_label: SharedString,
    pub diff_count: usize,
    pub active_runs: usize,
    pub is_online: bool,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub word_wrap: bool,
    pub lang_mode: SharedString,
}

impl Default for ShellStatusState {
    fn default() -> Self {
        Self {
            workspace_label: SharedString::default(),
            diff_count: 0,
            active_runs: 0,
            is_online: true,
            cursor_line: 1,
            cursor_col: 1,
            word_wrap: true,
            lang_mode: SharedString::default(),
        }
    }
}

pub fn render_editor_status_bar(
    cursor_line: usize,
    cursor_col: usize,
    word_wrap: bool,
    lang_mode: &SharedString,
    cx: &App,
) -> impl IntoElement {
    let lang_label: SharedString = if lang_mode.is_empty() {
        rust_i18n::t!("shell.status.plain_text").to_string().into()
    } else {
        lang_mode.clone()
    };
    let wrap_label: SharedString = if word_wrap {
        rust_i18n::t!("shell.status.wrap").to_string().into()
    } else {
        rust_i18n::t!("shell.status.no_wrap").to_string().into()
    };
    let cursor_label = format!("Ln {}, Col {}", cursor_line, cursor_col);

    div()
        .h_flex()
        .w_full()
        .h(px(24.))
        .px_3()
        .flex_shrink_0()
        .items_center()
        .justify_end()
        .bg(cx.theme().tab_bar)
        .border_t_1()
        .border_color(cx.theme().border)
        .text_size(px(11.))
        .text_color(cx.theme().secondary_foreground)
        .font_features(tabular_nums())
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_3p5()
                .child(cursor_label)
                .child("Spaces: 4")
                .child("UTF-8")
                .child("CRLF")
                .child(wrap_label)
                .child(lang_label),
        )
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
    let (run_icon, run_text, run_color) = if !status.is_online {
        (
            AssetIcon::WifiOff,
            SharedString::from(rust_i18n::t!("shell.status.offline").to_string()),
            cx.theme().danger,
        )
    } else if status.active_runs > 0 {
        (
            AssetIcon::Wifi,
            SharedString::from(rust_i18n::t!("shell.status.working").to_string()),
            cx.theme().warning,
        )
    } else {
        (
            AssetIcon::Wifi,
            SharedString::from(rust_i18n::t!("shell.status.online").to_string()),
            cx.theme().secondary_foreground,
        )
    };
    let ws_label: SharedString = if status.workspace_label.is_empty() {
        rust_i18n::t!("shell.status.no_folder").to_string().into()
    } else {
        status.workspace_label.clone()
    };

    div()
        .v_flex()
        .w_full()
        .flex_shrink_0()
        .child(
            div()
                .h_flex()
                .w_full()
                .h(px(56.))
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
                                .h(px(36.))
                                .px_3p5()
                                .rounded_full()
                                .bg(cx.theme().secondary)
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_xs()
                                .text_color(cx.theme().secondary_foreground)
                                .max_w(px(190.))
                                .child(Icon::new(IconName::Folder).size_3())
                                .child(div().truncate().child(ws_label)),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .p_1p5()
                        .rounded_full()
                        .bg(cx.theme().sidebar)
                        .border_1()
                        .border_color(cx.theme().border)
                        .children(AppRoute::all().into_iter().map(|route| {
                            let is_active = route == active_route;
                            let on_select = on_select_route.clone();
                            let id_str: SharedString = format!("nav-{}", route.id_key()).into();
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
                            gpui_kit::base::Button::new(id_str)
                                .debug_selector(move || selector_str.clone())
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .h(px(34.))
                                .px_3p5()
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
                                .child(
                                    Icon::new(route.icon())
                                        .size(px(14.))
                                        .text_color(icon_color),
                                )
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
                                .h(px(36.))
                                .px_3p5()
                                .rounded_full()
                                .bg(cx.theme().secondary)
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_xs()
                                .text_color(run_color)
                                .font_features(tabular_nums())
                                .child(
                                    Icon::new(run_icon)
                                        .size(px(14.))
                                        .text_color(run_color),
                                )
                                .child(run_text),
                        ),
                ),
        )
}
