use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};

use super::resolve_isolated_path;
use arunika_contracts::ToolHost;

pub fn lsp_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "lsp",
            "description": include_str!("prompt/lsp.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "operation": {
                        "type": "string",
                        "enum": [
                            "goToDefinition",
                            "findReferences",
                            "hover",
                            "documentSymbol",
                            "workspaceSymbol",
                            "goToImplementation",
                            "prepareCallHierarchy",
                            "incomingCalls",
                            "outgoingCalls"
                        ],
                        "description": "The LSP operation to perform"
                    },
                    "filePath": {
                        "type": "string",
                        "description": "The absolute or relative path to the file"
                    },
                    "line": {
                        "type": "integer",
                        "description": "The line number (1-based, as shown in editors)"
                    },
                    "character": {
                        "type": "integer",
                        "description": "The character offset (1-based, as shown in editors)"
                    },
                    "query": {
                        "type": "string",
                        "description": "Search query for workspaceSymbol. Empty string requests all symbols."
                    }
                },
                "required": ["operation", "filePath", "line", "character"]
            }
        }
    })
}

fn path_to_file_uri(p: &Path) -> String {
    let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut s = abs.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = s.strip_prefix("//?/") {
        s = stripped.to_string();
    }
    if s.starts_with('/') {
        format!("file://{}", s)
    } else {
        format!("file:///{}", s)
    }
}

pub struct LspServerSpec {
    pub id: &'static str,
    pub exts: &'static [&'static str],
    pub bin: &'static str,
    pub args: &'static [&'static str],
}

pub const LSP_SERVERS: &[LspServerSpec] = &[
    LspServerSpec { id: "typescript", exts: &["ts", "tsx", "mts", "cts", "mtsx", "ctsx", "js", "jsx", "mjs", "cjs"], bin: "typescript-language-server", args: &["--stdio"] },
    LspServerSpec { id: "deno", exts: &["ts", "tsx", "js", "jsx", "mjs"], bin: "deno", args: &["lsp"] },
    LspServerSpec { id: "vue", exts: &["vue"], bin: "vue-language-server", args: &["--stdio"] },
    LspServerSpec { id: "eslint", exts: &["eslintrc"], bin: "vscode-eslint-language-server", args: &["--stdio"] },
    LspServerSpec { id: "oxlint", exts: &["oxlintrc"], bin: "oxlint", args: &["--lsp"] },
    LspServerSpec { id: "biome", exts: &["biome"], bin: "biome", args: &["lsp-proxy"] },
    LspServerSpec { id: "gopls", exts: &["go"], bin: "gopls", args: &[] },
    LspServerSpec { id: "ruby-lsp", exts: &["rb", "rake", "gemspec", "ru", "erb"], bin: "ruby-lsp", args: &[] },
    LspServerSpec { id: "ty", exts: &["pyi"], bin: "ty", args: &["server"] },
    LspServerSpec { id: "pyright", exts: &["py"], bin: "pyright-langserver", args: &["--stdio"] },
    LspServerSpec { id: "elixir-ls", exts: &["ex", "exs"], bin: "elixir-ls", args: &[] },
    LspServerSpec { id: "zls", exts: &["zig", "zon"], bin: "zls", args: &[] },
    LspServerSpec { id: "csharp", exts: &["cs", "csx"], bin: "csharp-ls", args: &[] },
    LspServerSpec { id: "razor", exts: &["cshtml", "razor"], bin: "rzls", args: &["--stdio"] },
    LspServerSpec { id: "fsharp", exts: &["fs", "fsi", "fsx", "fsscript"], bin: "fsautocomplete", args: &[] },
    LspServerSpec { id: "sourcekit-lsp", exts: &["swift"], bin: "sourcekit-lsp", args: &[] },
    LspServerSpec { id: "rust", exts: &["rs"], bin: "rust-analyzer", args: &[] },
    LspServerSpec { id: "clangd", exts: &["c", "h", "cpp", "cc", "cxx", "hpp", "hh", "hxx"], bin: "clangd", args: &[] },
    LspServerSpec { id: "svelte", exts: &["svelte"], bin: "svelte-language-server", args: &["--stdio"] },
    LspServerSpec { id: "astro", exts: &["astro"], bin: "astro-ls", args: &["--stdio"] },
    LspServerSpec { id: "jdtls", exts: &["java"], bin: "jdtls", args: &[] },
    LspServerSpec { id: "kotlin-ls", exts: &["kt", "kts"], bin: "kotlin-language-server", args: &[] },
    LspServerSpec { id: "yaml-ls", exts: &["yaml", "yml"], bin: "yaml-language-server", args: &["--stdio"] },
    LspServerSpec { id: "lua-ls", exts: &["lua"], bin: "lua-language-server", args: &[] },
    LspServerSpec { id: "intelephense", exts: &["php"], bin: "intelephense", args: &["--stdio"] },
    LspServerSpec { id: "prisma", exts: &["prisma"], bin: "prisma-language-server", args: &["--stdio"] },
    LspServerSpec { id: "dart", exts: &["dart"], bin: "dart", args: &["language-server"] },
    LspServerSpec { id: "ocaml-lsp", exts: &["ml", "mli"], bin: "ocamllsp", args: &[] },
    LspServerSpec { id: "bash", exts: &["sh", "bash", "zsh", "ksh"], bin: "bash-language-server", args: &["start"] },
    LspServerSpec { id: "terraform", exts: &["tf", "tfvars"], bin: "terraform-ls", args: &["serve"] },
    LspServerSpec { id: "texlab", exts: &["tex", "latex"], bin: "texlab", args: &[] },
    LspServerSpec { id: "dockerfile", exts: &["dockerfile"], bin: "docker-langserver", args: &["--stdio"] },
    LspServerSpec { id: "gleam", exts: &["gleam"], bin: "gleam", args: &["lsp"] },
    LspServerSpec { id: "clojure-lsp", exts: &["clj", "cljs", "cljc", "edn"], bin: "clojure-lsp", args: &[] },
    LspServerSpec { id: "nixd", exts: &["nix"], bin: "nixd", args: &[] },
    LspServerSpec { id: "tinymist", exts: &["typ", "typc"], bin: "tinymist", args: &[] },
    LspServerSpec { id: "haskell-language-server", exts: &["hs", "lhs"], bin: "haskell-language-server-wrapper", args: &[] },
    LspServerSpec { id: "julials", exts: &["jl"], bin: "julia", args: &["--startup-file=no"] },
];

fn language_id_for_ext(ext: &str) -> &'static str {
    match ext {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" | "mtsx" | "ctsx" => "typescriptreact",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "py" => "python",
        "pyi" => "python",
        "go" => "go",
        "json" => "json",
        "rb" | "rake" | "gemspec" | "ru" => "ruby",
        "erb" => "erb",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "cs" | "csx" => "csharp",
        "fs" | "fsi" | "fsx" | "fsscript" => "fsharp",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "php" => "php",
        "lua" => "lua",
        "swift" => "swift",
        "zig" | "zon" => "zig",
        "ex" | "exs" => "elixir",
        "hs" | "lhs" => "haskell",
        "ml" | "mli" => "ocaml",
        "clj" | "cljs" | "cljc" | "edn" => "clojure",
        "sh" | "bash" | "zsh" | "ksh" => "shellscript",
        "yaml" | "yml" => "yaml",
        "tf" | "tfvars" => "terraform",
        "tex" | "latex" => "latex",
        "svelte" => "svelte",
        "vue" => "vue",
        "astro" => "astro",
        "dart" => "dart",
        "nix" => "nix",
        "typ" | "typc" => "typst",
        "gleam" => "gleam",
        "prisma" => "prisma",
        "dockerfile" => "dockerfile",
        "jl" => "julia",
        _ => "plaintext",
    }
}

fn binary_on_path(bin: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return true;
        }
        #[cfg(windows)]
        {
            let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
            exts.split(';')
                .filter(|e| !e.is_empty())
                .any(|ext| dir.join(format!("{}{}", bin, ext.to_lowercase())).is_file() || dir.join(format!("{}{}", bin, ext)).is_file())
        }
        #[cfg(not(windows))]
        {
            false
        }
    })
}

fn server_command_for_ext(ext: &str) -> Option<(&'static str, &'static [&'static str])> {
    let mut first = None;
    for spec in LSP_SERVERS.iter().filter(|spec| spec.exts.contains(&ext)) {
        if first.is_none() {
            first = Some((spec.bin, spec.args));
        }
        if binary_on_path(spec.bin) || local_lsp_binary(spec.bin).is_some() {
            return Some((spec.bin, spec.args));
        }
    }
    first
}

static ATTEMPTED_LSP_INSTALLS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

pub fn lsp_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ARUNIKA_LSP_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir.trim());
        }
    }
    arunika_contracts::paths::arunika_data_dir().join("lsp")
}

pub fn auto_install_disabled() -> bool {
    for key in ["ARUNIKA_DISABLE_LSP_DOWNLOAD", "OPENCODE_DISABLE_LSP_DOWNLOAD"] {
        if let Ok(val) = std::env::var(key) {
            let v = val.trim().to_ascii_lowercase();
            if v == "true" || v == "1" {
                return true;
            }
        }
    }
    false
}

pub fn auto_install_plan(bin: &str) -> Option<(&'static str, &'static [&'static str])> {
    match bin {
        "typescript-language-server" => Some(("npm", &["typescript-language-server", "typescript"])),
        "vue-language-server" => Some(("npm", &["@vue/language-server"])),
        "vscode-eslint-language-server" => Some(("npm", &["vscode-langservers-extracted"])),
        "pyright-langserver" => Some(("npm", &["pyright"])),
        "svelte-language-server" => Some(("npm", &["svelte-language-server"])),
        "astro-ls" => Some(("npm", &["@astrojs/language-server"])),
        "yaml-language-server" => Some(("npm", &["yaml-language-server"])),
        "bash-language-server" => Some(("npm", &["bash-language-server"])),
        "intelephense" => Some(("npm", &["intelephense"])),
        "prisma-language-server" => Some(("npm", &["@prisma/language-server"])),
        "docker-langserver" => Some(("npm", &["dockerfile-language-server-nodejs"])),
        "gopls" => Some(("go", &["golang.org/x/tools/gopls@latest"])),
        "rust-analyzer" => Some(("rustup", &["rust-analyzer"])),
        _ => None,
    }
}

fn find_bin_in_dir(dir: &Path, bin: &str) -> Option<PathBuf> {
    let direct = dir.join(bin);
    if direct.is_file() {
        return Some(direct);
    }
    #[cfg(windows)]
    {
        for ext in [".cmd", ".exe", ".bat"] {
            let candidate = dir.join(format!("{}{}", bin, ext));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn local_lsp_binary(bin: &str) -> Option<PathBuf> {
    let base = lsp_data_dir();
    if let Some(p) = find_bin_in_dir(&base.join("node_modules").join(".bin"), bin) {
        return Some(p);
    }
    if let Some(p) = find_bin_in_dir(&base.join("bin"), bin) {
        return Some(p);
    }
    None
}

pub fn ensure_lsp_binary(bin: &str) -> String {
    if binary_on_path(bin) {
        return bin.to_string();
    }
    if let Some(local) = local_lsp_binary(bin) {
        return local.to_string_lossy().to_string();
    }
    if auto_install_disabled() {
        return bin.to_string();
    }
    let Some((installer, pkgs)) = auto_install_plan(bin) else {
        return bin.to_string();
    };
    let set = ATTEMPTED_LSP_INSTALLS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    if let Ok(mut g) = set.lock() {
        if !g.insert(bin.to_string()) {
            return local_lsp_binary(bin)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| bin.to_string());
        }
    }

    let base = lsp_data_dir();
    let _ = std::fs::create_dir_all(base.join("bin"));

    let ok = match installer {
        "npm" if binary_on_path("npm") => {
            let mut cmd = Command::new("npm");
            cmd.args(["install", "--no-save", "--no-audit", "--no-fund", "--prefix"])
                .arg(&base)
                .args(pkgs)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd.status().map(|s| s.success()).unwrap_or(false)
        }
        "go" if binary_on_path("go") => {
            let mut cmd = Command::new("go");
            cmd.arg("install")
                .args(pkgs)
                .env("GOBIN", base.join("bin"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd.status().map(|s| s.success()).unwrap_or(false)
        }
        "rustup" if binary_on_path("rustup") => {
            let mut cmd = Command::new("rustup");
            cmd.args(["component", "add"])
                .args(pkgs)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd.status().map(|s| s.success()).unwrap_or(false)
        }
        _ => false,
    };

    if ok {
        if let Some(local) = local_lsp_binary(bin) {
            return local.to_string_lossy().to_string();
        }
    }
    bin.to_string()
}

fn send_lsp_message(stdin: &mut ChildStdin, msg: &Value) -> Result<(), String> {
    let body = serde_json::to_string(msg).map_err(|e| e.to_string())?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    stdin
        .write_all(header.as_bytes())
        .and_then(|_| stdin.write_all(body.as_bytes()))
        .and_then(|_| stdin.flush())
        .map_err(|e| format!("LSP write failed: {}", e))
}

fn read_lsp_message(reader: &mut BufReader<ChildStdout>) -> Result<Value, String> {
    loop {
        let mut content_length: usize = 0;
        loop {
            let mut line = String::new();
            let n = reader
                .read_line(&mut line)
                .map_err(|e| format!("LSP header read failed: {}", e))?;
            if n == 0 {
                return Err("LSP server closed stdout unexpectedly".to_string());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some(len_str) = trimmed.strip_prefix("Content-Length:") {
                if let Ok(len) = len_str.trim().parse::<usize>() {
                    content_length = len;
                }
            }
        }
        if content_length == 0 {
            continue;
        }
        let mut buf = vec![0u8; content_length];
        reader
            .read_exact(&mut buf)
            .map_err(|e| format!("LSP body read failed: {}", e))?;
        return serde_json::from_slice(&buf).map_err(|e| format!("LSP JSON parse failed: {}", e));
    }
}

fn read_lsp_response(reader: &mut BufReader<ChildStdout>, expected_id: u64) -> Result<Value, String> {
    for _ in 0..64 {
        let msg = read_lsp_message(reader)?;
        if msg.get("id").and_then(|v| v.as_u64()) == Some(expected_id) {
            if let Some(err) = msg.get("error") {
                return Err(format!("LSP error: {}", err));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }
    Err("LSP response timeout waiting for matching id".to_string())
}

fn run_lsp_sync(
    workspace_dir: &str,
    file_path: &Path,
    operation: &str,
    line_1: u64,
    char_1: u64,
    query: &str,
) -> Result<Value, String> {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let (bin, args) = server_command_for_ext(&ext)
        .ok_or_else(|| "No LSP server available for this file type.".to_string())?;
    let resolved_bin = ensure_lsp_binary(bin);

    let mut cmd = Command::new(&resolved_bin);
    cmd.args(args)
        .current_dir(workspace_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|_| format!("No LSP server available for this file type (failed to start '{}').", bin))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Failed to open LSP stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to open LSP stdout".to_string())?;
    let mut reader = BufReader::new(stdout);

    let root_uri = path_to_file_uri(Path::new(workspace_dir));
    let file_uri = path_to_file_uri(file_path);
    let content = std::fs::read_to_string(file_path).unwrap_or_default();

    send_lsp_message(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": root_uri,
                "capabilities": {}
            }
        }),
    )?;
    let _ = read_lsp_response(&mut reader, 1)?;

    send_lsp_message(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        }),
    )?;

    send_lsp_message(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": file_uri,
                    "languageId": language_id_for_ext(&ext),
                    "version": 1,
                    "text": content
                }
            }
        }),
    )?;

    let line0 = line_1.saturating_sub(1);
    let char0 = char_1.saturating_sub(1);
    let position_params = json!({
        "textDocument": { "uri": file_uri },
        "position": { "line": line0, "character": char0 }
    });

    let result = match operation {
        "goToDefinition" => {
            send_lsp_message(
                &mut stdin,
                &json!({ "jsonrpc": "2.0", "id": 2, "method": "textDocument/definition", "params": position_params }),
            )?;
            read_lsp_response(&mut reader, 2)?
        }
        "findReferences" => {
            send_lsp_message(
                &mut stdin,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "textDocument/references",
                    "params": {
                        "textDocument": { "uri": file_uri },
                        "position": { "line": line0, "character": char0 },
                        "context": { "includeDeclaration": true }
                    }
                }),
            )?;
            read_lsp_response(&mut reader, 2)?
        }
        "hover" => {
            send_lsp_message(
                &mut stdin,
                &json!({ "jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": position_params }),
            )?;
            read_lsp_response(&mut reader, 2)?
        }
        "documentSymbol" => {
            send_lsp_message(
                &mut stdin,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "textDocument/documentSymbol",
                    "params": { "textDocument": { "uri": file_uri } }
                }),
            )?;
            read_lsp_response(&mut reader, 2)?
        }
        "workspaceSymbol" => {
            send_lsp_message(
                &mut stdin,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "workspace/symbol",
                    "params": { "query": query }
                }),
            )?;
            read_lsp_response(&mut reader, 2)?
        }
        "goToImplementation" => {
            send_lsp_message(
                &mut stdin,
                &json!({ "jsonrpc": "2.0", "id": 2, "method": "textDocument/implementation", "params": position_params }),
            )?;
            read_lsp_response(&mut reader, 2)?
        }
        "prepareCallHierarchy" => {
            send_lsp_message(
                &mut stdin,
                &json!({ "jsonrpc": "2.0", "id": 2, "method": "textDocument/prepareCallHierarchy", "params": position_params }),
            )?;
            read_lsp_response(&mut reader, 2)?
        }
        "incomingCalls" | "outgoingCalls" => {
            send_lsp_message(
                &mut stdin,
                &json!({ "jsonrpc": "2.0", "id": 2, "method": "textDocument/prepareCallHierarchy", "params": position_params }),
            )?;
            let items = read_lsp_response(&mut reader, 2)?;
            if let Some(first) = items.as_array().and_then(|a| a.first()).cloned() {
                let method = if operation == "incomingCalls" {
                    "callHierarchy/incomingCalls"
                } else {
                    "callHierarchy/outgoingCalls"
                };
                send_lsp_message(
                    &mut stdin,
                    &json!({ "jsonrpc": "2.0", "id": 3, "method": method, "params": { "item": first } }),
                )?;
                read_lsp_response(&mut reader, 3)?
            } else {
                Value::Array(Vec::new())
            }
        }
        other => return Err(format!("Unsupported LSP operation: {}", other)),
    };

    let _ = send_lsp_message(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": Value::Null }),
    );
    let _ = send_lsp_message(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "method": "exit", "params": Value::Null }),
    );
    let _ = child.kill();
    let _ = child.wait();

    Ok(result)
}

pub async fn execute_lsp(
    host: &dyn ToolHost,
    session_id: &str,
    workspace_dir: &str,
    arguments: &Value,
) -> Value {
    let operation = arguments
        .get("operation")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let file_path_raw = arguments
        .get("filePath")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let line = arguments
        .get("line")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1);
    let character = arguments
        .get("character")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1);
    let query = arguments
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if operation.is_empty() || file_path_raw.is_empty() {
        return json!({ "error": "operation and filePath are required" });
    }

    let resolved = match resolve_isolated_path(workspace_dir, file_path_raw) {
        Ok(p) => p,
        Err(e) => return json!({ "error": e }),
    };
    if !resolved.exists() {
        return json!({ "error": format!("File not found: {}", resolved.to_string_lossy()) });
    }

    if let Err(e) = host
        .ask_permission(
            session_id,
            "lsp",
            vec!["*".to_string()],
            json!({
                "operation": operation,
                "filePath": file_path_raw,
                "line": line,
                "character": character
            }),
            workspace_dir,
        )
        .await
    {
        return json!({ "error": format!("Permission denied: {}", e) });
    }

    let ws_owned = workspace_dir.to_string();
    let op_owned = operation.to_string();
    let res = tokio::task::spawn_blocking(move || {
        run_lsp_sync(&ws_owned, &resolved, &op_owned, line, character, &query)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));

    match res {
        Ok(val) => {
            let output = if val.is_null() || val.as_array().map(|a| a.is_empty()).unwrap_or(false) {
                format!("No results found for {}", operation)
            } else {
                serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string())
            };
            json!({
                "title": format!("{} {}", operation, file_path_raw),
                "output": output,
                "result": val
            })
        }
        Err(e) => json!({ "error": e }),
    }
}

pub const MAX_DIAGNOSTICS_PER_FILE: usize = 20;

pub fn format_diagnostics_report(file_path: &str, issues: &[Value]) -> Option<String> {
    let errors: Vec<&Value> = issues
        .iter()
        .filter(|item| item.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) == 1)
        .collect();
    if errors.is_empty() {
        return None;
    }

    let lines: Vec<String> = errors
        .iter()
        .take(MAX_DIAGNOSTICS_PER_FILE)
        .map(|diag| {
            let line = diag
                .pointer("/range/start/line")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                + 1;
            let col = diag
                .pointer("/range/start/character")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                + 1;
            let msg = diag
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown error");
            format!("ERROR [{}:{}] {}", line, col, msg)
        })
        .collect();

    let more = errors.len().saturating_sub(MAX_DIAGNOSTICS_PER_FILE);
    let suffix = if more > 0 {
        format!("\n... and {} more", more)
    } else {
        String::new()
    };

    Some(format!(
        "<diagnostics file=\"{}\">\n{}{}\n</diagnostics>",
        file_path,
        lines.join("\n"),
        suffix
    ))
}

pub fn collect_file_diagnostics(workspace_dir: &str, file_path: &Path) -> Vec<Value> {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let Some((bin, args)) = server_command_for_ext(&ext) else {
        return Vec::new();
    };
    if !file_path.exists() {
        return Vec::new();
    }
    let resolved_bin = ensure_lsp_binary(bin);

    let mut cmd = Command::new(&resolved_bin);
    cmd.args(args)
        .current_dir(workspace_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let Ok(mut child) = cmd.spawn() else {
        return Vec::new();
    };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Vec::new();
    };

    let file_uri = path_to_file_uri(file_path);
    let target_uri_lower = file_uri.to_lowercase();
    let root_uri = path_to_file_uri(Path::new(workspace_dir));
    let content = std::fs::read_to_string(file_path).unwrap_or_default();

    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        while let Ok(msg) = read_lsp_message(&mut reader) {
            if tx.send(msg).is_err() {
                break;
            }
        }
    });

    let init_ok = send_lsp_message(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": root_uri,
                "capabilities": {
                    "textDocument": {
                        "publishDiagnostics": { "versionSupport": true }
                    }
                }
            }
        }),
    )
    .is_ok();

    let mut diagnostics = Vec::new();
    if init_ok {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        let mut initialized = false;
        while let Ok(msg) = rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            if msg.get("id").and_then(|v| v.as_u64()) == Some(1) {
                initialized = msg.get("error").is_none();
                break;
            }
        }
        if initialized {
            let _ = send_lsp_message(
                &mut stdin,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "initialized",
                    "params": {}
                }),
            );
            let _ = send_lsp_message(
                &mut stdin,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didOpen",
                    "params": {
                        "textDocument": {
                            "uri": file_uri,
                            "languageId": language_id_for_ext(&ext),
                            "version": 1,
                            "text": content
                        }
                    }
                }),
            );

            let diag_deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            while let Some(rem) = diag_deadline.checked_duration_since(std::time::Instant::now()) {
                if rem.is_zero() {
                    break;
                }
                let Ok(msg) = rx.recv_timeout(rem) else {
                    break;
                };
                if msg.get("method").and_then(|v| v.as_str()) == Some("textDocument/publishDiagnostics") {
                    let uri = msg
                        .pointer("/params/uri")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if uri == target_uri_lower {
                        if let Some(arr) = msg.pointer("/params/diagnostics").and_then(|v| v.as_array()) {
                            diagnostics = arr.clone();
                        }
                        break;
                    }
                }
            }
        }
    }

    let _ = send_lsp_message(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": Value::Null }),
    );
    let _ = send_lsp_message(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "method": "exit", "params": Value::Null }),
    );
    let _ = child.kill();
    let _ = child.wait();

    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_server_command_and_uri_helpers() {
        assert_eq!(server_command_for_ext("rs").map(|(b, _)| b), Some("rust-analyzer"));
        assert_eq!(
            server_command_for_ext("ts").map(|(b, _)| b),
            Some("typescript-language-server")
        );
        assert!(server_command_for_ext("unknown_xyz").is_none());
        assert!(LSP_SERVERS.len() >= 38);
        assert_eq!(server_command_for_ext("rb").map(|(b, _)| b), Some("ruby-lsp"));
        assert_eq!(server_command_for_ext("cs").map(|(b, _)| b), Some("csharp-ls"));
        let uri = path_to_file_uri(Path::new("F:/JS/Arunika/Cargo.toml"));
        assert!(uri.starts_with("file:///"));
    }

    #[test]
    fn test_format_diagnostics_report_filters_errors_and_caps() {
        assert_eq!(format_diagnostics_report("a.ts", &[]), None);
        let warn_only = vec![json!({
            "severity": 2,
            "range": { "start": { "line": 0, "character": 0 } },
            "message": "unused variable"
        })];
        assert_eq!(format_diagnostics_report("a.ts", &warn_only), None);

        let mut issues = Vec::new();
        for i in 0..22 {
            issues.push(json!({
                "severity": 1,
                "range": { "start": { "line": i, "character": 4 } },
                "message": format!("type error {}", i)
            }));
        }
        let report = format_diagnostics_report("src/app.ts", &issues).unwrap();
        assert!(report.starts_with("<diagnostics file=\"src/app.ts\">"));
        assert!(report.contains("ERROR [1:5] type error 0"));
        assert!(report.contains("ERROR [20:5] type error 19"));
        assert!(!report.contains("type error 20"));
        assert!(report.contains("... and 2 more"));
        assert!(report.ends_with("</diagnostics>"));
    }

    #[test]
    fn test_lsp_auto_install_plan_and_local_bin_resolution() {
        assert_eq!(
            auto_install_plan("typescript-language-server"),
            Some(("npm", &["typescript-language-server", "typescript"][..]))
        );
        assert_eq!(
            auto_install_plan("gopls"),
            Some(("go", &["golang.org/x/tools/gopls@latest"][..]))
        );
        assert_eq!(
            auto_install_plan("rust-analyzer"),
            Some(("rustup", &["rust-analyzer"][..]))
        );
        assert!(auto_install_plan("unknown-lsp").is_none());

        let dir = std::env::temp_dir().join(format!(
            "arunika_lsp_bin_{}",
            arunika_contracts::paths::now_ms()
        ));
        let nm_bin = dir.join("node_modules").join(".bin");
        std::fs::create_dir_all(&nm_bin).unwrap();
        let fake_bin = if cfg!(windows) {
            nm_bin.join("pyright-langserver.cmd")
        } else {
            nm_bin.join("pyright-langserver")
        };
        std::fs::write(&fake_bin, "echo ok").unwrap();

        std::env::set_var("ARUNIKA_LSP_DIR", &dir);
        std::env::set_var("ARUNIKA_DISABLE_LSP_DOWNLOAD", "true");
        assert!(auto_install_disabled());
        let found = local_lsp_binary("pyright-langserver");
        assert_eq!(found, Some(fake_bin.clone()));
        assert_eq!(
            ensure_lsp_binary("pyright-langserver"),
            fake_bin.to_string_lossy().to_string()
        );
        std::env::remove_var("ARUNIKA_LSP_DIR");
        std::env::remove_var("ARUNIKA_DISABLE_LSP_DOWNLOAD");
        let _ = std::fs::remove_dir_all(dir);
    }
}
