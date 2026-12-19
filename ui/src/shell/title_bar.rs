use crate::assets::arunika_logo;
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
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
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
    pub fn label(&self) -> &'static str {
        match self {
            Self::Workstation => "Workstation",
            Self::Tasks => "Tasks",
            Self::Knowledge => "Knowledge",
            Self::History => "History",
            Self::Settings => "Settings",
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

pub struct TitleBarActions<T, S, Fs, Sw> {
    pub on_toggle_theme: T,
    pub on_open_settings: S,
    pub on_find_in_session: Fs,
    pub on_search_workspace: Sw,
}

pub fn render_title_bar<T, S, Fs, Sw>(
    action_focus: FocusHandle,
    left_open: bool,
    right_open: bool,
    word_wrap: bool,
    actions: TitleBarActions<T, S, Fs, Sw>,
    window: &Window,
    cx: &App,
) -> impl IntoElement
where
    T: Fn(&mut Window, &mut App) + 'static,
    S: Fn(&mut Window, &mut App) + Clone + 'static,
    Fs: Fn(&mut Window, &mut App) + Clone + 'static,
    Sw: Fn(&mut Window, &mut App) + Clone + 'static,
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
    let left_toggle_focus = action_focus.clone();
    let right_toggle_focus = action_focus.clone();
    let help_focus = action_focus;
    let on_settings_menu = actions.on_open_settings.clone();
    let on_settings_btn = actions.on_open_settings;
    let on_find_session = actions.on_find_in_session;
    let on_search_ws = actions.on_search_workspace;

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
                                .label("File")
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(file_focus.clone())
                                        .menu_with_icon("New Session", AssetIcon::MessageSquarePlus, Box::new(NewSession))
                                        .menu_with_icon("Open Folder...", IconName::FolderOpen, Box::new(OpenFolder))
                                        .menu_with_icon("Quick Open File...", AssetIcon::FileSearch, Box::new(OpenQuickOpenFiles))
                                        .menu_with_icon("Save Document", AssetIcon::Save, Box::new(SaveActiveTab))
                                        .separator()
                                        .menu_with_icon("Close Folder", AssetIcon::FolderX, Box::new(CloseFolder))
                                        .separator()
                                        .menu_with_icon("Preferences / Settings", IconName::Settings, Box::new(NavigateSettings))
                                        .menu_with_icon("Exit Window", AssetIcon::LogOut, Box::new(ExitWindow))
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
                                .label("Edit")
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    let on_find = on_find_session.clone();
                                    let on_search = on_search_ws.clone();
                                    let on_pref = on_settings_menu.clone();
                                    menu.menu_with_icon("Undo", IconName::Undo, Box::new(Undo))
                                        .menu_with_icon("Redo", IconName::Redo, Box::new(Redo))
                                        .separator()
                                        .menu_with_icon("Cut", AssetIcon::Scissors, Box::new(Cut))
                                        .menu_with_icon("Copy", IconName::Copy, Box::new(Copy))
                                        .menu_with_icon("Paste", AssetIcon::ClipboardPaste, Box::new(Paste))
                                        .menu_with_icon("Select All", AssetIcon::CheckCheck, Box::new(SelectAll))
                                        .separator()
                                        .item(
                                            PopupMenuItem::new("Find in Session...")
                                                .icon(Icon::new(IconName::Search))
                                                .on_click(move |_, window, cx| on_find(window, cx)),
                                        )
                                        .item(
                                            PopupMenuItem::new("Search in Workspace...")
                                                .icon(Icon::new(AssetIcon::FolderSearch))
                                                .on_click(move |_, window, cx| on_search(window, cx)),
                                        )
                                        .separator()
                                        .item(
                                            PopupMenuItem::new("Preferences / Settings")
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
                                .label("View")
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(view_focus.clone())
                                        .menu_with_check("Explorer Panel", left_open, Box::new(ToggleLeftPanel))
                                        .menu_with_check("Chat Panel", right_open, Box::new(ToggleRightPanel))
                                        .menu_with_check("Wrap Text", word_wrap, Box::new(ToggleWordWrap))
                                        .separator()
                                        .label("Theme")
                                        .menu_with_check("Light", !is_dark, Box::new(SetThemeLight))
                                        .menu_with_check("Dark", is_dark, Box::new(SetThemeDark))
                                        .separator()
                                        .menu_with_icon("Toggle Fullscreen", AssetIcon::Maximize2, Box::new(ToggleFullscreen))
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
                                .label("Apps")
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(apps_focus.clone())
                                        .menu_with_icon("GridCraft  (.xlsx / .csv)", AssetIcon::Table2, Box::new(OpenGridFile))
                                        .menu_with_icon("WordCraft  (.docx / .md)", IconName::FileText, Box::new(OpenWordFile))
                                        .menu_with_icon("PdfCraft  (.pdf)", AssetIcon::FileType, Box::new(OpenPdfFile))
                                        .menu_with_icon("DeckCraft  (.pptx)", AssetIcon::Presentation, Box::new(OpenDeckFile))
                                        .separator()
                                        .menu_with_icon("Workstation", AppRoute::Workstation.icon(), Box::new(NavigateWorkstation))
                                        .menu_with_icon("Tasks", AppRoute::Tasks.icon(), Box::new(NavigateTasks))
                                        .menu_with_icon("Knowledge", AppRoute::Knowledge.icon(), Box::new(NavigateKnowledge))
                                        .menu_with_icon("History", AppRoute::History.icon(), Box::new(NavigateHistory))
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
                                .label("Help")
                                .ghost()
                                .small()
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(help_focus.clone())
                                        .menu_with_icon("Knowledge & Rules", AssetIcon::BookOpenCheck, Box::new(NavigateKnowledge))
                                        .separator()
                                        .link_with_icon("Documentation", AssetIcon::FileCode, "https://github.com/jlsrngo/arunika#readme")
                                        .link_with_icon("GitHub Repository", IconName::Github, "https://github.com/jlsrngo/arunika")
                                        .link_with_icon("Report an Issue", IconName::TriangleAlert, "https://github.com/jlsrngo/arunika/issues")
                                        .separator()
                                        .menu_with_icon("Settings", IconName::Settings, Box::new(NavigateSettings))
                                        .menu_with_icon("About Arunika", IconName::Info, Box::new(OpenAbout))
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
                    Button::new("title-toggle-left")
                        .debug_selector(|| "title-toggle-left".into())
                        .icon(if left_open {
                            IconName::PanelLeftClose
                        } else {
                            IconName::PanelLeftOpen
                        })
                        .ghost()
                        .w(px(28.))
                        .h(px(28.))
                        .tooltip("Toggle Left Panel (Ctrl+B)")
                        .on_click(move |_, window, cx| {
                            left_toggle_focus.dispatch_action(&ToggleLeftPanel, window, cx);
                        }),
                )
                .child(
                    Button::new("title-toggle-right")
                        .debug_selector(|| "title-toggle-right".into())
                        .icon(if right_open {
                            IconName::PanelRightClose
                        } else {
                            IconName::PanelRightOpen
                        })
                        .ghost()
                        .w(px(28.))
                        .h(px(28.))
                        .tooltip("Toggle Right Panel (Ctrl+J)")
                        .on_click(move |_, window, cx| {
                            right_toggle_focus.dispatch_action(&ToggleRightPanel, window, cx);
                        }),
                )
                .child(
                    div()
                        .w(px(1.))
                        .h(px(16.))
                        .bg(cx.theme().border),
                )
                .child(
                    Button::new("title-toggle-theme")
                        .icon(theme_icon)
                        .secondary()
                        .w(px(28.))
                        .h(px(28.))
                        .rounded(ButtonRounded::Size(px(999.)))
                        .tooltip("Toggle Theme (Ctrl+Shift+L)")
                        .on_click(move |_, window, cx| (actions.on_toggle_theme)(window, cx)),
                )
                .child(
                    Button::new("title-profile")
                        .icon(IconName::CircleUser)
                        .secondary()
                        .w(px(28.))
                        .h(px(28.))
                        .rounded(ButtonRounded::Size(px(999.)))
                        .tooltip("Settings")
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
