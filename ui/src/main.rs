#![cfg_attr(not(test), windows_subsystem = "windows")]

use arunika_ui::assets::ArunikaAssets;
use arunika_ui::engine_bridge::EngineBridge;
use arunika_ui::shell::{WorkstationShell, register_shell_keybindings};
use arunika_ui::theme::apply_arunika_theme;
use gpui_kit::component::TitleBar;
use gpui_kit::{AppContext as _, TaskExt as _, WindowOptions};

fn main() {
    arunika_engine::perf::install_panic_hook();
    arunika_engine::perf::enable_perf_logging();
    let engine = arunika_engine::perf::timed("ui.main.engine_shared", EngineBridge::shared);
    gpui_kit::application()
        .with_assets(ArunikaAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);

            let engine_for_window = engine.clone();
            let options = WindowOptions {
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| WorkstationShell::new(engine_for_window.clone(), window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
