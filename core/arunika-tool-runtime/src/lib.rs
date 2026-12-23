
pub mod apply_patch;
pub mod bash;
pub mod code_mode;
pub mod deck;
pub mod doc_com;
pub mod doc_read;
pub mod edit;
pub mod format;
pub mod glob;
pub mod governance;
pub mod graph;
pub mod grep;
pub mod grid;
pub mod image;
pub mod image_ocr;
pub mod json_repair;
pub mod lsp;
pub mod mcp;
pub mod memory;
pub mod pdf;
pub mod zen;
pub mod open_app;
pub mod plan;
pub mod plugin;
pub mod question;
pub mod read;
pub mod reconcile;
pub mod skill;
pub mod synthesize;
pub mod task;
pub mod telegram;
pub mod tasks;
pub mod word;
pub mod todo;
pub mod truncator;
pub mod webfetch;
pub mod websearch;
pub mod write;

use arunika_contracts::paths::contains_path;
use arunika_contracts::{BoxFuture, ToolExecutionContext, ToolExecutor, ToolHost};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct ToolRuntime {
    host: Arc<dyn ToolHost>,
}

#[cfg(test)]
pub(crate) struct NoopToolHost;

#[cfg(test)]
struct NoopEventSink;

#[cfg(test)]
impl arunika_contracts::EventSink for NoopEventSink {
    fn emit(&self, _directory: &str, _event_type: &str, _properties: Value) {}
}

#[cfg(test)]
impl ToolHost for NoopToolHost {
    fn event_sink(&self) -> &dyn arunika_contracts::EventSink {
        &NoopEventSink
    }
    fn capture_baseline_before_write(&self, _workspace_dir: &str, _file: &str) {}
    fn record_document_change(&self, _workspace_dir: &str, _file: &str, _before: &str, _after: &str) {}
    fn validate_cell_updates(&self, _cells: &[(String, String)]) -> Result<(), Vec<String>> {
        Ok(())
    }
    fn collect_files_recursive(&self, _dir: &Path, _base: &Path, _max_files: usize) -> Vec<PathBuf> {
        Vec::new()
    }
    fn ask_question<'a>(
        &'a self,
        _session_id: &'a str,
        _assistant_msg_id: &'a str,
        _call_id: &'a str,
        _questions: Vec<Value>,
        _workspace_dir: &'a str,
    ) -> BoxFuture<'a, Value> {
        Box::pin(async { Value::Null })
    }
    fn read_messaging_config(&self) -> Value {
        Value::Null
    }
    fn write_messaging_config(&self, _cfg: &Value) {}
    fn ask_permission<'a>(
        &'a self,
        _session_id: &'a str,
        _permission: &'a str,
        _patterns: Vec<String>,
        _metadata: Value,
        _workspace_dir: &'a str,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl ToolRuntime {
    pub fn new(host: Arc<dyn ToolHost>) -> Self {
        Self { host }
    }

    pub fn host(&self) -> &dyn ToolHost {
        self.host.as_ref()
    }
}

impl ToolExecutor for ToolRuntime {
    fn tool_definitions(&self) -> Vec<Value> {
        build_tool_definitions()
    }

    fn active_tool_definitions(&self) -> Vec<Value> {
        build_tool_definitions_filtered(zen::is_zen_active())
    }
    fn active_tool_definitions_for_workspace<'a>(
        &'a self,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Vec<Value>> {
        Box::pin(async move {
            let mut defs = build_tool_definitions_filtered(zen::is_zen_active());
            let has_mcp = !mcp::load_mcp_servers(workspace_dir).is_empty();
            if has_mcp {
                let (_, mcp_tools) = mcp::discover_mcp_tools(workspace_dir).await;
                for spec in mcp_tools {
                    defs.push(mcp::mcp_tool_to_openai_definition(&spec));
                }
            }
            if has_mcp && code_mode::code_mode_enabled() {
                defs.push(code_mode::execute_tool_definition());
            }
            plugin::apply_tool_definition_hooks(workspace_dir, &mut defs).await;
            defs
        })
    }

    fn run_plugin_hook<'a>(
        &'a self,
        workspace_dir: &'a str,
        hook: &'a str,
        input: Value,
        output: Value,
    ) -> BoxFuture<'a, Value> {
        Box::pin(async move { plugin::run_hook(workspace_dir, hook, &input, output).await })
    }

    fn repair_tool_args(&self, raw: &str) -> Result<Value, String> {
        json_repair::parse_or_repair_tool_args(raw)
    }

    fn bound_output(&self, tool_name: &str, output: &str) -> (String, bool) {
        truncator::bound_tool_output(tool_name, output)
    }

    fn available_skills_block(&self, workspace_dir: &str) -> Option<String> {
        skill::format_available_skills_block(workspace_dir)
    }

    fn mcp_instructions_block(&self, workspace_dir: &str) -> Option<String> {
        mcp::mcp_instructions_block(workspace_dir)
    }

    fn list_mcp_prompts<'a>(&'a self, workspace_dir: &'a str) -> BoxFuture<'a, Vec<Value>> {
        Box::pin(async move { mcp::list_mcp_prompts(workspace_dir).await })
    }

    fn get_mcp_prompt<'a>(
        &'a self,
        workspace_dir: &'a str,
        server: String,
        prompt: String,
        arguments: Value,
    ) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            mcp::get_mcp_prompt(workspace_dir, &server, &prompt, arguments).await
        })
    }

    fn resolve_tool_name(&self, name: &str) -> String {
        let lower = name.to_lowercase();
        if lower == name {
            return name.to_string();
        }
        let known = (lower == "execute" && code_mode::code_mode_enabled())
            || build_tool_definitions_filtered(zen::is_zen_active())
                .into_iter()
                .any(|d| {
                    d.pointer("/function/name")
                        .or_else(|| d.get("name"))
                        .and_then(|v| v.as_str())
                        == Some(lower.as_str())
                });
        if known {
            lower
        } else {
            name.to_string()
        }
    }

    fn run_native_ocr(&self, image_path: &Path) -> Result<String, String> {
        image_ocr::run_native_ocr(image_path)
    }

    fn normalize_image_data_url(&self, data_url: &str) -> Result<String, String> {
        image::normalize_data_url(data_url, &image::ImageLimits::default())
    }

    fn execute<'a>(
        &'a self,
        ctx: ToolExecutionContext,
        name: &'a str,
        args: &'a Value,
    ) -> BoxFuture<'a, Value> {
        Box::pin(async move {
            execute_tool_call(
                self.host.as_ref(),
                &ctx.session_id,
                &ctx.assistant_msg_id,
                &ctx.call_id,
                name,
                args,
                &ctx.workspace_dir,
            )
            .await
        })
    }
}

pub fn build_tool_definitions() -> Vec<Value> {
    build_tool_definitions_filtered(true)
}

pub fn build_tool_definitions_filtered(include_zen: bool) -> Vec<Value> {
    let mut defs = vec![
        open_app::open_app_tool_definition(),
        read::read_tool_definition(),
        write::write_tool_definition(),
        edit::edit_tool_definition(),
        apply_patch::apply_patch_tool_definition(),
        glob::glob_tool_definition(),
        grep::grep_tool_definition(),
        todo::todo_tool_definition(),
        webfetch::webfetch_tool_definition(),
        websearch::websearch_tool_definition(),
        question::question_tool_definition(),
        bash::bash_tool_definition(),
        task::task_tool_definition(),
        task::subagent_tool_definition(),
        skill::skill_tool_definition(),
        skill::skill_manage_tool_definition(),
        plan::plan_enter_tool_definition(),
        plan::plan_exit_tool_definition(),
        lsp::lsp_tool_definition(),
    ];
    defs.extend(doc_read::doc_read_tool_definitions());
    defs.push(image_ocr::image_ocr_tool_definition());
    defs.extend(doc_com::doc_com_tool_definitions());
    if include_zen {
        defs.extend(zen::zen_tool_definitions());
    }
    defs.extend(reconcile::reconcile_tool_definitions());
    defs.extend(synthesize::synthesize_tool_definitions());
    defs.extend(governance::governance_tool_definitions());
    defs.extend(telegram::telegram_tool_definitions());
    defs.push(tasks::tasks_tool_definition());
    defs.push(memory::memory_tool_definition());
    defs.push(memory::memory_search_tool_definition());
    defs.extend(graph::tools::graph_tool_definitions());
    defs.push(grid::grid_ir_tool_definition());
    defs.push(word::word_ir_tool_definition());
    defs.push(deck::deck_ir_tool_definition());
    defs.push(pdf::pdf_ir_tool_definition());
    defs.push(invalid_tool_definition());
    defs
}

pub fn invalid_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "invalid",
            "description": "Do not use",
            "parameters": {
                "type": "object",
                "properties": {
                    "tool": { "type": "string" },
                    "error": { "type": "string" }
                },
                "required": ["tool", "error"]
            }
        }
    })
}

pub fn resolve_isolated_path(workspace_dir: &str, raw_file: &str) -> Result<PathBuf, String> {
    if workspace_dir.trim().is_empty() {
        return Err("workspace_not_set".to_string());
    }
    let base = Path::new(workspace_dir);
    let normalized_raw = match raw_file.trim().replace('\\', "/").to_lowercase().as_str() {
        "memory.md"
        | ".memory.md"
        | ".arunika/memory.md"
        | "arunika.md"
        | ".arunika.md"
        | ".arunika/.arunika.md"
        | ".arunika/arunika.md"
        | "arunki.md"
        | ".arunika/arunki.md" => ".arunika/MEMORY.md",
        _ => raw_file.trim(),
    };
    let candidate = Path::new(normalized_raw);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base.join(normalized_raw)
    };
    if !contains_path(base, &resolved) {
        return Err(format!(
            "Project Folder Isolation Error: '{}' is outside the active project folder '{}'",
            raw_file, workspace_dir
        ));
    }
    Ok(resolved)
}

fn extract_path_arg(arguments: &Value) -> Option<String> {
    arguments
        .get("filePath")
        .or_else(|| arguments.get("file_path"))
        .or_else(|| arguments.get("path"))
        .or_else(|| arguments.get("file"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn is_outside_workspace(workspace_dir: &str, raw_file: &str) -> bool {
    let base = Path::new(workspace_dir);
    let trimmed = raw_file.trim();
    if trimmed.is_empty() {
        return false;
    }
    let candidate = Path::new(trimmed);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base.join(trimmed)
    };
    !contains_path(base, &resolved)
}

fn detect_bash_external_paths(workspace_dir: &str, command: &str, workdir: Option<&str>) -> Vec<String> {
    let mut external = Vec::new();
    if let Some(wd) = workdir {
        if is_outside_workspace(workspace_dir, wd) {
            external.push(wd.trim().to_string());
        }
    }
    let mut raw_tokens = Vec::new();
    let mut cur = String::new();
    for ch in command.chars() {
        if ch.is_whitespace() || matches!(ch, '>' | '<' | '|' | '&' | ';' | '(' | ')' | ',') {
            if !cur.is_empty() {
                raw_tokens.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        raw_tokens.push(cur);
    }

    let mut candidates = Vec::new();
    for raw in raw_tokens {
        let trimmed = raw.trim_matches(|c| c == '"' || c == '\'');
        if trimmed.is_empty() {
            continue;
        }
        if let Some((_, val)) = trimmed.split_once('=') {
            let v = val.trim_matches(|c| c == '"' || c == '\'');
            if !v.is_empty() {
                candidates.push(v.to_string());
            }
        }
        candidates.push(trimmed.to_string());
    }

    for tok in candidates {
        if tok.is_empty() || tok.starts_with("http://") || tok.starts_with("https://") {
            continue;
        }
        let has_var = tok.contains("$env:")
            || tok.starts_with('~')
            || (tok.starts_with('$') && tok.len() > 1 && (tok.contains('/') || tok.contains('\\')))
            || (tok.contains("${") && tok.contains('}'))
            || (tok.starts_with('%') && tok.len() > 2 && tok[1..].contains('%'));
        let is_unc = tok.starts_with(r"\\") || tok.starts_with("//");
        let is_win_drive = tok.len() >= 3
            && tok.as_bytes()[0].is_ascii_alphabetic()
            && tok.as_bytes()[1] == b':'
            && (tok.as_bytes()[2] == b'\\' || tok.as_bytes()[2] == b'/');
        let looks_like_path = has_var
            || is_unc
            || tok.contains("..")
            || tok.starts_with('/')
            || is_win_drive;
        if looks_like_path
            && (has_var || is_unc || is_win_drive || is_outside_workspace(workspace_dir, &tok))
        {
            external.push(tok);
        }
    }
    external.sort();
    external.dedup();
    external
}

fn requires_active_workspace(name: &str) -> bool {
    matches!(
        name,
        "read"
            | "read_file"
            | "write"
            | "write_file"
            | "create_file"
            | "edit"
            | "edit_file"
            | "apply_patch"
            | "glob"
            | "list_files"
            | "list_directory"
            | "grep"
            | "search"
            | "search_files"
            | "bash"
            | "shell"
            | "terminal"
            | "execute_code"
            | "excel_read"
            | "word_read"
            | "ppt_read"
            | "pdf_read"
            | "image_ocr"
            | "ocr"
            | "ocr_image"
            | "excel_com"
            | "word_com"
            | "ppt_com"
            | "grid_ir"
            | "word_ir"
            | "deck_ir"
            | "pdf_ir"
            | "lsp"
    )
}

pub async fn execute_tool_call(
    host: &dyn ToolHost,
    session_id: &str,
    assistant_msg_id: &str,
    call_id: &str,
    name: &str,
    arguments: &Value,
    workspace_dir: &str,
) -> Value {
    if workspace_dir.trim().is_empty() && requires_active_workspace(name) {
        return json!({
            "error": "workspace_not_set",
            "status": "workspace_not_set"
        });
    }
    let mut hooked_args = arguments.clone();
    if let Err(e) = plugin::before_tool_execute(
        workspace_dir,
        session_id,
        call_id,
        name,
        &mut hooked_args,
    )
    .await
    {
        return json!({
            "error": format!("Plugin blocked tool '{}': {}", name, e),
            "blocked": true
        });
    }
    let mut result = execute_tool_call_inner(
        host,
        session_id,
        assistant_msg_id,
        call_id,
        name,
        &hooked_args,
        workspace_dir,
    )
    .await;
    plugin::after_tool_execute(workspace_dir, session_id, call_id, name, &hooked_args, &mut result)
        .await;
    result
}

async fn execute_tool_call_inner(
    host: &dyn ToolHost,
    session_id: &str,
    assistant_msg_id: &str,
    call_id: &str,
    name: &str,
    arguments: &Value,
    workspace_dir: &str,
) -> Value {
    let is_file_tool = matches!(
        name,
        "read"
            | "read_file"
            | "write"
            | "write_file"
            | "create_file"
            | "edit"
            | "edit_file"
            | "apply_patch"
            | "glob"
            | "list_files"
            | "list_directory"
            | "grep"
            | "search"
            | "search_files"
            | "excel_read"
            | "word_read"
            | "ppt_read"
            | "pdf_read"
            | "image_ocr"
            | "ocr"
            | "ocr_image"
            | "excel_com"
            | "word_com"
            | "ppt_com"
    );

    if is_file_tool {
        if let Some(p) = extract_path_arg(arguments) {
            if is_outside_workspace(workspace_dir, &p) {
                if let Err(e) = host
                    .ask_permission(
                        session_id,
                        "external_directory",
                        vec![p.clone()],
                        json!({ "filepath": p, "tool": name }),
                        workspace_dir,
                    )
                    .await
                {
                    return json!({ "error": format!("Permission denied: {}", e) });
                }
            }
        }
    }

    match name {
        "read" | "read_file" => {
            if let Some(p) = extract_path_arg(arguments) {
                if let Err(e) = host
                    .ask_permission(
                        session_id,
                        "read",
                        vec![p.clone()],
                        json!({ "filePath": p }),
                        workspace_dir,
                    )
                    .await
                {
                    return json!({ "error": format!("Permission denied: {}", e) });
                }
            }
        }
        "write" | "write_file" | "create_file" | "edit" | "edit_file" => {
            if let Some(p) = extract_path_arg(arguments) {
                if let Err(e) = host
                    .ask_permission(
                        session_id,
                        "edit",
                        vec![p.clone()],
                        json!({ "filePath": p }),
                        workspace_dir,
                    )
                    .await
                {
                    return json!({ "error": format!("Permission denied: {}", e) });
                }
            }
        }
        "bash" | "shell" | "terminal" => {
            let cmd = arguments
                .get("command")
                .or_else(|| arguments.get("cmd"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if !cmd.is_empty() {
                let wd = arguments.get("workdir").and_then(|v| v.as_str());
                let external_paths = detect_bash_external_paths(workspace_dir, cmd, wd);
                if !external_paths.is_empty() {
                    if let Err(e) = host
                        .ask_permission(
                            session_id,
                            "external_directory",
                            external_paths,
                            json!({ "command": cmd }),
                            workspace_dir,
                        )
                        .await
                    {
                        return json!({ "error": format!("Permission denied: {}", e) });
                    }
                }
                if let Err(e) = host
                    .ask_permission(
                        session_id,
                        "bash",
                        vec![cmd.to_string()],
                        json!({ "command": cmd }),
                        workspace_dir,
                    )
                    .await
                {
                    return json!({ "error": format!("Permission denied: {}", e) });
                }
            }
        }
        "webfetch" => {
            if let Some(url) = arguments.get("url").and_then(|v| v.as_str()) {
                if let Err(e) = host
                    .ask_permission(
                        session_id,
                        "webfetch",
                        vec![url.to_string()],
                        json!({ "url": url }),
                        workspace_dir,
                    )
                    .await
                {
                    return json!({ "error": format!("Permission denied: {}", e) });
                }
            }
        }
        "arunikazen_create_sale_order"
        | "zen_create_order"
        | "pos_create_order"
        | "arunikazen_edit_sale_order"
        | "zen_edit_order"
        | "pos_edit_order"
        | "edit_sale_order"
        | "arunikazen_print_receipt"
        | "zen_print_receipt"
        | "pos_print_receipt"
        | "arunikazen_open_drawer"
        | "zen_open_drawer"
        | "pos_open_drawer"
        | "arunikazen_adjust_stock"
        | "zen_adjust_stock"
        | "pos_adjust_stock"
        | "arunikazen_void_sale_order"
        | "zen_void_order"
        | "pos_void_order"
        | "void_sale_order"
        | "arunikazen_cancel_sale_order"
        | "dispatch_telegram_report"
        | "send_telegram_report"
        | "send_telegram_alert"
        | "telegram_alert"
        | "manage_document_governance"
        | "document_governance"
        | "stamp_document"
        | "manage_operational_tasks"
        | "manage_tasks"
        | "update_task_status"
        | "complete_subtask"
        | "audit_reconciliation"
        | "three_way_match"
        | "reconcile_audit"
        | "generate_executive_summary"
        | "executive_summary"
        | "synthesize_executive" => {
            let target = extract_path_arg(arguments).unwrap_or_else(|| name.to_string());
            if let Err(e) = host
                .ask_permission(
                    session_id,
                    "edit",
                    vec![target.clone()],
                    json!({ "tool": name, "target": target }),
                    workspace_dir,
                )
                .await
            {
                return json!({ "error": format!("Permission denied: {}", e) });
            }
        }
        _ => {}
    }

    match name {
        "open_document_app" | "open_app" | "launch_app" | "open_artcraft_app" => {
            open_app::execute_open_app(host, session_id, workspace_dir, arguments)
        }
        "read" | "read_file" => read::execute_read(workspace_dir, arguments),
        "write" | "write_file" | "create_file" => {
            write::execute_write(host, session_id, workspace_dir, arguments)
        }
        "edit" | "edit_file" => {
            edit::execute_edit(host, session_id, workspace_dir, arguments)
        }
        "apply_patch" => {
            apply_patch::execute_apply_patch(host, session_id, workspace_dir, arguments).await
        }
        "glob" | "list_files" | "list_directory" => glob::execute_glob(host, workspace_dir, arguments),
        "grep" | "search" | "search_files" => grep::execute_grep(host, workspace_dir, arguments),
        "todowrite" | "todo" => todo::execute_todowrite(host, session_id, workspace_dir, arguments),
        "memory" | "memory_write" => memory::execute_memory(workspace_dir, arguments),
        "memory_search" => memory::execute_memory_search(workspace_dir, arguments),
        "graph_query"
        | "graph_lookup"
        | "graph_neighbors"
        | "graph_god_nodes"
        | "graph_stats"
        | "graph_path"
        | "graph_affected"
        | "graph_explain"
        | "graph_report" => {
            graph::tools::execute_graph_tool(name, workspace_dir, arguments)
        }
        "websearch" => websearch::execute_websearch(arguments).await,
        "webfetch" => webfetch::execute_webfetch(arguments).await,
        "skill" => skill::execute_skill(host, session_id, workspace_dir, arguments).await,
        "skill_manage" => skill::execute_skill_manage(session_id, workspace_dir, arguments),
        "plan_enter" => {
            plan::execute_plan_enter(host, session_id, assistant_msg_id, call_id, workspace_dir).await
        }
        "plan_exit" => {
            plan::execute_plan_exit(host, session_id, assistant_msg_id, call_id, workspace_dir).await
        }
        "lsp" => lsp::execute_lsp(host, session_id, workspace_dir, arguments).await,
        "question" => {
            question::execute_question(
                host,
                session_id,
                assistant_msg_id,
                call_id,
                workspace_dir,
                arguments,
            )
            .await
        }
        "excel_read" => doc_read::execute_excel_read(workspace_dir, arguments),
        "word_read" => doc_read::execute_word_read(workspace_dir, arguments),
        "ppt_read" => doc_read::execute_ppt_read(workspace_dir, arguments),
        "pdf_read" => doc_read::execute_pdf_read(workspace_dir, arguments),
        "image_ocr" | "ocr" | "ocr_image" => {
            image_ocr::execute_image_ocr(workspace_dir, arguments)
        }
        "excel_com" | "word_com" | "ppt_com" => {
            doc_com::execute_doc_com(host, session_id, name, workspace_dir, arguments).await
        }
        "grid_ir" | "word_ir" | "deck_ir" | "pdf_ir" => {
            let res = match name {
                "grid_ir" => grid::execute_grid_ir(workspace_dir, arguments),
                "word_ir" => word::execute_word_ir(workspace_dir, arguments),
                "deck_ir" => deck::execute_deck_ir(workspace_dir, arguments),
                _ => pdf::execute_pdf_ir(workspace_dir, arguments),
            };
            if let Some(out) = res
                .get("output_path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                host.event_sink().emit(
                    workspace_dir,
                    "file.edited",
                    json!({ "file": out, "sessionID": session_id }),
                );
            }
            res
        }
        "arunikazen_search_product" | "zen_search_product" | "pos_search_product" => {
            zen::execute_search_product(arguments).await
        }
        "arunikazen_create_sale_order" | "zen_create_order" | "pos_create_order" => {
            zen::execute_create_sale_order(arguments).await
        }
        "arunikazen_edit_sale_order" | "zen_edit_order" | "pos_edit_order" | "edit_sale_order" => {
            zen::execute_edit_sale_order(arguments).await
        }
        "arunikazen_get_shift_summary" | "zen_shift_summary" | "pos_shift_summary" => {
            zen::execute_get_shift_summary(arguments).await
        }
        "arunikazen_print_receipt" | "zen_print_receipt" | "pos_print_receipt" => {
            zen::execute_print_receipt(arguments).await
        }
        "arunikazen_open_drawer" | "zen_open_drawer" | "pos_open_drawer" => {
            zen::execute_open_drawer(arguments).await
        }
        "arunikazen_adjust_stock" | "zen_adjust_stock" | "pos_adjust_stock" => {
            zen::execute_adjust_stock(arguments).await
        }
        "arunikazen_void_sale_order" | "zen_void_order" | "pos_void_order" | "void_sale_order" | "arunikazen_cancel_sale_order" => {
            zen::execute_void_sale_order(arguments).await
        }
        "audit_reconciliation" | "three_way_match" | "reconcile_audit" => {
            reconcile::execute_audit_reconciliation(host, session_id, workspace_dir, arguments)
        }
        "generate_executive_summary" | "executive_summary" | "synthesize_executive" => {
            synthesize::execute_generate_executive_summary(host, session_id, workspace_dir, arguments)
        }
        "manage_document_governance" | "document_governance" | "stamp_document" => {
            governance::execute_manage_governance(host, session_id, workspace_dir, arguments)
        }
        "dispatch_telegram_report" | "send_telegram_report" => {
            telegram::execute_dispatch_telegram_report(host, session_id, workspace_dir, arguments).await
        }
        "send_telegram_alert" | "telegram_alert" => {
            telegram::execute_send_telegram_alert(host, session_id, workspace_dir, arguments).await
        }
        "manage_operational_tasks" | "manage_tasks" | "update_task_status" | "complete_subtask" => {
            tasks::execute_manage_tasks(host, session_id, workspace_dir, arguments)
        }
        "bash" | "shell" | "terminal" => {
            bash::execute_bash(host, session_id, call_id, workspace_dir, arguments).await
        }
        "execute" => {
            if !code_mode::code_mode_enabled() {
                json!({
                    "error": "Code mode is disabled. Enable experimentalCodeMode in arunika.json or set ARUNIKA_CODE_MODE=1."
                })
            } else {
                if let Err(e) = host
                    .ask_permission(
                        session_id,
                        "execute",
                        vec!["*".to_string()],
                        json!({ "code": arguments.get("code") }),
                        workspace_dir,
                    )
                    .await
                {
                    return json!({ "error": format!("Permission denied: {}", e) });
                }
                code_mode::execute_code_mode(workspace_dir, arguments).await
            }
        }
        other if other.starts_with("mcp_") => {
            let (_, mcp_tools) = mcp::discover_mcp_tools(workspace_dir).await;
            if let Some(spec) = mcp_tools.into_iter().find(|t| t.full_name == other) {
                if let Err(e) = host
                    .ask_permission(
                        session_id,
                        other,
                        vec![spec.server.clone()],
                        json!({
                            "mcpServer": spec.server,
                            "remoteTool": spec.remote_name,
                            "arguments": arguments
                        }),
                        workspace_dir,
                    )
                    .await
                {
                    return json!({ "error": format!("Permission denied: {}", e) });
                }
                mcp::call_mcp_tool(workspace_dir, &spec, arguments).await
            } else {
                json!({ "error": format!("Unknown MCP tool: {}", other) })
            }
        }
        "invalid" => {
            let tool = arguments
                .get("tool")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            let error = arguments
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("Invalid tool arguments");
            json!({
                "tool": tool,
                "error": format!("The arguments provided to the tool are invalid: {}", error)
            })
        }
        _ => json!({ "error": format!("Unknown tool: {}", name) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct RecordingToolHost {
        events: Mutex<Vec<(String, String)>>,
    }

    impl RecordingToolHost {
        fn new() -> Self {
            Self {
                events: Mutex::new(Vec::new()),
            }
        }

        fn recorded_events(&self) -> Vec<(String, String)> {
            self.events.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
    }

    struct VecEventSink<'a>(&'a Mutex<Vec<(String, String)>>);

    impl<'a> arunika_contracts::EventSink for VecEventSink<'a> {
        fn emit(&self, directory: &str, event_type: &str, _properties: Value) {
            self.0
                .lock()
                .unwrap()
                .push((directory.to_string(), event_type.to_string()));
        }
    }

    impl ToolHost for RecordingToolHost {
        fn event_sink(&self) -> &dyn arunika_contracts::EventSink {
            let leaked: &'static Mutex<Vec<(String, String)>> =
                unsafe { &*(&self.events as *const Mutex<Vec<(String, String)>>) };
            let sink = Box::new(VecEventSink(leaked));
            Box::leak(sink)
        }
    }

    #[tokio::test]
    async fn tool_runtime_instances_isolate_injected_hosts() {
        let host_a = Arc::new(RecordingToolHost::new());
        let host_b = Arc::new(RecordingToolHost::new());
        let rt_a = ToolRuntime::new(host_a.clone());
        let rt_b = ToolRuntime::new(host_b.clone());

        let ws_a = std::env::temp_dir().join("arunika_tool_iso_a");
        let ws_b = std::env::temp_dir().join("arunika_tool_iso_b");
        let _ = std::fs::create_dir_all(&ws_a);
        let _ = std::fs::create_dir_all(&ws_b);

        rt_a.host().event_sink().emit("dir_a", "tool.a", json!({}));
        rt_b.host().event_sink().emit("dir_b", "tool.b", json!({}));

        assert_eq!(host_a.recorded_events(), vec![("dir_a".to_string(), "tool.a".to_string())]);
        assert_eq!(host_b.recorded_events(), vec![("dir_b".to_string(), "tool.b".to_string())]);

        let ocr_err = rt_a.run_native_ocr(&ws_a.join("missing.png"));
        assert!(ocr_err.is_err());
        assert!(rt_a.available_skills_block(&ws_a.to_string_lossy()).is_none());

        let _ = std::fs::remove_dir_all(&ws_a);
        let _ = std::fs::remove_dir_all(&ws_b);
    }

    #[tokio::test]
    async fn word_ir_emits_file_edited_when_writing_output_path() {
        let host = Arc::new(RecordingToolHost::new());
        let ws = std::env::temp_dir().join(format!("arunika_word_evt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(&ws).unwrap();
        let ws_str = ws.to_string_lossy().to_string();

        let args = json!({
            "id": "doc_test_1",
            "mode": "create",
            "title": "Surat",
            "ops": [{ "op": "append_paragraph", "text": "Halo" }],
            "output_path": "Surat.docx"
        });
        let res = execute_tool_call(host.as_ref(), "ses_test", "msg_1", "call_1", "word_ir", &args, &ws_str).await;
        assert_eq!(res.get("ok").and_then(|v| v.as_bool()), Some(true), "{res}");
        assert!(ws.join("Surat.docx").exists());
        assert_eq!(
            host.recorded_events(),
            vec![(ws_str, "file.edited".to_string())]
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn invalid_tool_fallback_and_case_insensitive_name_resolution() {
        let rt = ToolRuntime::new(Arc::new(RecordingToolHost::new()));
        assert_eq!(rt.resolve_tool_name("Read"), "read");
        assert_eq!(rt.resolve_tool_name("NOT_A_TOOL"), "NOT_A_TOOL");
        assert!(build_tool_definitions()
            .iter()
            .any(|d| d.pointer("/function/name").and_then(|v| v.as_str()) == Some("invalid")));
        let out = execute_tool_call(
            rt.host(),
            "s",
            "m",
            "c",
            "invalid",
            &json!({ "tool": "read", "error": "bad json" }),
            ".",
        )
        .await;
        assert_eq!(out["tool"], "read");
        assert_eq!(
            out["error"],
            "The arguments provided to the tool are invalid: bad json"
        );
    }

    #[test]
    fn a7_detect_bash_external_paths_table() {
        let ws = "/workspace/project";
        let must_flag = [
            "cat $HOME/.ssh/id_rsa",
            "cat ${HOME}/secret.txt",
            "type %USERPROFILE%\\secrets.txt",
            "Get-Content $env:USERPROFILE\\a.txt",
            "ls ~",
            "cat ~/.bashrc",
            "type \\\\server\\share\\file.txt",
            "cat //server/share/file.txt",
            "echo x>/etc/passwd",
            "echo x>>/etc/hosts",
            "cat a|/etc/something",
            "ls;cat /etc/hosts",
            "cmd --file=/etc/passwd",
            "dd if=a of=/etc/x",
            "cat --out=\"C:\\Windows\\System32\\x\"",
            "cat ../secret.txt",
            "cat ../../etc/passwd",
        ];
        for cmd in must_flag {
            let hits = detect_bash_external_paths(ws, cmd, None);
            assert!(!hits.is_empty(), "expected external path flagged for: {cmd}");
        }

        let must_allow = [
            "ls",
            "ls -la",
            "cargo build",
            "cargo test -p arunika-grid",
            "echo hello world",
            "git status -sb",
            "curl https://example.com/api",
            "curl http://localhost:4096/health",
        ];
        for cmd in must_allow {
            let hits = detect_bash_external_paths(ws, cmd, None);
            assert!(hits.is_empty(), "unexpected external path flagged for: {cmd} -> {hits:?}");
        }
    }
}
