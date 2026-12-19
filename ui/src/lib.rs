pub mod assets;
pub mod engine_bridge;
pub mod pages;
pub mod panels;
pub mod shell;
pub mod theme;
pub mod viewers;

#[cfg(test)]
mod tests {
    use crate::engine_bridge::EngineBridge;
    use crate::shell::activity_bar::SidebarView;
    use crate::shell::title_bar::AppRoute;
    use crate::shell::workspace_short_name;
    use crate::theme::{ARUNIKA_THEME_JSON, tabular_nums};
    use arunika_engine::api::CreateSessionOptions;
    use gpui_kit::component::{ThemeConfig, ThemeMode, ThemeSet};

    #[test]
    fn arunika_theme_parses_flat_with_all_declared_colors_mapped() {
        let set: ThemeSet = serde_json::from_str(ARUNIKA_THEME_JSON).expect("parse arunika.json");
        assert_eq!(set.themes.len(), 2);

        let raw: serde_json::Value = serde_json::from_str(ARUNIKA_THEME_JSON).unwrap();
        for theme in raw["themes"].as_array().unwrap() {
            let config: ThemeConfig = serde_json::from_value(theme.clone()).unwrap();
            assert_eq!(config.shadow, Some(false));
            let declared = theme["colors"].as_object().unwrap();
            let parsed = serde_json::to_value(&config.colors).unwrap();
            let parsed = parsed.as_object().unwrap();
            for key in declared.keys() {
                assert!(
                    parsed.get(key).is_some_and(|v| !v.is_null()),
                    "unmapped theme color key: {key}"
                );
            }
        }

        assert!(set.themes.iter().any(|t| t.mode == ThemeMode::Dark));
        assert!(set.themes.iter().any(|t| t.mode == ThemeMode::Light));
    }

    #[test]
    fn engine_bridge_in_memory_receives_events_without_http() {
        let bridge = EngineBridge::in_memory();
        let mut rx = bridge.subscribe_events();
        let created = bridge.engine().create_session(CreateSessionOptions {
            directory: Some("e:/ARUNAKI".to_string()),
            title: Some("UI Shell Session".to_string()),
            ..Default::default()
        });
        assert!(created["id"].as_str().is_some());

        let evt = rx.try_recv().expect("broadcast event received");
        assert_eq!(
            evt.pointer("/payload/type").and_then(|v| v.as_str()),
            Some("session.created")
        );
    }

    #[test]
    fn shell_route_sidebar_and_tabular_nums_stay_consistent() {
        assert_eq!(AppRoute::all().len(), 5);
        assert_eq!(SidebarView::all().len(), 4);
        assert_eq!(workspace_short_name("E:\\ARUNAKI").as_ref(), "ARUNAKI");
        let _ = tabular_nums();
    }

    #[gpui::test]
    fn headless_shell_top_menu_composer_and_route_interactions(cx: &mut gpui::TestAppContext) {
        use crate::shell::{WorkstationShell, register_shell_keybindings};
        use crate::theme::apply_arunika_theme;
        use gpui_kit::{AppContext as _, Focusable as _, Modifiers, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);
        });

        let mut shell_slot = None;
        let window = cx.add_window(|window, cx| {
            let shell = cx.new(|cx| WorkstationShell::new(bridge.clone(), window, cx));
            shell_slot = Some(shell.clone());
            gpui_kit::base::Root::new(shell, window, cx)
        });
        let shell = shell_slot.expect("shell created");

        let mut vcx = gpui::VisualTestContext::from_window(window.into(), cx);
        vcx.simulate_resize(size(px(1280.), px(800.)));
        vcx.update(|window, cx| window.draw(cx).clear(cx));

        for menu_id in ["menu-file", "menu-edit", "menu-view", "menu-apps", "menu-help"] {
            let bounds = vcx
                .debug_bounds(menu_id)
                .unwrap_or_else(|| panic!("{menu_id} bounds should exist"));
            assert!(
                bounds.size.width > px(10.) && bounds.size.height > px(10.),
                "{menu_id} bounds must be non-zero: {bounds:?}"
            );
            vcx.simulate_click(bounds.center(), Modifiers::default());
            vcx.update(|window, cx| window.draw(cx).clear(cx));
            let opened =
                vcx.update(|_, cx| gpui_kit::base::GlobalState::is_in_deferred_context(cx));
            assert!(opened, "clicking {menu_id} must open dropdown popover");

            vcx.simulate_keystrokes("escape");
            vcx.update(|window, cx| window.draw(cx).clear(cx));
            let closed =
                vcx.update(|_, cx| !gpui_kit::base::GlobalState::is_in_deferred_context(cx));
            assert!(closed, "pressing Escape must close {menu_id} popover");
        }

        let composer_bounds = vcx
            .debug_bounds("chat-composer-input")
            .expect("chat-composer-input bounds should exist");
        assert!(
            composer_bounds.size.width > px(40.) && composer_bounds.size.height > px(20.),
            "chat-composer-input bounds must be non-zero: {composer_bounds:?}"
        );
        vcx.simulate_click(composer_bounds.center(), Modifiers::default());
        vcx.update(|window, cx| window.draw(cx).clear(cx));

        let composer_focused = vcx.update(|window, cx| {
            let chat = shell.read(cx).chat_panel();
            let composer = chat.read(cx).composer_entity();
            composer.read(cx).focus_handle(cx).is_focused(window)
        });
        assert!(
            composer_focused,
            "clicking chat composer must focus TextareaState"
        );

        vcx.simulate_input("halo arunika");
        vcx.simulate_keystrokes("backspace");
        vcx.update(|window, cx| window.draw(cx).clear(cx));

        let typed_text = vcx.update(|_, cx| {
            let chat = shell.read(cx).chat_panel();
            let composer = chat.read(cx).composer_entity();
            composer.read(cx).value().to_string()
        });
        assert_eq!(
            typed_text, "halo arunik",
            "typing and backspace in focused chat composer must update TextareaState value"
        );

        for (nav_id, expected_route) in [
            ("nav-Tasks", AppRoute::Tasks),
            ("nav-Knowledge", AppRoute::Knowledge),
            ("nav-History", AppRoute::History),
            ("nav-Settings", AppRoute::Settings),
            ("nav-Workstation", AppRoute::Workstation),
        ] {
            let bounds = vcx
                .debug_bounds(nav_id)
                .unwrap_or_else(|| panic!("{nav_id} bounds should exist"));
            vcx.simulate_click(bounds.center(), Modifiers::default());
            vcx.update(|window, cx| window.draw(cx).clear(cx));
            let route = vcx.update(|_, cx| shell.read(cx).active_route());
            assert_eq!(route, expected_route, "clicking {nav_id} must switch route");
        }

        let composer_bounds_again = vcx
            .debug_bounds("chat-composer-input")
            .expect("chat-composer-input bounds after returning to Workstation");
        vcx.simulate_click(composer_bounds_again.center(), Modifiers::default());
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        vcx.simulate_input("a!");
        vcx.update(|window, cx| window.draw(cx).clear(cx));

        let typed_after_switch = vcx.update(|_, cx| {
            let chat = shell.read(cx).chat_panel();
            let composer = chat.read(cx).composer_entity();
            composer.read(cx).value().to_string()
        });
        assert_eq!(typed_after_switch, "halo arunika!");
    }
}
