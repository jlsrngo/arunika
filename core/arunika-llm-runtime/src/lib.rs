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
        let tree_ids = self.with_store(|store| {
            let mut visited = std::collections::HashSet::new();
            let mut queue = std::collections::VecDeque::new();
            let mut order = Vec::new();
            visited.insert(session_id.to_string());
            queue.push_back(session_id.to_string());

            while let Some(cur) = queue.pop_front() {
                order.push(cur.clone());
                if let Some(sess) = store.sessions.get(&cur) {
                    if let Some(children) = sess.get("activeSubagents").and_then(|v| v.as_array()) {
                        for child in children {
                            if let Some(cid) = child.as_str() {
                                if !cid.is_empty() && visited.insert(cid.to_string()) {
                                    queue.push_back(cid.to_string());
                                }
                            }
                        }
                    }
                }
                for (sid, sess) in store.sessions.iter() {
                    if sess.get("parentID").and_then(|v| v.as_str()) == Some(cur.as_str())
                        && visited.insert(sid.clone())
                    {
                        queue.push_back(sid.clone());
                    }
                }
            }

            let mut mutated = false;
            for sid in &order {
                if let Some(sess) = store.sessions.get_mut(sid) {
                    if let Some(obj) = sess.as_object_mut() {
                        if obj.remove("pendingSubagentWake").is_some() {
                            mutated = true;
                        }
                        if obj
                            .get("activeSubagents")
                            .and_then(|v| v.as_array())
                            .map(|a| !a.is_empty())
                            .unwrap_or(false)
                        {
                            obj.insert("activeSubagents".to_string(), serde_json::json!([]));
                            mutated = true;
                        }
                        obj.insert("spawningTools".to_string(), serde_json::json!(false));
                    }
                }
            }
            if mutated {
                self.save_store(store);
            }
            order
        });

        for sid in tree_ids {
            self.set_active_run(&sid, false);
        }
    }

    pub fn get_living_memory_for_workspace(&self, workspace_dir: &str) -> String {
        arunika::memory::get_living_memory_for_workspace_with(self.host.as_ref(), workspace_dir)
    }

    pub fn get_soul_prompt(&self) -> Option<String> {
        arunika::memory::get_soul_prompt()
    }

    pub fn get_user_memory(&self) -> Option<String> {
        arunika::memory::get_user_memory()
    }

    pub fn synthesize_living_memory(&self, workspace_dir: &str) -> String {
        arunika::memory::synthesize_living_memory_with(self.host.as_ref(), workspace_dir)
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
        fn with_session_store(&self, f: &mut dyn FnMut(&mut SessionStoreData)) {
            let mut g = self.store.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut g);
        }
        fn set_active_run(&self, session_id: &str, running: bool) {
            let mut g = self.runs.lock().unwrap_or_else(|e| e.into_inner());
            if running {
                g.insert(session_id.to_string(), true);
            } else {
                g.remove(session_id);
            }
        }
        fn is_active_run(&self, session_id: &str) -> bool {
            self.runs.lock().unwrap_or_else(|e| e.into_inner()).get(session_id).copied().unwrap_or(false)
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

    #[test]
    fn abort_session_propagates_to_descendant_subagents() {
        let rt = LlmRuntime::new(
            Arc::new(MockLlmHost::new()),
            Arc::new(MockToolExecutor { skills_text: None }),
        );
        rt.with_store(|s| {
            s.sessions.insert(
                "ses_parent".to_string(),
                json!({
                    "id": "ses_parent",
                    "activeSubagents": ["ses_child_1"],
                    "pendingSubagentWake": "stale wake"
                }),
            );
            s.sessions.insert(
                "ses_child_1".to_string(),
                json!({
                    "id": "ses_child_1",
                    "parentID": "ses_parent",
                    "activeSubagents": ["ses_grandchild_1"]
                }),
            );
            s.sessions.insert(
                "ses_grandchild_1".to_string(),
                json!({
                    "id": "ses_grandchild_1",
                    "parentID": "ses_child_1"
                }),
            );
            s.sessions.insert(
                "ses_unrelated".to_string(),
                json!({ "id": "ses_unrelated" }),
            );
        });

        rt.set_active_run("ses_parent", true);
        rt.set_active_run("ses_child_1", true);
        rt.set_active_run("ses_grandchild_1", true);
        rt.set_active_run("ses_unrelated", true);

        rt.abort_session("ses_parent");

        assert!(!rt.is_active_run("ses_parent"));
        assert!(!rt.is_active_run("ses_child_1"));
        assert!(!rt.is_active_run("ses_grandchild_1"));
        assert!(rt.is_active_run("ses_unrelated"));
        rt.with_store(|s| {
            assert!(s.sessions["ses_parent"].get("pendingSubagentWake").is_none());
            assert_eq!(s.sessions["ses_parent"]["activeSubagents"], json!([]));
        });
    }
}
