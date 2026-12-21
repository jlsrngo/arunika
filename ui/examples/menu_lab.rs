use arunika_ui::assets::ArunikaAssets;
use arunika_ui::shell::register_shell_keybindings;
use arunika_ui::shell::title_bar::{AppRoute, TitleBarActions, render_title_bar};
use arunika_ui::theme::{apply_arunika_theme, toggle_theme_mode};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, TitleBar};
use gpui_kit::{
    AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, TaskExt as _, Window, WindowOptions, div,
    prelude::FluentBuilder as _, px,
};

struct MenuLabView {
    focus_handle: FocusHandle,
    route: AppRoute,
    left_open: bool,
    right_open: bool,
    word_wrap: bool,
    frames: u64,
    last_event: String,
}

impl MenuLabView {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            route: AppRoute::Workstation,
            left_open: true,
            right_open: true,
            word_wrap: false,
            frames: 0,
            last_event: "ready".to_string(),
        }
    }
}

impl Focusable for MenuLabView {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for MenuLabView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames = self.frames.saturating_add(1);
        let focus = self.focus_handle.clone();
        let view = cx.entity();
        let view_settings = view.clone();
        let view_find = view.clone();
        let view_search = view.clone();
        let view_lang = view.clone();
        let route_label = self.route.label();
        let frames_text = format!("frames: {}", self.frames);
        let event_text = format!("last: {}", self.last_event);

        div()
            .v_flex()
            .size_full()
            .track_focus(&self.focus_handle)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(render_title_bar(
                focus,
                self.left_open,
                self.right_open,
                self.word_wrap,
                arunika_ui::i18n::current_locale(),
                TitleBarActions {
                    on_toggle_theme: |window: &mut Window, cx: &mut gpui_kit::App| {
                        toggle_theme_mode(window, cx)
                    },
                    on_open_settings: move |_: &mut Window, cx: &mut gpui_kit::App| {
                        view_settings.update(cx, |this, cx| {
                            this.route = AppRoute::Settings;
                            this.last_event = "Settings".to_string();
                            cx.notify();
                        });
                    },
                    on_find_in_session: move |_: &mut Window, cx: &mut gpui_kit::App| {
                        view_find.update(cx, |this, cx| {
                            this.last_event = "Find in Session".to_string();
                            cx.notify();
                        });
                    },
                    on_search_workspace: move |_: &mut Window, cx: &mut gpui_kit::App| {
                        view_search.update(cx, |this, cx| {
                            this.last_event = "Search Workspace".to_string();
                            cx.notify();
                        });
                    },
                    on_set_locale: move |code: &'static str, window: &mut Window, cx: &mut gpui_kit::App| {
                        arunika_ui::i18n::set_locale(code);
                        view_lang.update(cx, |this, cx| {
                            this.last_event = format!("locale:{code}");
                            cx.notify();
                        });
                        window.refresh();
                    },
                },
                window,
                cx,
            ))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(div().text_lg().font_semibold().child(format!("menu_lab · {route_label}")))
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .children(AppRoute::all().into_iter().map(|route| {
                                let label = route.label();
                                let id_key = route.id_key();
                                let active = route == self.route;
                                Button::new(format!("lab-route-{id_key}"))
                                    .label(label.clone())
                                    .when(active, |b| b.primary())
                                    .when(!active, |b| b.ghost())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.route = route;
                                        this.last_event = format!("route:{id_key}");
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_4()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(frames_text)
                            .child(event_text),
                    ),
            )
            .child(
                div()
                    .h(px(28.))
                    .px_3()
                    .h_flex()
                    .items_center()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("no-engine stub · fast bisect shell"),
            )
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(ArunikaAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);

            let options = WindowOptions {
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, |_, cx| cx.new(MenuLabView::new))
                .detach_and_log_err(cx);
            cx.activate(true);
        });
}
