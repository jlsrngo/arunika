use crate::desktop;
use crate::files;
use crate::paths::{gen_id, normalize_workspace_path, now_ms};
use crate::permission::PermissionRule;
use crate::provider::{read_arunika_config, write_arunika_config};
use crate::session;
use crate::EngineRuntime;
use axum::extract::Path as AxumPath;
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateSessionOptions {
    pub directory: Option<String>,
    pub title: Option<String>,
    pub agent: Option<String>,
    pub model: Option<Value>,
    pub permissions: Vec<PermissionRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendPromptOptions {
    pub session_id: String,
    pub directory: Option<String>,
    pub text: String,
    pub agent: Option<String>,
    pub files: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMessagesPage {
    pub data: Vec<Value>,
    pub total: usize,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub absolute: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextSearchMatch {
    pub path: String,
    pub line_number: usize,
    pub line_text: String,
}

pub fn merge_json_patch(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t_map), Value::Object(p_map)) => {
            for (k, v) in p_map {
                if v.is_null() {
                    t_map.remove(k);
                } else {
                    merge_json_patch(t_map.entry(k.clone()).or_insert(Value::Null), v);
                }
            }
        }
        (t, p) => {
            *t = p.clone();
        }
    }
}

async fn decode_axum_json_response(resp: Response) -> Result<Value, String> {
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 16 * 1024 * 1024)
        .await
        .map_err(|e| format!("Failed reading engine response: {e}"))?;
    let val: Value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes).to_string() }));
    if status.is_success() {
        Ok(val)
    } else {
        let err_msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Engine returned status {}", status.as_u16()));
        Err(err_msg)
    }
}

impl EngineRuntime {
    pub fn subscribe_events(&self) -> broadcast::Receiver<Value> {
        self.session_state.event_sender().subscribe()
    }

    pub fn emit_engine_event(&self, directory: &str, event_type: &str, properties: Value) {
        self.events.emit(directory, event_type, properties);
    }

    pub fn active_workspace_root(&self) -> Option<String> {
        desktop::get_active_workspace_root()
    }

    pub fn require_workspace_root(&self) -> Result<std::path::PathBuf, desktop::WorkspaceNotSet> {
        desktop::require_workspace_root()
    }

    pub fn clear_active_workspace_root(&self) {
        desktop::clear_active_workspace_root();
    }

    pub fn set_active_workspace_root(&self, dir: &str) -> String {
        desktop::set_active_workspace_root(dir);
        normalize_workspace_path(dir)
    }

    pub fn default_model_ref(&self) -> Value {
        self.llm.default_model_ref()
    }

    pub fn list_sessions(&self, directory: Option<&str>, limit: usize) -> Vec<Value> {
        let filter_dir = directory
            .map(|d| d.trim())
            .filter(|d| !d.is_empty())
            .map(|d| normalize_workspace_path(d).to_lowercase());
        let clamped_limit = limit.clamp(1, 500);

        self.session_state.with_store(|store| {
            let mut refs: Vec<&Value> = store
                .sessions
                .values()
                .filter(|s| {
                    if let Some(ref fd) = filter_dir {
                        let s_dir = s
                            .pointer("/location/directory")
                            .or_else(|| s.get("directory"))
                            .and_then(|v| v.as_str())
                            .map(|d| normalize_workspace_path(d).to_lowercase())
                            .unwrap_or_default();
                        s_dir == *fd
                    } else {
                        true
                    }
                })
                .collect();
            refs.sort_by(|a, b| {
                let ta = a
                    .pointer("/time/updated")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let tb = b
                    .pointer("/time/updated")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                tb.cmp(&ta)
            });
            if refs.len() > clamped_limit {
                refs.truncate(clamped_limit);
            }
            refs.into_iter()
                .map(|s| {
                    let mut obj = s.clone();
                    let sid = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let (msg_count, short_preview) =
                        session::stats::compute_session_stats(store.messages.get(sid));
                    obj["messageCount"] = json!(msg_count);
                    obj["lastMessagePreview"] = Value::String(short_preview);
                    obj
                })
                .collect()
        })
    }

    pub fn create_session(&self, opts: CreateSessionOptions) -> Value {
        let dir = opts
            .directory
            .as_deref()
            .map(|d| d.trim())
            .filter(|d| !d.is_empty())
            .map(normalize_workspace_path)
            .or_else(|| {
                desktop::require_workspace_root()
                    .ok()
                    .map(|p| p.to_string_lossy().to_string())
            })
            .unwrap_or_default();

        let id = gen_id("ses");
        let now = now_ms();
        let model = opts
            .model
            .filter(|v| v.is_object())
            .unwrap_or_else(|| self.llm.default_model_ref());
        let agent = opts.agent.unwrap_or_else(|| "default".to_string());
        let title = opts.title.unwrap_or_else(|| "New Session".to_string());

        let session_val = json!({
            "id": id,
            "projectID": "proj_default",
            "agent": agent,
            "model": model,
            "cost": 0,
            "tokens": {
                "input": 0,
                "output": 0,
                "reasoning": 0,
                "cache": { "read": 0, "write": 0 }
            },
            "time": {
                "created": now,
                "updated": now
            },
            "title": title,
            "directory": dir,
            "location": {
                "directory": dir
            }
        });

        self.session_state.with_store(|store| {
            store.sessions.insert(id.clone(), session_val.clone());
            store.messages.entry(id.clone()).or_default();
            self.session_state.save_store(store);
        });

        if !opts.permissions.is_empty() {
            self.permissions
                .grant_session_rules(&id, opts.permissions);
        }

        self.events
            .emit(&dir, "session.created", json!({ "session": session_val }));
        session_val
    }

    pub fn get_session(&self, session_id: &str) -> Option<Value> {
        self.session_state
            .with_store(|store| store.sessions.get(session_id).cloned())
    }

    pub fn rename_session(&self, session_id: &str, title: &str) -> Option<Value> {
        let renamed = self.session_state.with_store(|store| {
            let s = store.sessions.get_mut(session_id)?;
            s["title"] = Value::String(title.to_string());
            s["time"]["updated"] = json!(now_ms());
            let cloned = s.clone();
            self.session_state.save_store(store);
            Some(cloned)
        })?;
        let dir = renamed
            .get("directory")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        self.events.emit(
            &dir,
            "session.updated",
            json!({
                "sessionID": session_id,
                "title": title,
                "session": renamed,
            }),
        );
        Some(renamed)
    }

    pub fn delete_session(&self, session_id: &str) {
        self.permissions.clear_session_rules(session_id);
        self.session_state.with_store(|store| {
            store.sessions.remove(session_id);
            store.messages.remove(session_id);
            self.session_state.save_store(store);
        });
    }

    pub fn delete_sessions(&self, session_ids: &[String]) -> usize {
        if session_ids.is_empty() {
            return 0;
        }
        for sid in session_ids {
            self.permissions.clear_session_rules(sid);
        }
        self.session_state.with_store(|store| {
            let mut removed = 0usize;
            for sid in session_ids {
                let had_sess = store.sessions.remove(sid).is_some();
                let had_msgs = store.messages.remove(sid).is_some();
                if had_sess || had_msgs {
                    removed += 1;
                }
            }
            if removed > 0 {
                self.session_state.save_store(store);
            }
            removed
        })
    }

    pub fn fork_session(&self, session_id: &str, message_id: Option<&str>) -> Option<Value> {
        self.session_state.with_store(|store| {
            let orig = store.sessions.get(session_id).cloned()?;
            let new_id = gen_id("ses");
            let now = now_ms();
            let orig_title = orig
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("New Chat")
                .to_string();
            let mut new_sess = orig;
            new_sess["id"] = json!(new_id);
            new_sess["parentID"] = json!(session_id);
            new_sess["title"] = json!(format!("{} (fork)", orig_title));
            new_sess["time"] = json!({ "created": now, "updated": now });

            let orig_msgs = store.messages.get(session_id).cloned().unwrap_or_default();
            let mut forked_msgs = Vec::new();
            for m in orig_msgs {
                let m_id = m.pointer("/info/id").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(stop_id) = message_id {
                    if m_id == stop_id {
                        break;
                    }
                }
                let mut cloned_m = m;
                if let Some(info) = cloned_m.get_mut("info").and_then(|v| v.as_object_mut()) {
                    info.insert("sessionID".to_string(), json!(new_id));
                }
                forked_msgs.push(cloned_m);
            }

            store.sessions.insert(new_id.clone(), new_sess.clone());
            store.messages.insert(new_id, forked_msgs);
            self.session_state.save_store(store);
            Some(new_sess)
        })
    }

    pub fn revert_session(&self, session_id: &str, message_id: &str) -> Option<Value> {
        if message_id.trim().is_empty() {
            return None;
        }
        self.session_state.with_store(|store| {
            let sess = store.sessions.get(session_id).cloned()?;
            let msgs = store.messages.get(session_id).cloned().unwrap_or_default();
            let split_idx = msgs
                .iter()
                .position(|m| m.pointer("/info/id").and_then(|v| v.as_str()) == Some(message_id));

            if let Some(idx) = split_idx {
                let kept = msgs[..idx].to_vec();
                let removed = msgs[idx..].to_vec();
                let mut new_sess = sess;
                new_sess["revert"] = json!({
                    "messageID": message_id,
                    "messages": removed
                });
                new_sess["time"]["updated"] = json!(now_ms());
                store.messages.insert(session_id.to_string(), kept);
                store.sessions.insert(session_id.to_string(), new_sess.clone());
                self.session_state.save_store(store);
                Some(new_sess)
            } else {
                Some(sess)
            }
        })
    }

    pub fn unrevert_session(&self, session_id: &str) -> Option<Value> {
        self.session_state.with_store(|store| {
            let mut sess = store.sessions.get(session_id).cloned()?;
            if let Some(removed) = sess
                .pointer("/revert/messages")
                .and_then(|v| v.as_array())
                .cloned()
            {
                let msgs = store.messages.entry(session_id.to_string()).or_default();
                msgs.extend(removed);
            }
            if let Some(obj) = sess.as_object_mut() {
                obj.remove("revert");
            }
            sess["time"]["updated"] = json!(now_ms());
            store.sessions.insert(session_id.to_string(), sess.clone());
            self.session_state.save_store(store);
            Some(sess)
        })
    }

    pub fn delete_message(&self, session_id: &str, message_id: &str) -> Option<Value> {
        if message_id.trim().is_empty() {
            return None;
        }
        let updated = self.session_state.with_store(|store| {
            let msgs = store.messages.get_mut(session_id)?;
            let before = msgs.len();
            msgs.retain(|m| m.pointer("/info/id").and_then(|v| v.as_str()) != Some(message_id));
            if msgs.len() == before {
                return None;
            }
            let sess = store.sessions.get_mut(session_id)?;
            sess["time"]["updated"] = json!(now_ms());
            let cloned = sess.clone();
            self.session_state.save_store(store);
            Some(cloned)
        })?;
        let dir = updated
            .get("directory")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        self.events.emit(
            &dir,
            "session.message.deleted",
            json!({
                "sessionID": session_id,
                "messageID": message_id,
            }),
        );
        Some(updated)
    }

    pub fn list_session_children(&self, session_id: &str) -> Vec<Value> {
        self.session_state.with_store(|store| {
            let mut items: Vec<Value> = store
                .sessions
                .values()
                .filter(|s| s.get("parentID").and_then(|v| v.as_str()) == Some(session_id))
                .cloned()
                .collect();
            items.sort_by(|a, b| {
                let ta = a
                    .pointer("/time/updated")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let tb = b
                    .pointer("/time/updated")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                tb.cmp(&ta)
            });
            items
        })
    }

    pub fn list_session_messages(
        &self,
        session_id: &str,
        ui_mapped: bool,
        desc_order: bool,
        offset: usize,
        limit: usize,
    ) -> SessionMessagesPage {
        let mut msgs = self
            .session_state
            .with_store(|store| store.messages.get(session_id).cloned().unwrap_or_default());
        if desc_order {
            msgs.reverse();
        }
        let clamped_limit = limit.clamp(1, 500);
        let (slice, total): (Vec<Value>, usize) = if ui_mapped {
            let mapped = session::ui_mapper::map_messages_for_ui(&msgs);
            let total = mapped.len();
            let sl = if offset < total {
                let end = (offset + clamped_limit).min(total);
                mapped[offset..end].to_vec()
            } else {
                Vec::new()
            };
            (sl, total)
        } else {
            let total = msgs.len();
            let sl = if offset < total {
                let end = (offset + clamped_limit).min(total);
                msgs[offset..end].to_vec()
            } else {
                Vec::new()
            };
            (sl, total)
        };
        let next_cursor = if !slice.is_empty() && offset + slice.len() < total {
            Some((offset + slice.len()).to_string())
        } else {
            None
        };
        SessionMessagesPage {
            data: slice,
            total,
            next_cursor,
        }
    }

    pub fn get_session_canvases(&self, session_id: &str) -> (Option<String>, Vec<Value>) {
        self.session_state.with_store(|store| {
            if let Some(m) = store.messages.get(session_id) {
                session::canvas_extractor::extract_session_canvases(m)
            } else {
                (None, Vec::new())
            }
        })
    }

    pub fn get_session_todos(&self, session_id: &str) -> Vec<Value> {
        self.session_state.with_store(|store| {
            if let Some(msgs) = store.messages.get(session_id) {
                for msg in msgs.iter().rev() {
                    let parts = msg
                        .get("parts")
                        .or_else(|| msg.get("content"))
                        .and_then(|v| v.as_array());
                    if let Some(arr) = parts {
                        for part in arr.iter().rev() {
                            let name = part.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            if name == "todowrite" || name == "todo" {
                                if let Some(items) = part
                                    .pointer("/state/structured/todos")
                                    .or_else(|| part.pointer("/state/input/todos"))
                                    .and_then(|v| v.as_array())
                                {
                                    return items.clone();
                                }
                            }
                        }
                    }
                }
            }
            Vec::new()
        })
    }

    pub fn get_session_diffs(&self, session_id: &str, fallback_dir: Option<&str>) -> Vec<Value> {
        let dir = self
            .session_state
            .with_store(|store| {
                store
                    .sessions
                    .get(session_id)
                    .and_then(|s| s.get("directory"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string())
            })
            .or_else(|| fallback_dir.filter(|s| !s.trim().is_empty()).map(|s| s.to_string()))
            .or_else(|| {
                desktop::require_workspace_root()
                    .ok()
                    .map(|p| p.to_string_lossy().to_string())
            })
            .unwrap_or_default();
        if dir.trim().is_empty() {
            return Vec::new();
        }
        files::compute_workspace_diffs(Path::new(&dir)).items
    }

    pub fn active_run_ids(&self) -> Vec<String> {
        self.session_state.active_run_ids()
    }

    pub fn switch_session_model(&self, session_id: &str, model: Value) -> Result<Value, String> {
        let updated = self.session_state.with_store(|store| {
            let s = store.sessions.get_mut(session_id)?;
            s["model"] = model;
            s["time"]["updated"] = json!(now_ms());
            let cloned = s.clone();
            self.session_state.save_store(store);
            Some(cloned)
        });
        updated.ok_or_else(|| format!("Session not found: {}", session_id))
    }

    pub fn abort_session(&self, session_id: &str) {
        self.llm.abort_session(session_id);
    }

    pub fn enqueue_session_inbox(
        &self,
        session_id: &str,
        text: &str,
        delivery: &str,
    ) -> Result<Value, String> {
        if text.trim().is_empty() {
            return Err("Inbox text is required".to_string());
        }
        let delivery = if delivery.eq_ignore_ascii_case("steer") {
            "steer"
        } else {
            "queue"
        };
        self.session_state
            .with_store(|store| {
                let sess = store.sessions.get_mut(session_id)?;
                let next_seq = sess
                    .get("nextInboxSeq")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0)
                    + 1;
                sess["nextInboxSeq"] = json!(next_seq);
                let item = json!({
                    "id": gen_id("ibx"),
                    "enqueuedSeq": next_seq,
                    "enqueued_seq": next_seq,
                    "text": text,
                    "delivery": delivery,
                    "createdMs": now_ms()
                });
                if let Some(list) = sess
                    .as_object_mut()
                    .and_then(|o| o.entry("inbox").or_insert_with(|| json!([])).as_array_mut())
                {
                    list.push(item.clone());
                }
                self.session_state.save_store(store);
                Some(item)
            })
            .ok_or_else(|| format!("Session not found: {}", session_id))
    }

    pub async fn send_prompt(&self, opts: SendPromptOptions) -> Result<Value, String> {
        let mut q = HashMap::new();
        if let Some(dir) = opts.directory.as_deref().filter(|s| !s.trim().is_empty()) {
            q.insert("directory".to_string(), dir.to_string());
        }
        let mut body = json!({
            "prompt": {
                "text": opts.text
            }
        });
        if let Some(agent) = opts.agent.as_deref().filter(|s| !s.trim().is_empty()) {
            body["agent"] = json!(agent);
        }
        if let Some(files_val) = opts.files {
            body["prompt"]["files"] = files_val;
        }
        let resp = session::prompt::handle_prompt(
            &self.llm,
            AxumPath(opts.session_id),
            q,
            HeaderMap::new(),
            body,
        )
        .await;
        decode_axum_json_response(resp).await
    }

    pub async fn summarize_session(&self, session_id: &str, body: Value) -> Result<Value, String> {
        let resp =
            session::summary::handle_summarize(&self.llm, AxumPath(session_id.to_string()), Json(body))
                .await;
        decode_axum_json_response(resp).await
    }

    pub async fn list_commands(&self, workspace_dir: &str) -> Vec<session::command::CommandInfo> {
        let ws = if workspace_dir.trim().is_empty() {
            String::new()
        } else {
            normalize_workspace_path(workspace_dir)
        };
        session::command::list_commands_with_mcp(self.llm.tools(), &ws).await
    }

    pub fn list_pending_questions(&self, session_id: Option<&str>) -> Vec<Value> {
        match session_id {
            Some(sid) => self.questions.list_session(sid),
            None => self.questions.list_all(),
        }
    }

    pub fn reply_question(&self, request_id: &str, answers: Vec<Vec<String>>) -> bool {
        let body = json!({ "answers": answers });
        self.questions
            .resolve_reply(self.events.as_ref(), request_id, Some(&body))
    }

    pub fn reject_question(&self, request_id: &str) -> bool {
        self.questions
            .resolve_reply(self.events.as_ref(), request_id, None)
    }

    pub fn list_pending_permissions(&self) -> Vec<crate::permission::PermissionRequest> {
        self.permissions.list_pending()
    }

    pub fn reply_permission(
        &self,
        request_id: &str,
        reply: &str,
        message: Option<String>,
    ) -> bool {
        self.permissions
            .resolve_reply(self.events.as_ref(), request_id, reply, message)
    }

    pub fn list_directory(
        &self,
        base_dir: &Path,
        sub_path: Option<&str>,
    ) -> Result<Vec<FileEntry>, String> {
        let raw = files::list_dir_entries(base_dir, sub_path).map_err(|(_, msg)| msg)?;
        Ok(raw
            .into_iter()
            .map(|v| FileEntry {
                name: v
                    .get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                path: v
                    .get("path")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                absolute: v
                    .get("absolute")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                is_dir: v.get("type").and_then(|x| x.as_str()) == Some("directory"),
            })
            .collect())
    }

    pub fn folder_tree(&self, folder_path: &str) -> Result<Vec<Value>, String> {
        if folder_path.trim().is_empty() {
            return Err("folderPath is required".to_string());
        }
        desktop::set_active_workspace_root(folder_path);
        Ok(desktop::build_tree_recursive(Path::new(folder_path), 0))
    }

    pub fn read_file(&self, base_dir: &Path, path: &str) -> Result<Value, String> {
        files::read_file_payload(base_dir, path).map_err(|(_, msg)| msg)
    }

    pub fn write_file(&self, base_dir: &Path, path: &str, content: &[u8]) -> Result<String, String> {
        files::write_file_payload(base_dir, path, content).map_err(|(_, msg)| msg)
    }

    pub fn write_file_with_origin(
        &self,
        base_dir: &Path,
        path: &str,
        content: &[u8],
        origin: files::WriteOrigin,
    ) -> Result<files::CheckpointOutcome, String> {
        let outcome = files::write_file_payload_with_origin(base_dir, path, content, origin)
            .map_err(|(_, msg)| msg)?;
        let ws = base_dir.to_string_lossy();
        if !arunika_contracts::ignore::is_ignored_temp_or_internal_path(path) {
            crate::session::watcher::schedule_graph_refresh_debounced(&ws);
        }
        Ok(outcome)
    }

    pub fn schedule_graph_refresh(&self, workspace_dir: &str) {
        crate::session::watcher::schedule_graph_refresh_debounced(workspace_dir);
    }

    pub fn undo_checkpoint(
        &self,
        base_dir: &Path,
        path: &str,
        undo_snapshot: Option<&str>,
    ) -> Result<String, String> {
        files::undo_checkpoint_at(base_dir, path, undo_snapshot)
    }

    pub fn create_directory(&self, base_dir: &Path, path: &str) -> Result<String, String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("Folder name is required".to_string());
        }
        let target = if Path::new(trimmed).is_absolute() {
            Path::new(trimmed).to_path_buf()
        } else {
            base_dir.join(trimmed)
        };
        if !crate::paths::contains_path(base_dir, &target) {
            return Err("Access denied: path outside project folder".to_string());
        }
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let rel = target
            .strip_prefix(base_dir)
            .unwrap_or(&target)
            .to_string_lossy()
            .replace('\\', "/");
        self.events
            .emit(&base_dir.to_string_lossy(), "file.edited", json!({ "file": rel }));
        Ok(rel)
    }

    pub fn rename_workspace_path(
        &self,
        base_dir: &Path,
        old_path: &str,
        new_name: &str,
    ) -> Result<String, String> {
        let clean_name = new_name.trim();
        if clean_name.is_empty() || clean_name.contains('/') || clean_name.contains('\\') || clean_name == ".." || clean_name == "." {
            return Err("Invalid new name".to_string());
        }
        let src = if Path::new(old_path).is_absolute() {
            Path::new(old_path).to_path_buf()
        } else {
            base_dir.join(old_path)
        };
        if !crate::paths::contains_path(base_dir, &src) {
            return Err("Access denied: source outside project folder".to_string());
        }
        let Some(parent) = src.parent() else {
            return Err("Cannot rename workspace root".to_string());
        };
        let dst = parent.join(clean_name);
        if !crate::paths::contains_path(base_dir, &dst) {
            return Err("Access denied: target outside project folder".to_string());
        }
        if dst.exists() {
            return Err("Target already exists".to_string());
        }
        std::fs::rename(&src, &dst).map_err(|e| e.to_string())?;
        let rel = dst
            .strip_prefix(base_dir)
            .unwrap_or(&dst)
            .to_string_lossy()
            .replace('\\', "/");
        self.events
            .emit(&base_dir.to_string_lossy(), "file.edited", json!({ "file": rel }));
        Ok(rel)
    }

    pub fn delete_workspace_path(&self, base_dir: &Path, path: &str) -> Result<(), String> {
        let target = if Path::new(path).is_absolute() {
            Path::new(path).to_path_buf()
        } else {
            base_dir.join(path)
        };
        if target == base_dir || !crate::paths::contains_path(base_dir, &target) {
            return Err("Access denied: invalid delete target".to_string());
        }
        if target.is_dir() {
            std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        } else if target.exists() {
            std::fs::remove_file(&target).map_err(|e| e.to_string())?;
        }
        self.events
            .emit(&base_dir.to_string_lossy(), "file.edited", json!({ "file": path, "deleted": true }));
        Ok(())
    }

    pub fn find_files(&self, base_dir: &Path, query: &str, limit: usize) -> Vec<String> {
        files::find_files_in_dir(base_dir, query, limit)
    }

    pub fn find_text(
        &self,
        base_dir: &Path,
        pattern: &str,
        case_sensitive: bool,
        limit: usize,
    ) -> Vec<TextSearchMatch> {
        files::find_text_in_dir(base_dir, pattern, case_sensitive, limit)
            .into_iter()
            .map(|v| TextSearchMatch {
                path: v
                    .pointer("/path/text")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                line_number: v
                    .get("line_number")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0) as usize,
                line_text: v
                    .pointer("/lines/text")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
            })
            .collect()
    }

    pub fn compute_workspace_diffs(&self, base_dir: &Path) -> files::WorkspaceDiffReport {
        files::compute_workspace_diffs(base_dir)
    }

    pub fn revert_workspace_file(
        &self,
        base_dir: &Path,
        path: &str,
        fallback_before: Option<&str>,
    ) -> (String, bool) {
        files::revert_file_at(base_dir, path, fallback_before)
    }

    pub fn accept_workspace_file(
        &self,
        base_dir: &Path,
        path: &str,
        optional_content: Option<&str>,
    ) -> String {
        files::accept_file_at(base_dir, path, optional_content)
    }

    pub fn read_settings(&self) -> Value {
        read_arunika_config()
    }

    pub fn write_settings(&self, config: &Value) {
        write_arunika_config(config);
    }

    pub fn patch_settings(&self, patch: &Value) -> Value {
        let mut cfg = read_arunika_config();
        merge_json_patch(&mut cfg, patch);
        write_arunika_config(&cfg);
        cfg
    }

    pub async fn dispatch_local(
        self: &Arc<Self>,
        method: &str,
        path: &str,
        headers: Vec<(String, String)>,
        body: Option<Vec<u8>>,
    ) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let router = if Arc::ptr_eq(self, Self::shared()) {
            crate::shared_router().clone()
        } else {
            crate::build_router_with_runtime(self.clone())
        };
        crate::dispatch_router(router, method, path, headers, body).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn in_process_session_and_event_bus_work_without_http() {
        let rt = EngineRuntime::in_memory();
        let mut rx = rt.subscribe_events();

        let created = rt.create_session(CreateSessionOptions {
            directory: Some("e:/ARUNAKI".to_string()),
            title: Some("In-Process Test".to_string()),
            ..Default::default()
        });
        let sid = created["id"].as_str().expect("session id").to_string();

        let evt = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .expect("event timeout")
            .expect("event recv");
        assert_eq!(evt.pointer("/payload/type").and_then(|v| v.as_str()), Some("session.created"));

        let listed = rt.list_sessions(Some("e:/ARUNAKI"), 50);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["id"], sid);

        let renamed = rt.rename_session(&sid, "Renamed Chat").expect("renamed");
        assert_eq!(renamed["title"], "Renamed Chat");

        let inbox = rt
            .enqueue_session_inbox(&sid, "follow up", "steer")
            .expect("inbox");
        assert_eq!(inbox["delivery"], "steer");

        let forked = rt.fork_session(&sid, None).expect("forked");
        assert_ne!(forked["id"], sid);
        assert_eq!(forked["parentID"], sid);

        let children = rt.list_session_children(&sid);
        assert_eq!(children.len(), 1);

        let (status, _, bytes) = rt.dispatch_local("GET", "/api/health", vec![], None).await;
        assert_eq!(status, 200);
        let health: Value = serde_json::from_slice(&bytes).expect("health json");
        assert_eq!(health["healthy"], true);

        rt.delete_session(&sid);
        assert!(rt.get_session(&sid).is_none());
    }

    #[test]
    fn delete_sessions_batches_removal_into_single_store_save() {
        let store_path =
            std::env::temp_dir().join(format!("arunika_batch_delete_{}.json", now_ms()));
        let _ = std::fs::remove_file(&store_path);
        let session_state =
            std::sync::Arc::new(crate::session::session::EngineSessionState::with_store_file(
                store_path.clone(),
            ));
        let rt = EngineRuntime::with_state(session_state.clone());

        let mut ids = Vec::new();
        for i in 0..10 {
            let s = rt.create_session(CreateSessionOptions {
                title: Some(format!("Empty {i}")),
                ..Default::default()
            });
            ids.push(s["id"].as_str().unwrap().to_string());
        }
        let keep = rt.create_session(CreateSessionOptions {
            title: Some("Keep".to_string()),
            ..Default::default()
        });
        let keep_id = keep["id"].as_str().unwrap().to_string();

        let saves_before = session_state.flushed_save_version();
        let removed = rt.delete_sessions(&ids);
        let saves_after = session_state.flushed_save_version();

        assert_eq!(removed, 10);
        assert_eq!(saves_after - saves_before, 1);
        for id in &ids {
            assert!(rt.get_session(id).is_none());
        }
        assert!(rt.get_session(&keep_id).is_some());

        let removed_again = rt.delete_sessions(&ids);
        assert_eq!(removed_again, 0);
        assert_eq!(session_state.flushed_save_version(), saves_after);

        let _ = std::fs::remove_file(&store_path);
        let _ = std::fs::remove_file(store_path.with_file_name(format!(
            "{}.bak",
            store_path.file_name().unwrap().to_string_lossy()
        )));
    }

    #[test]
    fn in_process_files_and_search_respect_workspace_isolation() {
        let rt = EngineRuntime::in_memory();
        let temp_dir = std::env::temp_dir().join(format!("arunika_api_files_{}", now_ms()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(temp_dir.join("sub")).unwrap();

        let written = rt
            .write_file(&temp_dir, "sub/hello.txt", b"hello gpui engine\nline two")
            .expect("write inside workspace");
        assert_eq!(written, "sub/hello.txt");

        let traversal = rt.read_file(&temp_dir, "../outside.txt");
        assert!(traversal.is_err());

        let entries = rt.list_directory(&temp_dir, None).expect("list root");
        assert!(entries.iter().any(|e| e.name == "sub" && e.is_dir));

        let payload = rt.read_file(&temp_dir, "sub/hello.txt").expect("read");
        assert_eq!(payload["content"], "hello gpui engine\nline two");

        let found_files = rt.find_files(&temp_dir, "hello", 10);
        assert_eq!(found_files, vec!["sub/hello.txt".to_string()]);

        let found_text = rt.find_text(&temp_dir, "gpui", false, 10);
        assert_eq!(found_text.len(), 1);
        assert_eq!(found_text[0].line_number, 1);

        let created_dir = rt.create_directory(&temp_dir, "docs").expect("create dir");
        assert_eq!(created_dir, "docs");
        let renamed = rt
            .rename_workspace_path(&temp_dir, "sub/hello.txt", "renamed.txt")
            .expect("rename");
        assert_eq!(renamed, "sub/renamed.txt");
        assert!(rt.rename_workspace_path(&temp_dir, "sub/renamed.txt", "../bad").is_err());
        rt.delete_workspace_path(&temp_dir, "sub/renamed.txt")
            .expect("delete file");
        assert!(!temp_dir.join("sub/renamed.txt").exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn merge_json_patch_merges_nested_settings_cleanly() {
        let mut cfg = json!({
            "theme": "dark",
            "provider": {
                "antigravity": {
                    "options": { "defaultModel": "a", "temp": 0.2 }
                }
            }
        });
        let patch = json!({
            "provider": {
                "antigravity": {
                    "options": { "defaultModel": "b", "temp": null }
                }
            },
            "ui": { "sidebarWidth": 240 }
        });
        merge_json_patch(&mut cfg, &patch);
        assert_eq!(cfg["theme"], "dark");
        assert_eq!(cfg.pointer("/provider/antigravity/options/defaultModel"), Some(&json!("b")));
        assert!(cfg.pointer("/provider/antigravity/options/temp").is_none());
        assert_eq!(cfg.pointer("/ui/sidebarWidth"), Some(&json!(240)));
    }
}
