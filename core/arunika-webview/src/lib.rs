use arunika_engine::desktop::DESKTOP_INIT_SCRIPT;
use arunika_engine::paths::arunika_dot_dir;

#[cfg(windows)]
pub fn hide_console_window() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleWindow() -> *mut std::ffi::c_void;
    }
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: *mut std::ffi::c_void, n_cmd_show: i32) -> i32;
    }
    unsafe {
        let hwnd = GetConsoleWindow();
        if !hwnd.is_null() {
            ShowWindow(hwnd, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn hide_console_window() {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopAction {
    Minimize,
    Maximize,
    Close,
    Drag,
}

pub fn launch_desktop_window(url: &str) {
    use tao::{
        dpi::LogicalSize,
        event::{Event, WindowEvent},
        event_loop::{ControlFlow, EventLoopBuilder},
        window::{Theme, WindowBuilder},
    };
    use wry::WebViewBuilder;

    let event_loop = EventLoopBuilder::<DesktopAction>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    #[cfg(target_os = "windows")]
    use tao::platform::windows::WindowBuilderExtWindows;

    let mut builder = WindowBuilder::new()
        .with_title("Arunika")
        .with_inner_size(LogicalSize::new(1360.0, 860.0))
        .with_min_inner_size(LogicalSize::new(960.0, 640.0))
        .with_theme(Some(Theme::Dark))
        .with_decorations(false)
        .with_resizable(true);

    let icon_rgba = include_bytes!("icon_64x64.rgba");
    if let Ok(icon) = tao::window::Icon::from_rgba(icon_rgba.to_vec(), 64, 64) {
        builder = builder.with_window_icon(Some(icon));
    }

    #[cfg(target_os = "windows")]
    {
        builder = builder.with_undecorated_shadow(false);
    }

    let window = builder
        .build(&event_loop)
        .expect("Failed to create Arunika desktop window");

    window.set_decorations(false);

    #[cfg(target_os = "windows")]
    unsafe {
        use tao::platform::windows::WindowExtWindows;
        let hwnd = window.hwnd();

        #[link(name = "user32")]
        extern "system" {
            fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, new_long: isize) -> isize;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                flags: u32,
            ) -> i32;
        }

        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        const GWL_STYLE: i32 = -16;
        const WS_CAPTION: isize = 0x00C00000;
        const WS_THICKFRAME: isize = 0x00040000;
        const SWP_FRAMECHANGED: u32 = 0x0020;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOZORDER: u32 = 0x0004;

        let mut style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        style &= !WS_CAPTION;
        style |= WS_THICKFRAME;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);

        let dark_mode: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            20,
            &dark_mode as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        let round_preference: u32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd,
            33,
            &round_preference as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let border_color: u32 = 0xFFFFFFFE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            34,
            &border_color as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }

    let proxy_c = proxy.clone();

    let data_dir = arunika_dot_dir().join("webview2");
    let _ = std::fs::create_dir_all(&data_dir);
    let mut web_context = wry::WebContext::new(Some(data_dir));

    let _webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_initialization_script(DESKTOP_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let msg = req.body().as_str();
            match msg {
                "minimize" => {
                    let _ = proxy_c.send_event(DesktopAction::Minimize);
                }
                "maximize" => {
                    let _ = proxy_c.send_event(DesktopAction::Maximize);
                }
                "close" => {
                    let _ = proxy_c.send_event(DesktopAction::Close);
                }
                "drag" => {
                    let _ = proxy_c.send_event(DesktopAction::Drag);
                }
                _ => {}
            }
        })
        .with_url(url)
        .build(&window)
        .expect("Failed to initialize WebView2 runtime");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(DesktopAction::Minimize) => {
                window.set_minimized(true);
            }
            Event::UserEvent(DesktopAction::Maximize) => {
                window.set_maximized(!window.is_maximized());
            }
            Event::UserEvent(DesktopAction::Close) => {
                *control_flow = ControlFlow::Exit;
                std::process::exit(0);
            }
            Event::UserEvent(DesktopAction::Drag) => {
                let _ = window.drag_window();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
                std::process::exit(0);
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_webview_shell_exposes_init_script_and_actions() {
        assert!(DESKTOP_INIT_SCRIPT.contains("arunikaDesktop"));
        assert!(DESKTOP_INIT_SCRIPT.contains("/api/desktop/parse-excel"));
        assert_ne!(DesktopAction::Minimize, DesktopAction::Close);
        let icon_rgba = include_bytes!("icon_64x64.rgba");
        assert_eq!(icon_rgba.len(), 64 * 64 * 4);
    }
}
