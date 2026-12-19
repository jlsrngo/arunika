use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, FontFeatureTag, FontFeatures, Window};

pub const ARUNIKA_THEME_JSON: &str = include_str!("../themes/arunika.json");

pub fn apply_arunika_theme(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    registry
        .load_themes_from_str(ARUNIKA_THEME_JSON)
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

pub fn set_theme_mode(mode: ThemeMode, window: &mut Window, cx: &mut App) {
    Theme::change(mode, Some(window), cx);
}

pub fn toggle_theme_mode(window: &mut Window, cx: &mut App) {
    let next_mode = if Theme::global(cx).mode.is_dark() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    set_theme_mode(next_mode, window, cx);
}

pub fn tabular_nums() -> FontFeatures {
    FontFeatures::new([(FontFeatureTag::expect_valid(*b"tnum"), 1)])
}
