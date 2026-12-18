use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, px};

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

pub fn render_status_bar<F>(
    status: &ShellStatusState,
    on_toggle_word_wrap: F,
    cx: &App,
) -> impl IntoElement
where
    F: Fn(&mut Window, &mut App) + 'static,
{
    let cursor_text: SharedString =
        format!("Ln {}, Col {}", status.cursor_line, status.cursor_col).into();
    let wrap_text: SharedString = if status.word_wrap { "Wrap" } else { "No Wrap" }.into();
    let diff_text: SharedString = status.diff_count.to_string().into();
    let run_text: SharedString = if status.active_runs > 0 {
        format!("Running: {}", status.active_runs).into()
    } else {
        "In-Process".into()
    };

    StatusBar::new()
        .h(px(22.))
        .px_3()
        .bg(cx.theme().tab_bar)
        .border_t_1()
        .border_color(cx.theme().border)
        .text_size(px(11.))
        .text_color(cx.theme().secondary_foreground)
        .left(
            div()
                .h_flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(IconName::Folder).size_3())
                        .child(status.workspace_label.clone()),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .font_features(tabular_nums())
                        .child(Icon::new(IconName::Network).size_3())
                        .child(diff_text),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .font_features(tabular_nums())
                        .child(run_text),
                ),
        )
        .right(
            div()
                .h_flex()
                .items_center()
                .gap_3()
                .child(div().font_features(tabular_nums()).child(cursor_text))
                .child("Spaces: 4")
                .child("UTF-8")
                .child("CRLF")
                .child(
                    Button::new("status-word-wrap")
                        .label(wrap_text)
                        .ghost()
                        .xsmall()
                        .on_click(move |_, window, cx| on_toggle_word_wrap(window, cx)),
                )
                .child(div().font_semibold().child(status.lang_mode.clone())),
        )
}
