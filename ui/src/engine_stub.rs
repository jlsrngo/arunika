use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub mod perf {
    pub fn log_dir() -> std::path::PathBuf {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                return std::path::PathBuf::from(local).join("Arunika");
            }
        }
        std::env::temp_dir().join("Arunika")
    }
    pub fn install_panic_hook() {}
    pub fn enable_perf_logging() {}
    pub fn is_perf_enabled() -> bool {
        false
    }
    pub fn record_metric(_label: &str, _ms: f64, _note: Option<&str>) {}
    pub fn timed<F, R>(_label: &str, f: F) -> R
    where
        F: FnOnce() -> R,
    {
        f()
    }
}

pub mod paths {
    use super::*;
    pub fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
    pub fn now_iso() -> String {
        format!("{}Z", now_ms())
    }
}

pub mod permission {
    use super::*;
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct PermissionRule {
        pub permission: String,
        pub pattern: String,
        pub action: String,
    }
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct PermissionRequest {
        pub id: String,
        pub session_id: String,
        pub permission: String,
        pub patterns: Vec<String>,
        pub metadata: Value,
        pub always: Vec<String>,
        pub tool: Option<Value>,
    }
}

pub mod files {
    use super::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub enum WriteOrigin {
        User,
        #[default]
        Agent,
    }
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct CheckpointOutcome {
        pub path: String,
        pub origin: String,
        pub checkpointed: bool,
        pub had_pending_agent_change: bool,
        pub undo_snapshot: Option<String>,
        pub skipped_large: bool,
    }
    #[derive(Debug, Clone, Default, Serialize)]
    pub struct WorkspaceDiffReport {
        pub items: Vec<Value>,
        pub truncated: bool,
        pub skipped_large: usize,
        pub skipped_over_cap: usize,
        pub scanned_files: usize,
        pub max_files: usize,
        pub max_file_bytes: u64,
        pub reason: Option<String>,
    }
}

pub mod diff {
    pub mod line_diff {
        use serde::{Deserialize, Serialize};
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub struct DiffLine {
            #[serde(rename = "type")]
            pub kind: String,
            #[serde(rename = "oldLineNumber", skip_serializing_if = "Option::is_none")]
            pub old_line_number: Option<usize>,
            #[serde(rename = "newLineNumber", skip_serializing_if = "Option::is_none")]
            pub new_line_number: Option<usize>,
            pub content: String,
        }
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub struct SideBySideDiffCell {
            #[serde(rename = "lineNumber", skip_serializing_if = "Option::is_none")]
            pub line_number: Option<usize>,
            pub content: String,
            #[serde(rename = "type")]
            pub kind: String,
        }
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub struct SideBySideDiffRow {
            pub id: String,
            pub left: SideBySideDiffCell,
            pub right: SideBySideDiffCell,
        }
        pub fn compute_line_diff(old_text: &str, new_text: &str) -> Vec<DiffLine> {
            let mut out = Vec::new();
            for (i, line) in old_text.lines().enumerate() {
                out.push(DiffLine {
                    kind: "deleted".to_string(),
                    old_line_number: Some(i + 1),
                    new_line_number: None,
                    content: line.to_string(),
                });
            }
            for (i, line) in new_text.lines().enumerate() {
                out.push(DiffLine {
                    kind: "added".to_string(),
                    old_line_number: None,
                    new_line_number: Some(i + 1),
                    content: line.to_string(),
                });
            }
            out
        }
        pub fn compute_side_by_side_diff(lines: &[DiffLine]) -> Vec<SideBySideDiffRow> {
            let deleted: Vec<&DiffLine> = lines.iter().filter(|l| l.kind == "deleted").collect();
            let added: Vec<&DiffLine> = lines.iter().filter(|l| l.kind == "added").collect();
            let max_len = deleted.len().max(added.len());
            (0..max_len)
                .map(|i| {
                    let l = deleted.get(i).copied();
                    let r = added.get(i).copied();
                    SideBySideDiffRow {
                        id: format!("row-{i}"),
                        left: SideBySideDiffCell {
                            line_number: l.and_then(|x| x.old_line_number),
                            content: l.map(|x| x.content.clone()).unwrap_or_default(),
                            kind: l.map(|x| x.kind.clone()).unwrap_or_else(|| "empty".to_string()),
                        },
                        right: SideBySideDiffCell {
                            line_number: r.and_then(|x| x.new_line_number),
                            content: r.map(|x| x.content.clone()).unwrap_or_default(),
                            kind: r.map(|x| x.kind.clone()).unwrap_or_else(|| "empty".to_string()),
                        },
                    }
                })
                .collect()
        }
    }
}

pub mod api {
    use super::*;
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct CreateSessionOptions {
        pub directory: Option<String>,
        pub title: Option<String>,
        pub agent: Option<String>,
        pub model: Option<Value>,
        pub permissions: Vec<permission::PermissionRule>,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SendPromptOptions {
        pub session_id: String,
        pub directory: Option<String>,
        pub text: String,
        pub agent: Option<String>,
        pub files: Option<Value>,
    }
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct SessionMessagesPage {
        pub data: Vec<Value>,
        pub total: usize,
        pub next_cursor: Option<String>,
    }
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct CommandInfo {
        pub name: String,
        pub description: Option<String>,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TextSearchMatch {
        pub path: String,
        pub line_number: usize,
        pub line_text: String,
    }
}

pub struct EngineRuntime;

impl EngineRuntime {
    pub fn shared() -> Arc<Self> {
        Arc::new(Self)
    }
    pub fn in_memory() -> Arc<Self> {
        Arc::new(Self)
    }
    pub fn active_workspace_root(&self) -> Option<String> {
        None
    }
    pub fn set_active_workspace_root(&self, _dir: &str) -> String {
        String::new()
    }
    pub fn clear_active_workspace_root(&self) {}
    pub fn default_model_ref(&self) -> Value {
        json!({ "providerID": "stub", "id": "no-engine" })
    }
    pub fn list_sessions(&self, _dir: Option<&str>, _limit: usize) -> Vec<Value> {
        Vec::new()
    }
    pub fn get_session(&self, _id: &str) -> Option<Value> {
        None
    }
    pub fn create_session(&self, opts: api::CreateSessionOptions) -> Value {
        json!({
            "id": format!("ses_stub_{}", paths::now_ms()),
            "title": opts.title.unwrap_or_else(|| "Stub Session".to_string()),
            "directory": opts.directory.unwrap_or_default()
        })
    }
    pub fn delete_session(&self, _id: &str) {}
    pub fn delete_sessions(&self, _ids: &[String]) -> usize {
        0
    }
    pub fn rename_session(&self, id: &str, title: &str) -> Option<Value> {
        Some(json!({ "id": id, "title": title }))
    }
    pub fn fork_session(&self, id: &str, _message_id: Option<&str>) -> Option<Value> {
        Some(json!({ "id": format!("{}_fork", id), "title": "Forked Chat" }))
    }
    pub fn revert_session(&self, id: &str, _message_id: &str) -> Option<Value> {
        Some(json!({ "id": id }))
    }
    pub fn unrevert_session(&self, id: &str) -> Option<Value> {
        Some(json!({ "id": id }))
    }
    pub fn delete_message(&self, id: &str, _message_id: &str) -> Option<Value> {
        Some(json!({ "id": id }))
    }
    pub fn get_session_todos(&self, _id: &str) -> Vec<Value> {
        Vec::new()
    }
    pub fn get_session_diffs(&self, _id: &str, _fallback_dir: Option<&str>) -> Vec<Value> {
        Vec::new()
    }
    pub fn active_run_ids(&self) -> Vec<String> {
        Vec::new()
    }
    pub fn abort_session(&self, _id: &str) {}
    pub fn switch_session_model(&self, _id: &str, model: Value) -> Result<Value, String> {
        Ok(model)
    }
    pub async fn summarize_session(&self, _id: &str, _body: Value) -> Result<Value, String> {
        Ok(json!({ "ok": true }))
    }
    pub fn enqueue_session_inbox(
        &self,
        _id: &str,
        _text: &str,
        _delivery: &str,
    ) -> Result<Value, String> {
        Ok(json!({ "ok": true }))
    }
    pub fn list_session_messages(
        &self,
        _id: &str,
        _ui_mapped: bool,
        _desc_order: bool,
        _offset: usize,
        _limit: usize,
    ) -> api::SessionMessagesPage {
        api::SessionMessagesPage::default()
    }
    pub fn get_session_canvases(&self, _id: &str) -> (Vec<Value>, Vec<Value>) {
        (Vec::new(), Vec::new())
    }
    pub fn list_pending_permissions(&self) -> Vec<permission::PermissionRequest> {
        Vec::new()
    }
    pub fn reply_permission(&self, _id: &str, _reply: &str, _message: Option<&str>) {}
    pub fn list_pending_questions(&self, _id: Option<&str>) -> Vec<Value> {
        Vec::new()
    }
    pub fn reply_question(&self, _id: &str, _answers: Vec<Vec<String>>) {}
    pub fn reject_question(&self, _id: &str) {}
    pub async fn list_commands(&self, _workspace: &str) -> Vec<api::CommandInfo> {
        Vec::new()
    }
    pub async fn send_prompt(&self, _opts: api::SendPromptOptions) -> Result<Value, String> {
        Ok(json!({ "ok": true, "stub": true }))
    }
    pub fn read_settings(&self) -> Value {
        json!({})
    }
    pub fn patch_settings(&self, patch: &Value) -> Value {
        patch.clone()
    }
    pub fn folder_tree(&self, _dir: &str) -> Result<Vec<Value>, String> {
        Ok(Vec::new())
    }
    pub fn read_file(&self, _base: &Path, _path: &str) -> Result<Value, String> {
        Ok(json!({ "content": "" }))
    }
    pub fn write_file(&self, _base: &Path, path: &str, _bytes: &[u8]) -> Result<String, String> {
        Ok(path.to_string())
    }
    pub fn schedule_graph_refresh(&self, _workspace_dir: &str) {}
    pub fn write_file_with_origin(
        &self,
        _base: &Path,
        path: &str,
        _bytes: &[u8],
        origin: files::WriteOrigin,
    ) -> Result<files::CheckpointOutcome, String> {
        Ok(files::CheckpointOutcome {
            path: path.to_string(),
            origin: if origin == files::WriteOrigin::User {
                "user_save".to_string()
            } else {
                "agent".to_string()
            },
            checkpointed: origin == files::WriteOrigin::User,
            had_pending_agent_change: false,
            undo_snapshot: None,
            skipped_large: false,
        })
    }
    pub fn undo_checkpoint(
        &self,
        _base: &Path,
        path: &str,
        _undo_snapshot: Option<&str>,
    ) -> Result<String, String> {
        Ok(path.to_string())
    }
    pub fn create_directory(&self, _base: &Path, path: &str) -> Result<String, String> {
        Ok(path.to_string())
    }
    pub fn rename_workspace_path(
        &self,
        _base: &Path,
        _old: &str,
        new_name: &str,
    ) -> Result<String, String> {
        Ok(new_name.to_string())
    }
    pub fn delete_workspace_path(&self, _base: &Path, _path: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn find_files(&self, _base: &Path, _query: &str, _limit: usize) -> Vec<String> {
        Vec::new()
    }
    pub fn find_text(
        &self,
        _base: &Path,
        _query: &str,
        _case_sensitive: bool,
        _limit: usize,
    ) -> Vec<api::TextSearchMatch> {
        Vec::new()
    }
    pub fn compute_workspace_diffs(&self, _base: &Path) -> files::WorkspaceDiffReport {
        files::WorkspaceDiffReport::default()
    }
    pub fn revert_workspace_file(
        &self,
        _base: &Path,
        path: &str,
        _fallback_before: Option<&str>,
    ) -> (String, bool) {
        (path.to_string(), false)
    }
    pub fn accept_workspace_file(
        &self,
        _base: &Path,
        path: &str,
        _content: Option<&str>,
    ) -> String {
        path.to_string()
    }
}
