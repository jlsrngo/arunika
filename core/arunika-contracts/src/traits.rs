use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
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

#[derive(Default, Clone, Copy)]
pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn emit(&self, _directory: &str, _event_type: &str, _properties: Value) {}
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
    fn mcp_instructions_block(&self, _workspace_dir: &str) -> Option<String> {
        None
    }
    fn list_mcp_prompts<'a>(&'a self, _workspace_dir: &'a str) -> BoxFuture<'a, Vec<Value>> {
        Box::pin(async { Vec::new() })
    }
    fn get_mcp_prompt<'a>(
        &'a self,
        _workspace_dir: &'a str,
        _server: String,
        _prompt: String,
        _arguments: Value,
    ) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async { Err("MCP prompts not available".to_string()) })
    }
    fn resolve_tool_name(&self, name: &str) -> String {
        name.to_string()
    }
    fn run_plugin_hook<'a>(
        &'a self,
        _workspace_dir: &'a str,
        _hook: &'a str,
        _input: Value,
        output: Value,
    ) -> BoxFuture<'a, Value> {
        Box::pin(async move { output })
    }
    fn run_native_ocr(&self, _image_path: &Path) -> Result<String, String> {
        Err("Native OCR not available".to_string())
    }
    fn normalize_image_data_url(&self, data_url: &str) -> Result<String, String> {
        Ok(data_url.to_string())
    }
    fn execute<'a>(
        &'a self,
        ctx: ToolExecutionContext,
        name: &'a str,
        args: &'a Value,
    ) -> BoxFuture<'a, Value>;
}

pub trait SessionStoreAccess: Send + Sync {
    fn with_session_store(&self, f: &mut dyn FnMut(&mut SessionStoreData));
    fn save_session_store(&self, store: &SessionStoreData);
    fn set_active_run(&self, session_id: &str, running: bool);
    fn is_active_run(&self, session_id: &str) -> bool;
}

pub trait WorkspaceContextAccess: Send + Sync {
    fn active_knowledge(&self, workspace_dir: &str) -> Vec<Value>;
    fn workspace_documents_block(&self, workspace_dir: &str) -> Option<String>;
    fn collect_files_recursive(&self, dir: &Path, base: &Path, max_files: usize) -> Vec<PathBuf>;
    fn active_workspace_root(&self) -> Option<String>;
    fn open_loopback_ports<'a>(
        &'a self,
        ports: &'a [u16],
        timeout: std::time::Duration,
    ) -> BoxFuture<'a, Vec<u16>>;
}

pub trait DocumentHostAccess: Send + Sync {
    fn capture_baseline_before_write(&self, workspace_dir: &str, file: &str);
    fn record_document_change(&self, workspace_dir: &str, file: &str, before: &str, after: &str);
    fn validate_cell_updates(&self, cells: &[(String, String)]) -> Result<(), Vec<String>>;
}

pub trait QuestionAccess: Send + Sync {
    fn ask_question<'a>(
        &'a self,
        session_id: &'a str,
        assistant_msg_id: &'a str,
        call_id: &'a str,
        questions: Vec<Value>,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Value>;
}

pub trait MessagingConfigAccess: Send + Sync {
    fn read_messaging_config(&self) -> Value;
    fn write_messaging_config(&self, cfg: &Value);
}

pub trait ToolHost: Send + Sync {
    fn event_sink(&self) -> &dyn EventSink {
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
        json!({})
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

pub trait LlmHostContext: Send + Sync {
    fn event_sink(&self) -> &dyn EventSink {
        &NoopEventSink
    }
    fn active_knowledge(&self, _workspace_dir: &str) -> Vec<Value> {
        Vec::new()
    }
    fn workspace_documents_block(&self, _workspace_dir: &str) -> Option<String> {
        None
    }
    fn available_skills_block(&self, _workspace_dir: &str) -> Option<String> {
        None
    }
    fn run_native_ocr(&self, _image_path: &Path) -> Result<String, String> {
        Err("Native OCR not available".to_string())
    }
    fn open_loopback_ports<'a>(
        &'a self,
        _ports: &'a [u16],
        _timeout: std::time::Duration,
    ) -> BoxFuture<'a, Vec<u16>> {
        Box::pin(async { Vec::new() })
    }
    fn collect_files_recursive(&self, _dir: &Path, _base: &Path, _max_files: usize) -> Vec<PathBuf> {
        Vec::new()
    }
    fn active_workspace_root(&self) -> Option<String> {
        None
    }
    fn with_session_store(&self, f: &mut dyn FnMut(&mut SessionStoreData)) {
        let mut empty = SessionStoreData::default();
        f(&mut empty);
    }
    fn save_session_store(&self, _store: &SessionStoreData) {}
    fn set_active_run(&self, _session_id: &str, _running: bool) {}
    fn is_active_run(&self, _session_id: &str) -> bool {
        false
    }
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

impl<T: LlmHostContext + ?Sized> SessionStoreAccess for T {
    fn with_session_store(&self, f: &mut dyn FnMut(&mut SessionStoreData)) {
        LlmHostContext::with_session_store(self, f);
    }
    fn save_session_store(&self, store: &SessionStoreData) {
        LlmHostContext::save_session_store(self, store);
    }
    fn set_active_run(&self, session_id: &str, running: bool) {
        LlmHostContext::set_active_run(self, session_id, running);
    }
    fn is_active_run(&self, session_id: &str) -> bool {
        LlmHostContext::is_active_run(self, session_id)
    }
}

impl<T: LlmHostContext + ?Sized> WorkspaceContextAccess for T {
    fn active_knowledge(&self, workspace_dir: &str) -> Vec<Value> {
        LlmHostContext::active_knowledge(self, workspace_dir)
    }
    fn workspace_documents_block(&self, workspace_dir: &str) -> Option<String> {
        LlmHostContext::workspace_documents_block(self, workspace_dir)
    }
    fn collect_files_recursive(&self, dir: &Path, base: &Path, max_files: usize) -> Vec<PathBuf> {
        LlmHostContext::collect_files_recursive(self, dir, base, max_files)
    }
    fn active_workspace_root(&self) -> Option<String> {
        LlmHostContext::active_workspace_root(self)
    }
    fn open_loopback_ports<'a>(
        &'a self,
        ports: &'a [u16],
        timeout: std::time::Duration,
    ) -> BoxFuture<'a, Vec<u16>> {
        LlmHostContext::open_loopback_ports(self, ports, timeout)
    }
}

impl<T: ToolHost + ?Sized> DocumentHostAccess for T {
    fn capture_baseline_before_write(&self, workspace_dir: &str, file: &str) {
        ToolHost::capture_baseline_before_write(self, workspace_dir, file);
    }
    fn record_document_change(&self, workspace_dir: &str, file: &str, before: &str, after: &str) {
        ToolHost::record_document_change(self, workspace_dir, file, before, after);
    }
    fn validate_cell_updates(&self, cells: &[(String, String)]) -> Result<(), Vec<String>> {
        ToolHost::validate_cell_updates(self, cells)
    }
}

impl<T: ToolHost + ?Sized> QuestionAccess for T {
    fn ask_question<'a>(
        &'a self,
        session_id: &'a str,
        assistant_msg_id: &'a str,
        call_id: &'a str,
        questions: Vec<Value>,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Value> {
        ToolHost::ask_question(self, session_id, assistant_msg_id, call_id, questions, workspace_dir)
    }
}

impl<T: ToolHost + ?Sized> MessagingConfigAccess for T {
    fn read_messaging_config(&self) -> Value {
        ToolHost::read_messaging_config(self)
    }
    fn write_messaging_config(&self, cfg: &Value) {
        ToolHost::write_messaging_config(self, cfg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn noop_waker() -> Waker {
        fn no_op(_: *const ()) {}
        fn clone(ptr: *const ()) -> RawWaker {
            RawWaker::new(ptr, &VTABLE)
        }
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, no_op, no_op, no_op);
        unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) }
    }

    struct MinimalToolHost;
    impl ToolHost for MinimalToolHost {}

    struct MinimalLlmHost;
    impl LlmHostContext for MinimalLlmHost {}

    #[test]
    fn minimal_hosts_satisfy_capability_contracts() {
        let th = MinimalToolHost;
        let doc: &dyn DocumentHostAccess = &th;
        assert!(doc.validate_cell_updates(&[]).is_ok());
        assert_eq!(MessagingConfigAccess::read_messaging_config(&th), json!({}));

        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut fut = QuestionAccess::ask_question(&th, "s", "m", "c", vec![], "");
        assert_eq!(fut.as_mut().poll(&mut cx), Poll::Ready(Value::Null));

        let lh = MinimalLlmHost;
        let ws: &dyn WorkspaceContextAccess = &lh;
        assert!(ws.active_knowledge("").is_empty());
        assert!(ws.workspace_documents_block("").is_none());
        let ss: &dyn SessionStoreAccess = &lh;
        assert!(!ss.is_active_run("s1"));
    }
}
