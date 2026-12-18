#![cfg_attr(not(test), windows_subsystem = "windows")]

use gpui_kit::component::label::Label;
use gpui_kit::component::*;
use gpui_kit::*;

const ARUNIKA_THEME: &str = include_str!("../themes/arunika.json");

struct Workstation;

impl Render for Workstation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(Label::new("Arunika"))
    }
}

fn apply_arunika_theme(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    registry
        .load_themes_from_str(ARUNIKA_THEME)
        .expect("valid arunika theme");
    let light = registry
        .themes()
        .get("Arunika Light")
        .cloned()
        .expect("Arunika Light theme");
    let dark = registry
        .themes()
        .get("Arunika Dark")
        .cloned()
        .expect("Arunika Dark theme");
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark.clone();
        theme.apply_config(&dark);
    });
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            apply_arunika_theme(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Workstation))
                .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::ARUNIKA_THEME;
    use gpui_kit::component::{ThemeConfig, ThemeMode, ThemeSet};

    #[test]
    fn arunika_theme_parses_flat_with_all_declared_colors_mapped() {
        let set: ThemeSet = serde_json::from_str(ARUNIKA_THEME).expect("parse arunika.json");
        assert_eq!(set.themes.len(), 2);

        let raw: serde_json::Value = serde_json::from_str(ARUNIKA_THEME).unwrap();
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
}
