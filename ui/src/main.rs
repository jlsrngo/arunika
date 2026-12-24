#![cfg_attr(not(test), windows_subsystem = "windows")]

use arunika_ui::assets::ArunikaAssets;
use arunika_ui::engine_bridge::EngineBridge;
use arunika_ui::shell::{WorkstationShell, register_shell_keybindings};
use arunika_ui::theme::apply_arunika_theme;
use gpui_kit::component::TitleBar;
use gpui_kit::{AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, px, size};

fn main() {
    let process_start = std::time::Instant::now();
    arunika_ui::engine_api::perf::install_panic_hook();
    arunika_ui::engine_api::perf::enable_perf_logging();
    let engine = arunika_ui::engine_api::perf::timed("ui.main.engine_shared", EngineBridge::shared);
    gpui_kit::application()
        .with_assets(ArunikaAssets)
        .run(move |cx| {
            arunika_ui::engine_api::perf::timed("ui.main.app_init", || {
                gpui_kit::init(cx);
                arunika_ui::i18n::init_locale();
                gpui_kit::base::set_popups_beyond_window(false, cx);
                apply_arunika_theme(cx);
                register_shell_keybindings(cx);
            });

            let engine_for_window = engine.clone();
            let initial_size = if let Some(display) = cx.primary_display() {
                let b = display.bounds().size;
                let dw = f32::from(b.width);
                let dh = f32::from(b.height);
                let w = (dw * 0.68).clamp(920.0_f32.min(dw), (dw - 96.0).max(640.0).min(1280.0));
                let h = (dh * 0.80).clamp(600.0_f32.min(dh), (dh - 96.0).max(480.0));
                size(px(w), px(h))
            } else {
                size(px(1080.), px(760.))
            };
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    initial_size,
                    cx,
                ))),
                ..TitleBar::window_options()
            };
            arunika_ui::engine_api::perf::timed("ui.main.open_window", || {
                gpui_kit::open_window(options, cx, move |window, cx| {
                    let shell = cx.new(|cx| {
                        WorkstationShell::new(engine_for_window.clone(), window, cx)
                    });
                    window.on_next_frame(move |_, _| {
                        arunika_ui::engine_api::perf::record_metric(
                            "ui.main.first_frame",
                            process_start.elapsed().as_secs_f64() * 1000.0,
                            None,
                        );
                    });
                    shell
                })
                .detach_and_log_err(cx);
            });
            cx.activate(true);
            arunika_ui::engine_api::perf::record_metric(
                "ui.main.startup_ready",
                process_start.elapsed().as_secs_f64() * 1000.0,
                None,
            );
        });
}
