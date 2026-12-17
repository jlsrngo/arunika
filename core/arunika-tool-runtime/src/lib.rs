
pub mod bash;
pub mod doc_com;
pub mod doc_read;
pub mod edit;
pub mod glob;
pub mod governance;
pub mod grep;
pub mod image_ocr;
pub mod json_repair;
pub mod zen;
pub mod open_app;
pub mod question;
pub mod read;
pub mod reconcile;
pub mod sop;
pub mod synthesize;
pub mod telegram;
pub mod tasks;
pub mod todo;
pub mod truncator;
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

    fn repair_tool_args(&self, raw: &str) -> Result<Value, String> {
        json_repair::parse_or_repair_tool_args(raw)
    }

    fn bound_output(&self, tool_name: &str, output: &str) -> (String, bool) {
        truncator::bound_tool_output(tool_name, output)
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

pub fn should_attach_document_tools(_prompt_text: &str, _history: &[Value]) -> bool {
    true
}

pub fn build_tool_definitions() -> Vec<Value> {
    let mut defs = vec![
        open_app::open_app_tool_definition(),
        read::read_tool_definition(),
        write::write_tool_definition(),
        edit::edit_tool_definition(),
        glob::glob_tool_definition(),
        grep::grep_tool_definition(),
        todo::todo_tool_definition(),
        websearch::websearch_tool_definition(),
        question::question_tool_definition(),
        bash::bash_tool_definition(),
    ];
    defs.extend(doc_read::doc_read_tool_definitions());
    defs.push(image_ocr::image_ocr_tool_definition());
    defs.extend(doc_com::doc_com_tool_definitions());
    defs.extend(zen::zen_tool_definitions());
    defs.extend(sop::sop_tool_definitions());
    defs.extend(reconcile::reconcile_tool_definitions());
    defs.extend(synthesize::synthesize_tool_definitions());
    defs.extend(governance::governance_tool_definitions());
    defs.extend(telegram::telegram_tool_definitions());
    defs.push(tasks::tasks_tool_definition());
    defs
}

pub fn resolve_isolated_path(workspace_dir: &str, raw_file: &str) -> Result<PathBuf, String> {
    let base = Path::new(workspace_dir);
    let normalized_raw = match raw_file.trim().replace('\\', "/").to_lowercase().as_str() {
        "arunika.md"
        | ".arunika.md"
        | ".arunika/.arunika.md"
        | ".arunika/arunika.md"
        | "arunki.md"
        | ".arunika/arunki.md" => ".arunika/ARUNIKA.md",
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

pub async fn execute_tool_call(
    host: &dyn ToolHost,
    session_id: &str,
    assistant_msg_id: &str,
    call_id: &str,
    name: &str,
    arguments: &Value,
    workspace_dir: &str,
) -> Value {
    match name {
        "open_document_app" | "open_app" | "launch_app" | "open_artcraft_app" => {
            open_app::execute_open_app(host, session_id, workspace_dir, arguments)
        }
        "read" | "read_file" => read::execute_read(workspace_dir, arguments),
        "write" | "write_file" | "create_file" => {
            write::execute_write(host, session_id, workspace_dir, arguments)
        }
        "edit" | "edit_file" | "apply_patch" => {
            edit::execute_edit(host, session_id, workspace_dir, arguments)
        }
        "glob" | "list_files" | "list_directory" => glob::execute_glob(host, workspace_dir, arguments),
        "grep" | "search" | "search_files" => grep::execute_grep(host, workspace_dir, arguments),
        "todowrite" | "todo" => todo::execute_todowrite(host, session_id, workspace_dir, arguments),
        "websearch" => websearch::execute_websearch(arguments).await,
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
            doc_com::execute_doc_com(host, name, workspace_dir, arguments).await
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
        "list_sop_playbooks" | "get_sop_playbooks" | "sop_list" => {
            sop::execute_list_sop_playbooks(arguments)
        }
        "execute_sop_playbook" | "run_sop" | "run_sop_playbook" => {
            sop::execute_sop_playbook(host, session_id, workspace_dir, arguments)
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
            bash::execute_bash(host, session_id, workspace_dir, arguments).await
        }
        _ => json!({ "error": format!("Unknown tool: {}", name) }),
    }
}
