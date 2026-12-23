fn main() {
    println!("cargo:rerun-if-changed=assets/arunika.ico");
    println!("cargo:rerun-if-changed=arunika.rc");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg-bin=arunika-ui=/STACK:8388608");

        let out_dir = std::env::var("OUT_DIR").unwrap();
        let res_path = format!("{}/arunika-ui.res", out_dir);
        let rc_candidates = [
            "rc.exe",
            "C:\\Program Files (x86)\\Windows Kits\\10\\bin\\10.0.26100.0\\x64\\rc.exe",
            "C:\\Program Files (x86)\\Windows Kits\\10\\bin\\10.0.22621.0\\x64\\rc.exe",
            "C:\\Program Files (x86)\\Windows Kits\\10\\bin\\10.0.22000.0\\x64\\rc.exe",
            "C:\\Program Files (x86)\\Windows Kits\\10\\bin\\10.0.19041.0\\x64\\rc.exe",
        ];

        for rc in &rc_candidates {
            if std::process::Command::new(rc)
                .args(["/fo", &res_path, "arunika.rc"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
            {
                println!("cargo:rustc-link-arg-bin=arunika-ui={}", res_path);
                break;
            }
        }
    }
}
