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
}
