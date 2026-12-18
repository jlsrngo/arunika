use arunika_engine::*;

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
            "serve" | "--headless" | "--server" => {
                i += 1;
            }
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
                println!("arunika-engine {}", ENGINE_VERSION);
                return;
            }
            "acp" => {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("Failed to create Tokio runtime");
                rt.block_on(acp::run_stdio_loop());
                return;
            }
            _ => {
                i += 1;
            }
        }
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to create Tokio runtime");
    rt.block_on(async move {
        println!("================================================================");
        println!("       ARUNIKA ENGINE - Native AI & Daemon Server (v{})         ", ENGINE_VERSION);
        println!("================================================================");
        let (listener, _url, actual_port) = init_engine_and_bind(&hostname, port).await;
        println!(" [Engine]  Axum API Engine listening on http://{}:{}", hostname, actual_port);
        println!(" [Bridge]  Local-CLI Bridge on http://127.0.0.1:20188/v1");
        println!(" [Status]  Headless Engine Daemon Active (No Web UI Window)");
        println!("================================================================");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        run_axum_server(listener, actual_port).await;
    });
}
