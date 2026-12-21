use crate::assets::arunika_logo;
use crate::i18n::SUPPORTED_LOCALES;
use crate::shell::{
    CloseFolder, ExitWindow, NavigateHistory, NavigateKnowledge, NavigateSettings, NavigateTasks,
    NavigateWorkstation, NewSession, OpenAbout, OpenDeckFile, OpenFolder, OpenGridFile,
    OpenPdfFile, OpenQuickOpenFiles, OpenWordFile, SaveActiveTab, SetThemeDark, SetThemeLight,
    ToggleFullscreen, ToggleLeftPanel, ToggleRightPanel, ToggleWordWrap,
};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::base::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    App, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
    prelude::FluentBuilder as _, px,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppRoute {
    #[default]
    Workstation,
    Tasks,
    Knowledge,
    History,
    Settings,
}

impl AppRoute {
    pub fn id_key(&self) -> &'static str {
        match self {
            Self::Workstation => "Workstation",
            Self::Tasks => "Tasks",
            Self::Knowledge => "Knowledge",
            Self::History => "History",
            Self::Settings => "Settings",
        }
    }

    pub fn label(&self) -> SharedString {
        match self {
            Self::Workstation => rust_i18n::t!("shell.route.workstation").to_string().into(),
            Self::Tasks => rust_i18n::t!("shell.route.tasks").to_string().into(),
            Self::Knowledge => rust_i18n::t!("shell.route.knowledge").to_string().into(),
            Self::History => rust_i18n::t!("shell.route.history").to_string().into(),
            Self::Settings => rust_i18n::t!("shell.route.settings").to_string().into(),
        }
    }

    pub fn icon(&self) -> AssetIcon {
        match self {
            Self::Workstation => AssetIcon::MessageSquare,
            Self::Tasks => AssetIcon::Kanban,
            Self::Knowledge => AssetIcon::BookOpen,
            Self::History => AssetIcon::Clock,
            Self::Settings => AssetIcon::Settings,
        }
    }

    pub fn all() -> [Self; 5] {
        [
            Self::Workstation,
            Self::Tasks,
            Self::Knowledge,
            Self::History,
            Self::Settings,
        ]
    }
}

pub struct TitleBarActions<T, S, Fs, Sw, L> {
    pub on_toggle_theme: T,
    pub on_open_settings: S,
    pub on_find_in_session: Fs,
    pub on_search_workspace: Sw,
    pub on_set_locale: L,
}

pub fn render_title_bar<T, S, Fs, Sw, L>(
    action_focus: FocusHandle,
    left_open: bool,
    right_open: bool,
    word_wrap: bool,
    active_locale: &'static str,
    actions: TitleBarActions<T, S, Fs, Sw, L>,
    window: &Window,
    cx: &App,
) -> impl IntoElement
where
    T: Fn(&mut Window, &mut App) + 'static,
    S: Fn(&mut Window, &mut App) + Clone + 'static,
    Fs: Fn(&mut Window, &mut App) + Clone + 'static,
    Sw: Fn(&mut Window, &mut App) + Clone + 'static,
    L: Fn(&'static str, &mut Window, &mut App) + Clone + 'static,
{
    let is_dark = cx.theme().mode.is_dark();
    let theme_icon = if is_dark {
        IconName::Sun
    } else {
        IconName::Moon
    };
    let is_fullscreen = window.is_fullscreen();
    let max_icon = if is_fullscreen || window.is_maximized() {
        IconName::WindowRestore
    } else {
        IconName::WindowMaximize
    };
    let file_focus = action_focus.clone();
    let view_focus = action_focus.clone();
    let apps_focus = action_focus.clone();
    let help_focus = action_focus;
    let on_settings_menu = actions.on_open_settings.clone();
    let on_settings_btn = actions.on_open_settings;
    let on_find_session = actions.on_find_in_session;
    let on_search_ws = actions.on_search_workspace;
    let on_set_locale = actions.on_set_locale;

    let lbl_file: SharedString = rust_i18n::t!("shell.menu.file").to_string().into();
    let lbl_edit: SharedString = rust_i18n::t!("shell.menu.edit").to_string().into();
    let lbl_view: SharedString = rust_i18n::t!("shell.menu.view").to_string().into();
    let lbl_apps: SharedString = rust_i18n::t!("shell.menu.apps").to_string().into();
    let lbl_help: SharedString = rust_i18n::t!("shell.menu.help").to_string().into();
    let tip_theme: SharedString = rust_i18n::t!("shell.title_bar.toggle_theme_tooltip").to_string().into();
    let tip_settings: SharedString = rust_i18n::t!("shell.title_bar.settings_tooltip").to_string().into();

    div()
        .id("arunika-title-bar")
        .h_flex()
        .w_full()
        .h(px(40.))
        .pl_3()
        .flex_shrink_0()
        .items_center()
        .bg(cx.theme().title_bar)
        .border_b_1()
        .border_color(cx.theme().title_bar_border)
        .child(
            div()
                .h_flex()
                .flex_shrink_0()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(arunika_logo(px(16.)).text_color(cx.theme().foreground))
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
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            Button::new("menu-file")
                                .debug_selector(|| "menu-file".into())
                                .label(lbl_file)
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(file_focus.clone())
                                        .menu_with_icon(rust_i18n::t!("shell.file.new_session").to_string(), AssetIcon::MessageSquarePlus, Box::new(NewSession))
                                        .menu_with_icon(rust_i18n::t!("shell.file.open_folder").to_string(), IconName::FolderOpen, Box::new(OpenFolder))
                                        .menu_with_icon(rust_i18n::t!("shell.file.quick_open").to_string(), AssetIcon::FileSearch, Box::new(OpenQuickOpenFiles))
                                        .menu_with_icon(rust_i18n::t!("shell.file.save_document").to_string(), AssetIcon::Save, Box::new(SaveActiveTab))
                                        .separator()
                                        .menu_with_icon(rust_i18n::t!("shell.file.close_folder").to_string(), AssetIcon::FolderX, Box::new(CloseFolder))
                                        .separator()
                                        .menu_with_icon(rust_i18n::t!("shell.file.preferences").to_string(), IconName::Settings, Box::new(NavigateSettings))
                                        .menu_with_icon(rust_i18n::t!("shell.file.exit_window").to_string(), AssetIcon::LogOut, Box::new(ExitWindow))
                                })
                                .on_open_change(|open, _, _| {
                                    let tag = if *open { "menu=File,open=true" } else { "menu=File,open=false" };
                                    crate::engine_api::perf::record_metric(
                                        "ui.titlebar.menu_open_change",
                                        0.0,
                                        Some(tag),
                                    );
                                }),
                        )
                        .child(
                            Button::new("menu-edit")
                                .debug_selector(|| "menu-edit".into())
                                .label(lbl_edit)
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    let on_find = on_find_session.clone();
                                    let on_search = on_search_ws.clone();
                                    let on_pref = on_settings_menu.clone();
                                    menu.menu_with_icon(rust_i18n::t!("shell.edit.undo").to_string(), IconName::Undo, Box::new(Undo))
                                        .menu_with_icon(rust_i18n::t!("shell.edit.redo").to_string(), IconName::Redo, Box::new(Redo))
                                        .separator()
                                        .menu_with_icon(rust_i18n::t!("shell.edit.cut").to_string(), AssetIcon::Scissors, Box::new(Cut))
                                        .menu_with_icon(rust_i18n::t!("shell.edit.copy").to_string(), IconName::Copy, Box::new(Copy))
                                        .menu_with_icon(rust_i18n::t!("shell.edit.paste").to_string(), AssetIcon::ClipboardPaste, Box::new(Paste))
                                        .menu_with_icon(rust_i18n::t!("shell.edit.select_all").to_string(), AssetIcon::CheckCheck, Box::new(SelectAll))
                                        .separator()
                                        .item(
                                            PopupMenuItem::new(rust_i18n::t!("shell.edit.find_in_session").to_string())
                                                .icon(Icon::new(IconName::Search))
                                                .on_click(move |_, window, cx| on_find(window, cx)),
                                        )
                                        .item(
                                            PopupMenuItem::new(rust_i18n::t!("shell.edit.search_in_workspace").to_string())
                                                .icon(Icon::new(AssetIcon::FolderSearch))
                                                .on_click(move |_, window, cx| on_search(window, cx)),
                                        )
                                        .separator()
                                        .item(
                                            PopupMenuItem::new(rust_i18n::t!("shell.edit.preferences").to_string())
                                                .icon(Icon::new(IconName::Settings))
                                                .on_click(move |_, window, cx| on_pref(window, cx)),
                                        )
                                })
                                .on_open_change(|open, _, _| {
                                    let tag = if *open { "menu=Edit,open=true" } else { "menu=Edit,open=false" };
                                    crate::engine_api::perf::record_metric(
                                        "ui.titlebar.menu_open_change",
                                        0.0,
                                        Some(tag),
                                    );
                                }),
                        )
                        .child(
                            Button::new("menu-view")
                                .debug_selector(|| "menu-view".into())
                                .label(lbl_view)
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, window, cx| {
                                    let on_lang = on_set_locale.clone();
                                    menu.action_context(view_focus.clone())
                                        .menu_with_check(rust_i18n::t!("shell.view.explorer_panel").to_string(), left_open, Box::new(ToggleLeftPanel))
                                        .menu_with_check(rust_i18n::t!("shell.view.chat_panel").to_string(), right_open, Box::new(ToggleRightPanel))
                                        .menu_with_check(rust_i18n::t!("shell.view.wrap_text").to_string(), word_wrap, Box::new(ToggleWordWrap))
                                        .separator()
                                        .label(rust_i18n::t!("shell.view.theme").to_string())
                                        .menu_with_check(rust_i18n::t!("shell.view.light").to_string(), !is_dark, Box::new(SetThemeLight))
                                        .menu_with_check(rust_i18n::t!("shell.view.dark").to_string(), is_dark, Box::new(SetThemeDark))
                                        .separator()
                                        .submenu_with_icon(
                                            Some(Icon::new(AssetIcon::Globe)),
                                            rust_i18n::t!("shell.view.language").to_string(),
                                            window,
                                            cx,
                                            move |sub, _, _| {
                                                let mut next = sub;
                                                for (code, display) in SUPPORTED_LOCALES {
                                                    let code_val = *code;
                                                    let cb = on_lang.clone();
                                                    next = next.item(
                                                        PopupMenuItem::new(*display)
                                                            .checked(active_locale == code_val)
                                                            .on_click(move |_, window, cx| {
                                                                cb(code_val, window, cx);
                                                            }),
                                                    );
                                                }
                                                next
                                            },
                                        )
                                        .separator()
                                        .menu_with_icon(rust_i18n::t!("shell.view.toggle_fullscreen").to_string(), AssetIcon::Maximize2, Box::new(ToggleFullscreen))
                                })
                                .on_open_change(|open, _, _| {
                                    let tag = if *open { "menu=View,open=true" } else { "menu=View,open=false" };
                                    crate::engine_api::perf::record_metric(
                                        "ui.titlebar.menu_open_change",
                                        0.0,
                                        Some(tag),
                                    );
                                }),
                        )
                        .child(
                            Button::new("menu-apps")
                                .debug_selector(|| "menu-apps".into())
                                .label(lbl_apps)
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(apps_focus.clone())
                                        .menu_with_icon(rust_i18n::t!("shell.apps.grid").to_string(), AssetIcon::Table2, Box::new(OpenGridFile))
                                        .menu_with_icon(rust_i18n::t!("shell.apps.word").to_string(), IconName::FileText, Box::new(OpenWordFile))
                                        .menu_with_icon(rust_i18n::t!("shell.apps.pdf").to_string(), AssetIcon::FileType, Box::new(OpenPdfFile))
                                        .menu_with_icon(rust_i18n::t!("shell.apps.deck").to_string(), AssetIcon::Presentation, Box::new(OpenDeckFile))
                                        .separator()
                                        .menu_with_icon(AppRoute::Workstation.label(), AppRoute::Workstation.icon(), Box::new(NavigateWorkstation))
                                        .menu_with_icon(AppRoute::Tasks.label(), AppRoute::Tasks.icon(), Box::new(NavigateTasks))
                                        .menu_with_icon(AppRoute::Knowledge.label(), AppRoute::Knowledge.icon(), Box::new(NavigateKnowledge))
                                        .menu_with_icon(AppRoute::History.label(), AppRoute::History.icon(), Box::new(NavigateHistory))
                                })
                                .on_open_change(|open, _, _| {
                                    let tag = if *open { "menu=Apps,open=true" } else { "menu=Apps,open=false" };
                                    crate::engine_api::perf::record_metric(
                                        "ui.titlebar.menu_open_change",
                                        0.0,
                                        Some(tag),
                                    );
                                }),
                        )
                        .child(
                            Button::new("menu-help")
                                .debug_selector(|| "menu-help".into())
                                .label(lbl_help)
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(help_focus.clone())
                                        .menu_with_icon(rust_i18n::t!("shell.help.knowledge_rules").to_string(), AssetIcon::BookOpenCheck, Box::new(NavigateKnowledge))
                                        .separator()
                                        .link_with_icon(rust_i18n::t!("shell.help.documentation").to_string(), AssetIcon::FileCode, "https://github.com/jlsrngo/arunika#readme")
                                        .link_with_icon(rust_i18n::t!("shell.help.github_repo").to_string(), IconName::Github, "https://github.com/jlsrngo/arunika")
                                        .link_with_icon(rust_i18n::t!("shell.help.report_issue").to_string(), IconName::TriangleAlert, "https://github.com/jlsrngo/arunika/issues")
                                        .separator()
                                        .menu_with_icon(rust_i18n::t!("shell.help.settings").to_string(), IconName::Settings, Box::new(NavigateSettings))
                                        .menu_with_icon(rust_i18n::t!("shell.help.about").to_string(), IconName::Info, Box::new(OpenAbout))
                                })
                                .on_open_change(|open, _, _| {
                                    let tag = if *open { "menu=Help,open=true" } else { "menu=Help,open=false" };
                                    crate::engine_api::perf::record_metric(
                                        "ui.titlebar.menu_open_change",
                                        0.0,
                                        Some(tag),
                                    );
                                }),
                        ),
                ),
        )
        .child(
            div()
                .id("title-drag-region")
                .flex_1()
                .h_full()
                .min_w(px(24.))
                .when(!is_fullscreen, |d| {
                    d.window_control_area(WindowControlArea::Drag)
                }),
        )
        .child(
            div()
                .h_flex()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .pr_2()
                .child(
                    Button::new("title-toggle-theme")
                        .icon(theme_icon)
                        .secondary()
                        .w(px(28.))
                        .h(px(28.))
                        .rounded(ButtonRounded::Size(px(999.)))
                        .tooltip(tip_theme)
                        .on_click(move |_, window, cx| (actions.on_toggle_theme)(window, cx)),
                )
                .child(
                    Button::new("title-profile")
                        .icon(IconName::CircleUser)
                        .secondary()
                        .w(px(28.))
                        .h(px(28.))
                        .rounded(ButtonRounded::Size(px(999.)))
                        .tooltip(tip_settings)
                        .on_click(move |_, window, cx| on_settings_btn(window, cx)),
                )
                .child(
                    div()
                        .w(px(1.))
                        .h(px(16.))
                        .ml_1()
                        .bg(cx.theme().border),
                ),
        )
        .child(
            div()
                .h_flex()
                .flex_shrink_0()
                .h_full()
                .items_center()
                .child(
                    div()
                        .id("win-ctrl-min")
                        .w(px(40.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(cx.theme().secondary_foreground)
                        .hover(|s| s.bg(cx.theme().secondary_hover).text_color(cx.theme().foreground))
                        .active(|s| s.bg(cx.theme().secondary_active))
                        .when(!is_fullscreen, |d| {
                            d.window_control_area(WindowControlArea::Min)
                        })
                        .on_click(|_, window, _| {
                            if window.is_fullscreen() {
                                window.toggle_fullscreen();
                            }
                            window.minimize_window();
                        })
                        .child(Icon::new(IconName::WindowMinimize).small()),
                )
                .child(
                    div()
                        .id("win-ctrl-max")
                        .w(px(40.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(cx.theme().secondary_foreground)
                        .hover(|s| s.bg(cx.theme().secondary_hover).text_color(cx.theme().foreground))
                        .active(|s| s.bg(cx.theme().secondary_active))
                        .when(!is_fullscreen, |d| {
                            d.window_control_area(WindowControlArea::Max)
                        })
                        .on_click(|_, window, _| {
                            if window.is_fullscreen() {
                                window.toggle_fullscreen();
                            } else {
                                window.zoom_window();
                            }
                        })
                        .child(Icon::new(max_icon).small()),
                )
                .child(
                    div()
                        .id("win-ctrl-close")
                        .w(px(40.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(cx.theme().secondary_foreground)
                        .hover(|s| s.bg(cx.theme().danger).text_color(cx.theme().danger_foreground))
                        .active(|s| s.bg(cx.theme().danger_active).text_color(cx.theme().danger_foreground))
                        .when(!is_fullscreen, |d| {
                            d.window_control_area(WindowControlArea::Close)
                        })
                        .on_click(|_, window, _| {
                            window.remove_window();
                        })
                        .child(Icon::new(IconName::WindowClose).small()),
                ),
        )
}
