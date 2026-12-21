use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    App, Div, ElementId, Entity, ParentElement as _, SharedString, Styled as _, div, px,
};

pub fn pill_group(cx: &App) -> Div {
    div()
        .h_flex()
        .items_center()
        .gap_1p5()
        .p_1()
        .rounded_full()
        .bg(cx.theme().tab_bar)
        .border_1()
        .border_color(cx.theme().border)
}

pub fn pill_button(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool) -> Button {
    let btn = Button::new(id)
        .label(label)
        .small()
        .rounded(ButtonRounded::Size(px(999.)));
    if active { btn.secondary() } else { btn.ghost() }
}

pub fn primary_pill_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .label(label)
        .primary()
        .h(px(36.))
        .px_4()
        .rounded(ButtonRounded::Size(px(999.)))
}

pub fn secondary_pill_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .label(label)
        .secondary()
        .h(px(36.))
        .px_4()
        .rounded(ButtonRounded::Size(px(999.)))
}

pub fn icon_pill_button(
    id: impl Into<ElementId>,
    icon: IconName,
    tooltip: impl Into<SharedString>,
) -> Button {
    Button::new(id)
        .icon(Icon::new(icon).small())
        .secondary()
        .small()
        .rounded(ButtonRounded::Size(px(999.)))
        .tooltip(tooltip)
}

pub fn rounded_input_box(state: &Entity<InputState>, cx: &App) -> Div {
    input_box_shell(
        Input::new(state).appearance(false).bordered(false).small(),
        cx,
    )
}

pub fn search_input_box(state: &Entity<InputState>, cx: &App) -> Div {
    input_box_shell(
        Input::new(state)
            .appearance(false)
            .bordered(false)
            .small()
            .cleanable(true),
        cx,
    )
}

fn input_box_shell(input: Input, cx: &App) -> Div {
    div()
        .h_flex()
        .w_full()
        .items_center()
        .px_3()
        .py_1p5()
        .rounded(px(10.))
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
        .child(div().flex_1().min_w_0().child(input))
}

pub fn dropdown_pill_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> Button {
    Button::new(id)
        .label(label)
        .icon(Icon::new(IconName::ChevronDown).xsmall())
        .secondary()
        .small()
        .rounded(ButtonRounded::Size(px(999.)))
}

pub fn card_box(cx: &App) -> Div {
    div()
        .v_flex()
        .gap_3()
        .p_4()
        .rounded(px(12.))
        .bg(cx.theme().popover)
        .border_1()
        .border_color(cx.theme().border)
}

pub fn status_badge(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_2p5()
        .py_0p5()
        .rounded_full()
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .text_xs()
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(label.into())
}

pub fn modal_backdrop() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui_kit::hsla(0., 0., 0., 0.55))
}

pub fn popup_card(width_px: f32, cx: &App) -> Div {
    div()
        .v_flex()
        .w(gpui_kit::relative(0.75))
        .max_w(px(width_px.max(960.)))
        .max_h(gpui_kit::relative(0.75))
        .gap_4()
        .p_5()
        .rounded(px(14.))
        .bg(cx.theme().popover)
        .border_1()
        .border_color(cx.theme().border)
}

pub fn popup_header(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    cx: &App,
) -> Div {
    div()
        .v_flex()
        .gap_0p5()
        .child(
            div()
                .text_sm()
                .font_semibold()
                .text_color(cx.theme().foreground)
                .child(title.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(subtitle.into()),
        )
}
