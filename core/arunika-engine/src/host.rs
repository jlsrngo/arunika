use crate::permission::EnginePermissionState;
use crate::question::EngineQuestionState;
use crate::session::session::EngineSessionState;
use arunika_contracts::{BoxFuture, EventSink, LlmHostContext, SessionStoreData, ToolExecutor, ToolHost};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct EngineEventSink {
    session_state: Option<Arc<EngineSessionState>>,
}

impl EngineEventSink {
    pub fn with_state(session_state: Arc<EngineSessionState>) -> Self {
        Self {
            session_state: Some(session_state),
        }
    }
}

impl EventSink for EngineEventSink {
    fn emit(&self, directory: &str, event_type: &str, properties: Value) {
        if let Some(ref state) = self.session_state {
            crate::session::message::emit_event_on(state.event_sender(), directory, event_type, properties);
        } else {
            crate::session::message::emit_event(directory, event_type, properties);
        }
    }
}

pub struct EngineToolHost {
    events: Arc<dyn EventSink>,
    session_state: Arc<EngineSessionState>,
    permissions: Arc<EnginePermissionState>,
    questions: Arc<EngineQuestionState>,
}

impl EngineToolHost {
    pub fn new(events: Arc<dyn EventSink>) -> Self {
        Self::with_states(
            events,
            EngineSessionState::shared().clone(),
            EnginePermissionState::shared().clone(),
            EngineQuestionState::shared().clone(),
        )
    }

    pub fn with_states(
        events: Arc<dyn EventSink>,
        session_state: Arc<EngineSessionState>,
        permissions: Arc<EnginePermissionState>,
        questions: Arc<EngineQuestionState>,
    ) -> Self {
        Self {
            events,
            session_state,
            permissions,
            questions,
        }
    }
}

impl Default for EngineToolHost {
    fn default() -> Self {
        Self::new(Arc::new(EngineEventSink::default()))
    }
}

impl ToolHost for EngineToolHost {
    fn event_sink(&self) -> &dyn EventSink {
        self.events.as_ref()
    }

    fn capture_baseline_before_write(&self, workspace_dir: &str, file: &str) {
        crate::files::capture_baseline_before_write(workspace_dir, file);
    }

    fn record_document_change(&self, workspace_dir: &str, file: &str, before: &str, after: &str) {
        crate::files::record_document_change(workspace_dir, file, before, after);
    }

    fn validate_cell_updates(&self, cells: &[(String, String)]) -> Result<(), Vec<String>> {
        crate::files::formula_eval::validate_cell_updates(cells)
    }

    fn collect_files_recursive(&self, dir: &Path, base: &Path, max_files: usize) -> Vec<PathBuf> {
        let mut out = Vec::new();
        crate::files::collect_files_recursive(dir, base, &mut out, max_files);
        out
    }

    fn ask_question<'a>(
        &'a self,
        session_id: &'a str,
        assistant_msg_id: &'a str,
        call_id: &'a str,
        questions: Vec<Value>,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Value> {
        Box::pin(async move {
            self.questions
                .ask_question(
                    self.events.as_ref(),
                    session_id,
                    assistant_msg_id,
                    call_id,
                    questions,
                    workspace_dir,
                )
                .await
        })
    }

    fn read_messaging_config(&self) -> Value {
        crate::messaging::read_config()
    }

    fn write_messaging_config(&self, cfg: &Value) {
        crate::messaging::write_config(cfg);
    }

    fn ask_permission<'a>(
        &'a self,
        session_id: &'a str,
        permission: &'a str,
        patterns: Vec<String>,
        metadata: Value,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.permissions
                .ask_permission(
                    self.events.as_ref(),
                    &self.session_state,
                    session_id,
                    permission,
                    patterns,
                    metadata,
                    workspace_dir,
                )
                .await
        })
    }
}

pub struct EngineLlmHost {
    events: Arc<dyn EventSink>,
    tools: Arc<dyn ToolExecutor>,
    session_state: Arc<EngineSessionState>,
    permissions: Arc<EnginePermissionState>,
}

impl EngineLlmHost {
    pub fn new(
        events: Arc<dyn EventSink>,
        tools: Arc<dyn ToolExecutor>,
        session_state: Arc<EngineSessionState>,
    ) -> Self {
        Self::with_permissions(
            events,
            tools,
            session_state,
            Arc::new(EnginePermissionState::new()),
        )
    }

    pub fn with_permissions(
        events: Arc<dyn EventSink>,
        tools: Arc<dyn ToolExecutor>,
        session_state: Arc<EngineSessionState>,
        permissions: Arc<EnginePermissionState>,
    ) -> Self {
        Self {
            events,
            tools,
            session_state,
            permissions,
        }
    }

    pub fn with_shared_state(tools: Arc<dyn ToolExecutor>) -> Self {
        Self::with_permissions(
            Arc::new(EngineEventSink::default()),
            tools,
            EngineSessionState::shared().clone(),
            EnginePermissionState::shared().clone(),
        )
    }

    pub fn session_state(&self) -> &Arc<EngineSessionState> {
        &self.session_state
    }
}

impl LlmHostContext for EngineLlmHost {
    fn event_sink(&self) -> &dyn EventSink {
        self.events.as_ref()
    }

    fn active_knowledge(&self, workspace_dir: &str) -> Vec<Value> {
        crate::knowledge::get_active_knowledge_for_workspace(workspace_dir)
    }

    fn workspace_documents_block(&self, workspace_dir: &str) -> Option<String> {
        crate::files::doc_locator::format_workspace_documents_block(workspace_dir)
    }

    fn available_skills_block(&self, workspace_dir: &str) -> Option<String> {
        self.tools.available_skills_block(workspace_dir)
    }

    fn run_native_ocr(&self, image_path: &Path) -> Result<String, String> {
        self.tools.run_native_ocr(image_path)
    }

    fn open_loopback_ports<'a>(
        &'a self,
        ports: &'a [u16],
        timeout: std::time::Duration,
    ) -> BoxFuture<'a, Vec<u16>> {
        Box::pin(async move { crate::network::port_scanner::open_loopback_ports(ports, timeout).await })
    }

    fn collect_files_recursive(&self, dir: &Path, base: &Path, max_files: usize) -> Vec<PathBuf> {
        let mut out = Vec::new();
        crate::files::collect_files_recursive(dir, base, &mut out, max_files);
        out
    }

    fn active_workspace_root(&self) -> Option<String> {
        crate::desktop::get_active_workspace_root()
    }

    fn with_session_store(&self, f: &mut dyn FnMut(&mut SessionStoreData)) {
        self.session_state.with_store(f);
    }

    fn save_session_store(&self, store: &SessionStoreData) {
        self.session_state.save_store(store);
    }

    fn set_active_run(&self, session_id: &str, running: bool) {
        self.session_state.set_active_run(session_id, running);
    }

    fn is_active_run(&self, session_id: &str) -> bool {
        self.session_state.is_active_run(session_id)
    }

    fn ask_permission<'a>(
        &'a self,
        session_id: &'a str,
        permission: &'a str,
        patterns: Vec<String>,
        metadata: Value,
        workspace_dir: &'a str,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.permissions
                .ask_permission(
                    self.events.as_ref(),
                    &self.session_state,
                    session_id,
                    permission,
                    patterns,
                    metadata,
                    workspace_dir,
                )
                .await
        })
    }
}
