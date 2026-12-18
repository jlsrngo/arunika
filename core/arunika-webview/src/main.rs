use arunika_engine::{init_engine_and_bind, remote_access, run_axum_server, ENGINE_VERSION};
use arunika_webview::{hide_console_window, launch_desktop_window};
use std::time::Duration;

#[cfg(windows)]
fn attach_console_if_present() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    unsafe {
        let _ = AttachConsole(0xFFFFFFFF);
    }
}

#[cfg(not(windows))]
fn attach_console_if_present() {}

fn main() {
    attach_console_if_present();

    let args: Vec<String> = std::env::args().collect();
    let mut port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4096);
    let mut hostname = remote_access::effective_bind_hostname();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--port" | "-p" if i + 1 < args.len() => {
                if let Ok(p) = args[i + 1].parse::<u16>() {
                    port = p;
                }
                i += 2;
            }
            "--hostname" | "-h" if i + 1 < args.len() => {
                hostname = args[i + 1].clone();
                i += 2;
            }
            "--version" | "-v" => {
                println!("arunika-webview {}", ENGINE_VERSION);
                return;
            }
            _ => {
                i += 1;
            }
        }
    }

    if std::env::var("ARUNIKA_HIDE_CONSOLE").as_deref() == Ok("1") {
        hide_console_window();
    } else {
        println!("================================================================");
        println!("          ARUNIKA - Desktop Document AI Agent (v{})           ", ENGINE_VERSION);
        println!("================================================================");
        println!(" [Engine]  Axum Engine running on http://{}:{}", hostname, port);
        println!(" [Bridge]  Local-CLI Bridge on http://127.0.0.1:20188/v1");
        println!(" [UI Mode] Native Windows WebView2 Desktop Active");
        println!("================================================================");
        use std::io::Write;
        let _ = std::io::stdout().flush();
    }

    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<String>();
    let host_clone = hostname.clone();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Failed to create background Tokio runtime");
        rt.block_on(async move {
            let probe_url = format!("http://{}:{}/api/health", host_clone, port);
            let already_up = reqwest::Client::builder()
                .timeout(Duration::from_millis(400))
                .build()
                .unwrap()
                .get(&probe_url)
                .send()
                .await
                .map(|r| r.status().is_success())
                .unwrap_or(false);

            if already_up {
                let existing_url = format!("http://{}:{}", host_clone, port);
                let _ = ready_tx.send(existing_url);
                loop {
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                }
            } else {
                let (listener, url, actual_port) = init_engine_and_bind(&host_clone, port).await;
                let _ = ready_tx.send(url);
                run_axum_server(listener, actual_port).await;
            }
        });
    });

    let app_url = ready_rx
        .recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| format!("http://{}:{}", hostname, port));
    launch_desktop_window(&app_url);
}
