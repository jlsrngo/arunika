pub mod arunika;
pub mod bridge;
pub mod cred_store;
pub mod provider;
pub mod session;

use arunika_contracts::{LlmHostContext, SessionStoreData, ToolExecutor};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct LlmRuntime {
    pub host: Arc<dyn LlmHostContext>,
    pub tools: Arc<dyn ToolExecutor>,
    pub(crate) bg_compactions: Mutex<HashMap<String, tokio::task::JoinHandle<Option<String>>>>,
}

impl LlmRuntime {
    pub fn new(host: Arc<dyn LlmHostContext>, tools: Arc<dyn ToolExecutor>) -> Self {
        Self {
            host,
            tools,
            bg_compactions: Mutex::new(HashMap::new()),
        }
    }

    pub fn host(&self) -> &dyn LlmHostContext {
        self.host.as_ref()
    }

    pub fn tools(&self) -> &dyn ToolExecutor {
        self.tools.as_ref()
    }

    pub fn emit_event(&self, directory: &str, event_type: &str, properties: Value) {
        self.host.event_sink().emit(directory, event_type, properties);
    }

    pub fn with_store<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut SessionStoreData) -> R,
    {
        let mut f_opt = Some(f);
        let mut res: Option<R> = None;
        self.host.with_session_store(&mut |store| {
            if let Some(func) = f_opt.take() {
                res = Some(func(store));
            }
        });
        res.expect("with_session_store must invoke callback once")
    }

    pub fn save_store(&self, store: &SessionStoreData) {
        self.host.save_session_store(store);
    }

    pub fn set_active_run(&self, session_id: &str, running: bool) {
        self.host.set_active_run(session_id, running);
    }

    pub fn is_active_run(&self, session_id: &str) -> bool {
        self.host.is_active_run(session_id)
    }

    pub fn default_model_ref(&self) -> Value {
        session::model::default_model_ref_with(self)
    }

    pub fn abort_session(&self, session_id: &str) {
        self.set_active_run(session_id, false);
    }

    pub fn get_living_memory_for_workspace(&self, workspace_dir: &str) -> String {
        arunika::memory::get_living_memory_for_workspace_with(self.host(), workspace_dir)
    }

    pub fn synthesize_living_memory(&self, workspace_dir: &str) -> String {
        arunika::memory::synthesize_living_memory_with(self.host(), workspace_dir)
    }

    pub fn snapshot_inflight_recoveries(&self) -> Vec<session::agent_turn::PendingRecovery> {
        session::agent_turn::snapshot_inflight_recoveries(self)
    }

    pub async fn execute_inflight_recoveries(
        self: &Arc<Self>,
        to_recover: Vec<session::agent_turn::PendingRecovery>,
    ) {
        session::agent_turn::execute_inflight_recoveries(self.clone(), to_recover).await;
    }

    pub async fn recover_inflight_sessions(self: &Arc<Self>) {
        session::agent_turn::recover_inflight_sessions(self.clone()).await;
    }

    pub async fn run_agent_turn(
        self: &Arc<Self>,
        session_id: &str,
        workspace_dir: &str,
        provider_id: &str,
        model_id: &str,
        agent_name: &str,
        history: &[Value],
        prompt_text: &str,
        files: Option<&Value>,
    ) {
        session::agent_turn::run_agent_turn(
            self.clone(),
            session_id,
            workspace_dir,
            provider_id,
            model_id,
            agent_name,
            history,
            prompt_text,
            files,
        )
        .await;
    }

    pub async fn run_session_prompt_sync(
        self: &Arc<Self>,
        session_id: &str,
        workspace_dir: &str,
        prompt_text: &str,
        user_tag: Option<&str>,
    ) -> String {
        session::prompt::run_session_prompt_sync(self, session_id, workspace_dir, prompt_text, user_tag).await
    }

    pub async fn run_direct_prompt(
        self: &Arc<Self>,
        workspace_dir: &str,
        prompt_text: &str,
    ) -> String {
        session::prompt::run_direct_prompt(self, workspace_dir, prompt_text).await
    }
}

#[cfg(test)]
mod runtime_isolation_tests {
    use super::*;
    use arunika_contracts::{BoxFuture, EventSink, LlmHostContext, SessionStoreData, ToolExecutionContext, ToolExecutor};
    use serde_json::json;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    struct MockEventSink {
        events: Mutex<Vec<(String, String, Value)>>,
    }

    impl MockEventSink {
        fn new() -> Self {
            Self {
                events: Mutex::new(Vec::new()),
            }
        }
    }

    impl EventSink for MockEventSink {
        fn emit(&self, directory: &str, event_type: &str, properties: Value) {
            self.events
                .lock()
                .unwrap()
                .push((directory.to_string(), event_type.to_string(), properties));
        }
    }

    struct MockLlmHost {
        sink: MockEventSink,
        store: Mutex<SessionStoreData>,
        runs: Mutex<HashMap<String, bool>>,
    }

    impl MockLlmHost {
        fn new() -> Self {
            Self {
                sink: MockEventSink::new(),
                store: Mutex::new(SessionStoreData::default()),
                runs: Mutex::new(HashMap::new()),
            }
        }
    }

    impl LlmHostContext for MockLlmHost {
        fn event_sink(&self) -> &dyn EventSink {
            &self.sink
        }
        fn active_knowledge(&self, _workspace_dir: &str) -> Vec<Value> {
            Vec::new()
        }
        fn workspace_documents_block(&self, _workspace_dir: &str) -> Option<String> {
            None
        }
        fn run_native_ocr(&self, _image_path: &Path) -> Result<String, String> {
            Err("mock".to_string())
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
            let mut g = self.store.lock().unwrap();
            f(&mut g);
        }
        fn save_session_store(&self, _store: &SessionStoreData) {}
        fn set_active_run(&self, session_id: &str, running: bool) {
            let mut g = self.runs.lock().unwrap();
            if running {
                g.insert(session_id.to_string(), true);
            } else {
                g.remove(session_id);
            }
        }
        fn is_active_run(&self, session_id: &str) -> bool {
            self.runs.lock().unwrap().get(session_id).copied().unwrap_or(false)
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

    struct MockToolExecutor {
        skills_text: Option<String>,
    }

    impl ToolExecutor for MockToolExecutor {
        fn tool_definitions(&self) -> Vec<Value> {
            Vec::new()
        }
        fn repair_tool_args(&self, raw: &str) -> Result<Value, String> {
            serde_json::from_str(raw).map_err(|e| e.to_string())
        }
        fn bound_output(&self, _tool_name: &str, output: &str) -> (String, bool) {
            (output.to_string(), false)
        }
        fn available_skills_block(&self, _workspace_dir: &str) -> Option<String> {
            self.skills_text.clone()
        }
        fn execute<'a>(
            &'a self,
            _ctx: ToolExecutionContext,
            name: &'a str,
            _args: &'a Value,
        ) -> BoxFuture<'a, Value> {
            let tool = name.to_string();
            Box::pin(async move { json!({ "mockTool": tool }) })
        }
    }

    #[test]
    fn llm_runtime_instances_are_independent_without_globals() {
        let rt_a = Arc::new(LlmRuntime::new(
            Arc::new(MockLlmHost::new()),
            Arc::new(MockToolExecutor {
                skills_text: Some("skills_a".to_string()),
            }),
        ));
        let rt_b = Arc::new(LlmRuntime::new(
            Arc::new(MockLlmHost::new()),
            Arc::new(MockToolExecutor {
                skills_text: Some("skills_b".to_string()),
            }),
        ));

        rt_a.set_active_run("ses_1", true);
        assert!(rt_a.is_active_run("ses_1"));
        assert!(!rt_b.is_active_run("ses_1"));

        rt_a.with_store(|s| {
            s.sessions.insert("ses_1".to_string(), json!({ "id": "ses_1" }));
        });
        assert!(rt_b.with_store(|s| s.sessions.is_empty()));

        rt_a.emit_event("ws_a", "session.updated", json!({ "id": "ses_1" }));
        assert_eq!(rt_a.tools().available_skills_block("").as_deref(), Some("skills_a"));
        assert_eq!(rt_b.tools().available_skills_block("").as_deref(), Some("skills_b"));
    }
}
