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
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Input::new(state).appearance(false).bordered(false).small()),
        )
}
