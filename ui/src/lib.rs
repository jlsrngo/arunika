rust_i18n::i18n!("locales", fallback = "en");

pub mod assets;
pub mod components;
#[cfg(all(feature = "engine", not(feature = "no-engine")))]
pub use arunika_engine as engine_api;
#[cfg(any(not(feature = "engine"), feature = "no-engine"))]
pub mod engine_stub;
#[cfg(any(not(feature = "engine"), feature = "no-engine"))]
pub use engine_stub as engine_api;
pub mod engine_bridge;
pub mod i18n;
pub mod pages;
pub mod panels;
pub mod shell;
pub mod theme;
pub mod ui_state;
pub mod viewers;

#[cfg(test)]
mod tests {
    use crate::engine_bridge::EngineBridge;
    use crate::shell::activity_bar::SidebarView;
    use crate::shell::title_bar::AppRoute;
    use crate::shell::workspace_short_name;
    use crate::theme::{ARUNIKA_THEME_JSON, tabular_nums};
    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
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
        assert!(!ARUNIKA_THEME_JSON.to_ascii_lowercase().contains("#cf6613"));
    }

    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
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
        assert_eq!(SidebarView::all().len(), 3);
        assert_eq!(workspace_short_name("E:\\ARUNAKI").as_ref(), "ARUNAKI");
        assert_eq!(workspace_short_name("E:\\ARUNAKI\\").as_ref(), "ARUNAKI");
        assert_eq!(workspace_short_name("/home/user/arunika").as_ref(), "arunika");
        assert_eq!(workspace_short_name("/").as_ref(), "/");
        let _ = tabular_nums();
    }

    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
    #[gpui_kit::test]
    async fn headless_shell_top_menu_composer_and_route_interactions(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use crate::shell::{WorkstationShell, register_shell_keybindings};
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::{TestAppContextExt, TestWindowExt};
        use gpui_kit::{AppContext as _, Bounds, Focusable as _, WindowBounds, WindowOptions, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);
        });

        let (handle, shell) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1280.), px(800.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| WorkstationShell::new(bridge.clone(), window, cx))
                    },
                )
            })
            .await
            .expect("open headless window");

        for menu_id in ["menu-file", "menu-edit", "menu-view", "menu-apps", "menu-help"] {
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                window.click(menu_id, cx);
                assert!(
                    window.try_find("popup-menu").is_some(),
                    "clicking {menu_id} must open dropdown popover"
                );
                window.press("escape", cx);
            })
            .unwrap();
            cx.wait_for(
                handle.into(),
                std::time::Duration::from_secs(1),
                |window, _| window.try_find("popup-menu").is_none(),
            )
            .await;
        }

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.within("right-chat-panel").click("input-state", cx);
            window.render_frame(cx);
            let composer_focused = {
                let chat = shell.read(cx).chat_panel();
                let composer = chat.read(cx).composer_entity();
                composer.read(cx).focus_handle(cx).is_focused(window)
            };
            assert!(
                composer_focused,
                "clicking chat composer must focus TextareaState"
            );
            window.input("halo arunika", cx);
            window.press("backspace", cx);
            window.render_frame(cx);
            let typed_text = {
                let chat = shell.read(cx).chat_panel();
                let composer = chat.read(cx).composer_entity();
                composer.read(cx).value().to_string()
            };
            assert_eq!(
                typed_text, "halo arunik",
                "typing and backspace in focused chat composer must update TextareaState value"
            );
        })
        .unwrap();

        for (nav_id, expected_route) in [
            ("nav-Tasks", AppRoute::Tasks),
            ("nav-Knowledge", AppRoute::Knowledge),
            ("nav-History", AppRoute::History),
            ("nav-Settings", AppRoute::Settings),
            ("nav-Workstation", AppRoute::Workstation),
        ] {
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                window.click(nav_id, cx);
                window.render_frame(cx);
                assert_eq!(
                    shell.read(cx).active_route(),
                    expected_route,
                    "clicking {nav_id} must switch route"
                );
            })
            .unwrap();
        }

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.within("right-chat-panel").click("input-state", cx);
            window.render_frame(cx);
            window.input("a!", cx);
            window.render_frame(cx);
            let typed_after_switch = {
                let chat = shell.read(cx).chat_panel();
                let composer = chat.read(cx).composer_entity();
                composer.read(cx).value().to_string()
            };
            assert_eq!(typed_after_switch, "halo arunika!");
        })
        .unwrap();
    }

    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
    #[gpui_kit::test]
    async fn headless_20x_menu_clicks_stay_under_50ms_during_large_workspace_and_save_store(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use crate::shell::{WorkstationShell, register_shell_keybindings};
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::{TestAppContextExt, TestWindowExt};
        use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};
        use serde_json::json;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        cx.executor().allow_parking();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_ws = std::env::temp_dir().join(format!("arunika_ui_stress_ws_{}", stamp));
        let _ = std::fs::create_dir_all(temp_ws.join("src"));
        let _ = std::fs::create_dir_all(temp_ws.join("target").join("debug").join("deps"));
        let _ = std::fs::write(temp_ws.join(".gitignore"), "ignored_dir/\n*.log\n");
        let _ = std::fs::create_dir_all(temp_ws.join("ignored_dir"));
        for i in 0..300usize {
            let _ = std::fs::write(
                temp_ws.join("src").join(format!("doc_{:03}.md", i)),
                format!("# Document {}\nContent line for stress workspace.", i),
            );
            let _ = std::fs::write(
                temp_ws
                    .join("target")
                    .join("debug")
                    .join("deps")
                    .join(format!("artifact_{:03}.rlib", i)),
                vec![0u8; 2048],
            );
        }
        let _ = std::fs::write(temp_ws.join("ignored_dir").join("skip.txt"), "skip");

        let store_path = temp_ws.join("sessions-store-200.json");
        let file_store = Arc::new(
            arunika_engine::session::session::EngineSessionState::with_store_file(store_path),
        );
        let payload = "y".repeat(350);
        file_store.with_store(|s| {
            for i in 0..220usize {
                let sid = format!("ses_stress_{:04}", i);
                s.sessions.insert(
                    sid.clone(),
                    json!({ "id": sid, "title": format!("Stress {}", i) }),
                );
                let mut msgs = Vec::with_capacity(6);
                for m in 0..6usize {
                    msgs.push(json!({
                        "info": { "id": format!("m_{}_{}", i, m), "role": "assistant" },
                        "parts": [{ "type": "text", "text": payload }]
                    }));
                }
                s.messages.insert(sid, msgs);
            }
        });

        let stop_saver = Arc::new(AtomicBool::new(false));
        let saver_store = file_store.clone();
        let saver_stop = stop_saver.clone();
        let saver_thread = std::thread::spawn(move || {
            let mut n = 0usize;
            while !saver_stop.load(Ordering::Relaxed) {
                saver_store.with_store(|s| {
                    s.sessions.insert(
                        "ses_stress_0000".to_string(),
                        json!({ "id": "ses_stress_0000", "title": format!("Tick {}", n) }),
                    );
                    saver_store.save_store(s);
                });
                n += 1;
            }
        });

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);
        });

        let (handle, shell) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1280.), px(800.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| WorkstationShell::new(bridge.clone(), window, cx))
                    },
                )
            })
            .await
            .expect("open headless window");

        let ws_str = temp_ws.to_string_lossy().to_string();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let explorer = shell.read(cx).explorer_panel();
            explorer.update(cx, |exp, cx| exp.set_workspace(Some(ws_str.clone()), cx));
            window.render_frame(cx);
        })
        .unwrap();

        let menus = ["menu-file", "menu-edit", "menu-view", "menu-apps", "menu-help"];
        let mut handler_durations_ms = Vec::with_capacity(20);
        let mut draw_durations_ms = Vec::with_capacity(20);
        for i in 0..20usize {
            let menu_id = menus[i % menus.len()];
            let (handler_ms, draw_ms) = cx
                .update_window(handle.into(), |_, window, cx| {
                    let pos = window.find(menu_id).bounds().center();
                    let td = std::time::Instant::now();
                    let _ = window.dispatch_event(
                        gpui_kit::PlatformInput::MouseDown(gpui_kit::MouseDownEvent {
                            button: gpui_kit::MouseButton::Left,
                            position: pos,
                            modifiers: gpui_kit::Modifiers::default(),
                            click_count: 1,
                            first_mouse: false,
                        }),
                        cx,
                    );
                    let _ = window.dispatch_event(
                        gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                            button: gpui_kit::MouseButton::Left,
                            position: pos,
                            modifiers: gpui_kit::Modifiers::default(),
                            click_count: 1,
                        }),
                        cx,
                    );
                    let hm = td.elapsed().as_secs_f64() * 1000.0;
                    let tf = std::time::Instant::now();
                    window.render_frame(cx);
                    let dm = tf.elapsed().as_secs_f64() * 1000.0;
                    assert!(
                        window.try_find("popup-menu").is_some(),
                        "click #{i} ({menu_id}) failed to open popover"
                    );
                    window.press("escape", cx);
                    (hm, dm)
                })
                .unwrap();
            handler_durations_ms.push(handler_ms);
            draw_durations_ms.push(draw_ms);
            assert!(
                handler_ms < 50.0,
                "click #{i} ({menu_id}) blocked main thread for {handler_ms:.2}ms (> 50ms)"
            );
            cx.wait_for(
                handle.into(),
                std::time::Duration::from_secs(1),
                |window, _| window.try_find("popup-menu").is_none(),
            )
            .await;
        }

        stop_saver.store(true, Ordering::Relaxed);
        let _ = saver_thread.join();

        handler_durations_ms.sort_by(|a, b| a.total_cmp(b));
        draw_durations_ms.sort_by(|a, b| a.total_cmp(b));
        let hp50 = handler_durations_ms[handler_durations_ms.len() / 2];
        let hp95 = handler_durations_ms[((handler_durations_ms.len() - 1) as f64 * 0.95) as usize];
        let hmax = *handler_durations_ms.last().unwrap();
        let dp50 = draw_durations_ms[draw_durations_ms.len() / 2];
        let dp95 = draw_durations_ms[((draw_durations_ms.len() - 1) as f64 * 0.95) as usize];
        let dmax = *draw_durations_ms.last().unwrap();
        println!(
            "STRESS_20X_CLICKS n=20 handler_p50={:.2}ms handler_p95={:.2}ms handler_max={:.2}ms draw_p50={:.2}ms draw_p95={:.2}ms draw_max={:.2}ms",
            hp50, hp95, hmax, dp50, dp95, dmax
        );

        let _ = std::fs::remove_dir_all(&temp_ws);
    }

    #[cfg(all(feature = "engine", not(feature = "no-engine")))]
    #[gpui_kit::test]
    fn headless_source_control_shows_truncation_banner_for_700_file_workspace(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use crate::theme::apply_arunika_theme;
        use gpui_kit::{AppContext as _, px, size};

        cx.executor().allow_parking();

        let temp_ws = std::env::temp_dir().join(format!(
            "arunika_ui_trunc_700_{}",
            arunika_engine::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&temp_ws);
        std::fs::create_dir_all(&temp_ws).expect("create 700-file temp workspace");
        for i in 0..700usize {
            std::fs::write(
                temp_ws.join(format!("doc_{:04}.md", i)),
                format!("synthetic content {}\n", i),
            )
            .expect("write doc");
        }
        arunika_engine::files::ensure_workspace_baseline(&temp_ws);
        std::fs::write(temp_ws.join("doc_0001.md"), "modified content\n").expect("modify doc");

        let ws_str = temp_ws.to_string_lossy().to_string();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
        });

        let mut panel_slot = None;
        let window = cx.add_window(|window, cx| {
            let panel = cx.new(|cx| {
                crate::panels::source_control::SourceControlPanel::new(
                    bridge.clone(),
                    Some(ws_str.clone()),
                    cx,
                )
            });
            panel_slot = Some(panel.clone());
            gpui_kit::base::Root::new(panel, window, cx)
        });
        let panel = panel_slot.expect("source control panel created");

        let mut vcx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        vcx.simulate_resize(size(px(420.), px(720.)));

        for _ in 0..400 {
            vcx.run_until_parked();
            let done = vcx.update(|_, cx| !panel.read(cx).is_loading());
            if done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }

        let (still_loading, meta, banner) = vcx.update(|_, cx| {
            let p = panel.read(cx);
            (p.is_loading(), p.truncation().clone(), p.truncation_banner_text())
        });
        assert!(
            !still_loading,
            "SourceControlPanel refresh did not finish within timeout"
        );
        assert!(
            meta.truncated,
            "expected truncated=true for 700-file workspace, got {:?}",
            meta
        );
        assert_eq!(meta.scanned_files, 500);
        assert_eq!(meta.skipped_over_cap, 200);
        let (headline, suggestion) = banner.expect("expected visible truncation banner");
        assert!(
            headline.contains("500") && headline.contains("≥700"),
            "unexpected banner headline: {}",
            headline
        );
        assert!(
            suggestion.contains("git repository"),
            "unexpected banner suggestion: {}",
            suggestion
        );

        vcx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            vcx.debug_bounds("sc-truncation-banner").is_some(),
            "expected sc-truncation-banner element to be laid out in SourceControlPanel"
        );

        let _ = std::fs::remove_dir_all(&temp_ws);
    }

    #[gpui_kit::test]
    async fn no_engine_top_menu_real_click_10x_opens_popover_every_time(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use crate::shell::{WorkstationShell, register_shell_keybindings};
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::{TestAppContextExt, TestWindowExt};
        use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);
        });

        let (handle, _) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1280.), px(800.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| WorkstationShell::new(bridge.clone(), window, cx))
                    },
                )
            })
            .await
            .expect("open headless window");

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("menu-file", cx);
            assert!(
                window.try_find("popup-menu").is_some(),
                "first click on File must open popup-menu"
            );
            window.press("escape", cx);
        })
        .unwrap();
        cx.wait_for(
            handle.into(),
            std::time::Duration::from_secs(1),
            |window, _| window.try_find("popup-menu").is_none(),
        )
        .await;

        cx.update_window(handle.into(), |_, window, cx| {
            window.click("menu-file", cx);
            assert!(
                window.try_find("popup-menu").is_some(),
                "second click on File (after escape) must reopen popup-menu"
            );
            window.click("menu-file", cx);
        })
        .unwrap();
        cx.wait_for(
            handle.into(),
            std::time::Duration::from_secs(1),
            |window, _| window.try_find("popup-menu").is_none(),
        )
        .await;

        cx.update_window(handle.into(), |_, window, cx| {
            window.click("menu-file", cx);
            assert!(
                window.try_find("popup-menu").is_some(),
                "third click on File (after trigger toggle-close) must reopen popup-menu"
            );
            window.press("escape", cx);
        })
        .unwrap();
        cx.wait_for(
            handle.into(),
            std::time::Duration::from_secs(1),
            |window, _| window.try_find("popup-menu").is_none(),
        )
        .await;

        let sequence = ["menu-file", "menu-edit", "menu-view", "menu-apps", "menu-help"];
        for i in 0..10usize {
            let id = sequence[i % sequence.len()];
            cx.update_window(handle.into(), |_, window, cx| {
                window.click(id, cx);
                assert!(
                    window.try_find("popup-menu").is_some(),
                    "cycle {i}: clicking {id} must open popup-menu"
                );
                window.press("escape", cx);
            })
            .unwrap();
            cx.wait_for(
                handle.into(),
                std::time::Duration::from_secs(1),
                |window, _| window.try_find("popup-menu").is_none(),
            )
            .await;
        }
    }

    #[gpui_kit::test]
    async fn no_engine_switching_between_top_menus_keeps_only_one_popup(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use crate::shell::{WorkstationShell, register_shell_keybindings};
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::{TestAppContextExt, TestWindowExt};
        use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);
        });

        let (handle, _) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1280.), px(800.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| WorkstationShell::new(bridge.clone(), window, cx))
                    },
                )
            })
            .await
            .expect("open headless window");

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("menu-file", cx);
            assert_eq!(window.find_all("popup-menu").len(), 1);
            window.click("menu-edit", cx);
        })
        .unwrap();
        cx.wait_for(
            handle.into(),
            std::time::Duration::from_millis(200),
            |window, _| window.find_all("popup-menu").len() == 1,
        )
        .await;
        cx.update_window(handle.into(), |_, window, cx| {
            let open_count = window.find_all("popup-menu").len();
            assert_eq!(
                open_count, 1,
                "switching directly File -> Edit must leave exactly 1 popup-menu open, got {open_count}"
            );
            let _ = cx;
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn no_engine_apps_actions_open_blank_workspaces(cx: &mut gpui_kit::TestAppContext) {
        use crate::panels::center::model::TabKind;
        use crate::shell::{
            OpenDeckFile, OpenGridFile, OpenPdfFile, OpenWordFile, WorkstationShell,
            register_shell_keybindings,
        };
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::TestWindowExt;
        use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);
        });

        let (handle, root_view) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1280.), px(800.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| WorkstationShell::new(bridge.clone(), window, cx))
                    },
                )
            })
            .await
            .expect("open headless window");

        for (action_name, expected) in [
            ("grid", TabKind::Grid),
            ("word", TabKind::Word),
            ("pdf", TabKind::Pdf),
            ("deck", TabKind::Deck),
        ] {
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                let focus = root_view.read(cx).focus_handle_for_test();
                window.focus(&focus, cx);
                window.render_frame(cx);
                match action_name {
                    "grid" => focus.dispatch_action(&OpenGridFile, window, cx),
                    "word" => focus.dispatch_action(&OpenWordFile, window, cx),
                    "pdf" => focus.dispatch_action(&OpenPdfFile, window, cx),
                    _ => focus.dispatch_action(&OpenDeckFile, window, cx),
                }
                window.render_frame(cx);
                let center = root_view.read(cx).center_panel();
                let tab = center.read(cx).active_tab().expect("active tab must exist");
                assert_eq!(tab.kind, expected, "{action_name} must open matching TabKind");
                assert!(tab.path.is_none(), "{action_name} blank workspace must have no disk path");
            })
            .unwrap();
        }
    }

    #[gpui_kit::test]
    async fn no_engine_title_bar_panel_toggles_open_and_close_docks(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use crate::shell::{WorkstationShell, register_shell_keybindings};
        use crate::theme::apply_arunika_theme;
        use gpui_kit::test::{TestAppContextExt, TestWindowExt};
        use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};

        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
            register_shell_keybindings(cx);
        });

        let (handle, root_view) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1280.), px(800.)),
                        ))),
                        ..gpui_kit::component::TitleBar::window_options()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| WorkstationShell::new(bridge.clone(), window, cx))
                    },
                )
            })
            .await
            .expect("open headless window");

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(root_view.read(cx).dock_open_states(cx), (true, true));
            window.click("exp-close-panel", cx);
        })
        .unwrap();
        cx.wait_for(
            handle.into(),
            std::time::Duration::from_millis(500),
            |_, cx| root_view.read(cx).dock_open_states(cx) == (false, true),
        )
        .await;
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("chat-close-panel", cx);
        })
        .unwrap();
        cx.wait_for(
            handle.into(),
            std::time::Duration::from_millis(500),
            |_, cx| root_view.read(cx).dock_open_states(cx) == (false, false),
        )
        .await;
        cx.update_window(handle.into(), |_, window, cx| {
            let focus = root_view.read(cx).focus_handle_for_test();
            window.focus(&focus, cx);
            window.render_frame(cx);
            focus.dispatch_action(&crate::shell::ToggleLeftPanel, window, cx);
            focus.dispatch_action(&crate::shell::ToggleRightPanel, window, cx);
            window.render_frame(cx);
            assert_eq!(root_view.read(cx).dock_open_states(cx), (true, true));
        })
        .unwrap();
    }
}
