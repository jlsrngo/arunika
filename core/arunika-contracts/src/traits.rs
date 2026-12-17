use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionStoreData {
    #[serde(default)]
    pub sessions: HashMap<String, Value>,
    #[serde(default)]
    pub messages: HashMap<String, Vec<Value>>,
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait EventSink: Send + Sync {
    fn emit(&self, directory: &str, event_type: &str, properties: Value);
}

#[derive(Debug, Clone)]
pub struct ToolExecutionContext {
    pub session_id: String,
    pub assistant_msg_id: String,
    pub call_id: String,
    pub workspace_dir: String,
}

pub trait ToolExecutor: Send + Sync {
    fn tool_definitions(&self) -> Vec<Value>;
    fn active_tool_definitions(&self) -> Vec<Value> {
        self.tool_definitions()
    }
    fn active_tool_definitions_for_workspace<'a>(
        &'a self,
        _workspace_dir: &'a str,
    ) -> BoxFuture<'a, Vec<Value>> {
        Box::pin(async { self.active_tool_definitions() })
    }
    fn repair_tool_args(&self, raw: &str) -> Result<Value, String>;
    fn bound_output(&self, tool_name: &str, output: &str) -> (String, bool);
    fn available_skills_block(&self, _workspace_dir: &str) -> Option<String> {
        None
    }
    fn run_native_ocr(&self, _image_path: &Path) -> Result<String, String> {
        Err("Native OCR not available".to_string())
    }
    fn execute<'a>(
        &'a self,
        ctx: ToolExecutionContext,
        name: &'a str,
        args: &'a Value,
    ) -> BoxFuture<'a, Value>;
}

pub trait ToolHost: Send + Sync {
    fn event_sink(&self) -> &dyn EventSink;
    fn capture_baseline_before_write(&self, workspace_dir: &str, file: &str);
    fn record_document_change(&self, workspace_dir: &str, file: &str, before: &str, after: &str);
    fn validate_cell_updates(&self, cells: &[(String, String)]) -> Result<(), Vec<String>>;
    fn collect_files_recursive(&self, dir: &Path, base: &Path, max_files: usize) -> Vec<PathBuf>;
    fn ask_question<'a>(
        &'a self,
        session_id: &'a str,
        assistant_msg_id: &'a str,
        call_id: &'a str,
        questions: Vec<Value>,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Value>;
    fn read_messaging_config(&self) -> Value;
    fn write_messaging_config(&self, cfg: &Value);
    fn ask_permission<'a>(
        &'a self,
        session_id: &'a str,
        permission: &'a str,
        patterns: Vec<String>,
        metadata: Value,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Result<(), String>>;
}

pub trait LlmHostContext: Send + Sync {
    fn event_sink(&self) -> &dyn EventSink;
    fn active_knowledge(&self, workspace_dir: &str) -> Vec<Value>;
    fn workspace_documents_block(&self, workspace_dir: &str) -> Option<String>;
    fn available_skills_block(&self, _workspace_dir: &str) -> Option<String> {
        None
    }
    fn run_native_ocr(&self, image_path: &Path) -> Result<String, String>;
    fn open_loopback_ports<'a>(
        &'a self,
        ports: &'a [u16],
        timeout: std::time::Duration,
    ) -> BoxFuture<'a, Vec<u16>>;
    fn collect_files_recursive(&self, dir: &Path, base: &Path, max_files: usize) -> Vec<PathBuf>;
    fn active_workspace_root(&self) -> Option<String>;
    fn with_session_store(&self, f: &mut dyn FnMut(&mut SessionStoreData));
    fn save_session_store(&self, store: &SessionStoreData);
    fn set_active_run(&self, session_id: &str, running: bool);
    fn is_active_run(&self, session_id: &str) -> bool;
    fn ask_permission<'a>(
        &'a self,
        session_id: &'a str,
        permission: &'a str,
        patterns: Vec<String>,
        metadata: Value,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Result<(), String>>;
}
