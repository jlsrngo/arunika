use axum::{
    extract::{Path as AxumPath, Query},
    http::{HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStdin, Command};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;

use crate::paths::{gen_id, normalize_workspace_path, now_ms};
use crate::session::message::emit_event;

const BUFFER_LIMIT: usize = 2 * 1024 * 1024;
const EXITED_LIMIT: usize = 25;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyInfo {
    pub id: String,
    pub title: String,
    pub command: String,
    pub cwd: String,
    pub status: String,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    pub cursor: usize,
    pub created_ms: u64,
}

struct PtyBuffer {
    data: Vec<u8>,
    cursor: usize,
    exit_code: Option<i32>,
    status: String,
}

impl PtyBuffer {
    fn new() -> Self {
        Self {
            data: Vec::new(),
            cursor: 0,
            exit_code: None,
            status: "running".to_string(),
        }
    }

    fn append(&mut self, chunk: &[u8]) {
        if chunk.is_empty() {
            return;
        }
        self.data.extend_from_slice(chunk);
        self.cursor += chunk.len();
        if self.data.len() > BUFFER_LIMIT {
            let excess = self.data.len() - BUFFER_LIMIT;
            self.data.drain(..excess);
        }
    }

    fn replay_from(&self, requested_cursor: Option<isize>) -> (String, usize) {
        let end = self.cursor;
        let start = end.saturating_sub(self.data.len());
        let req = match requested_cursor {
            Some(c) if c < 0 => end,
            Some(c) => (c as usize).clamp(start, end),
            None => start,
        };
        let offset = req.saturating_sub(start);
        let slice = if offset < self.data.len() {
            String::from_utf8_lossy(&self.data[offset..]).to_string()
        } else {
            String::new()
        };
        (slice, end)
    }
}

struct PtySession {
    id: String,
    title: Mutex<String>,
    command: String,
    cwd: String,
    pid: Option<u32>,
    created_ms: u64,
    buffer: Mutex<PtyBuffer>,
    stdin: tokio::sync::Mutex<Option<ChildStdin>>,
    kill_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    tx: broadcast::Sender<(usize, String)>,
}

impl PtySession {
    fn info(&self) -> PtyInfo {
        let buf = self.buffer.lock().unwrap();
        let title = self.title.lock().unwrap().clone();
        PtyInfo {
            id: self.id.clone(),
            title,
            command: self.command.clone(),
            cwd: self.cwd.clone(),
            status: buf.status.clone(),
            pid: self.pid,
            exit_code: buf.exit_code,
            cursor: buf.cursor,
            created_ms: self.created_ms,
        }
    }
}

static PTY_SESSIONS: OnceLock<Mutex<HashMap<String, Arc<PtySession>>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<String, Arc<PtySession>>> {
    PTY_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prune_exited(map: &mut HashMap<String, Arc<PtySession>>) {
    let mut exited: Vec<(String, u64)> = map
        .iter()
        .filter_map(|(id, sess)| {
            let buf = sess.buffer.lock().ok()?;
            if buf.status == "exited" {
                Some((id.clone(), sess.created_ms))
            } else {
                None
            }
        })
        .collect();
    if exited.len() <= EXITED_LIMIT {
        return;
    }
    exited.sort_by_key(|(_, ts)| *ts);
    let remove_count = exited.len() - EXITED_LIMIT;
    for (id, _) in exited.into_iter().take(remove_count) {
        map.remove(&id);
    }
}

fn default_shell() -> (String, Vec<String>) {
    if cfg!(windows) {
        (
            "powershell.exe".to_string(),
            vec!["-NoLogo".to_string(), "-NoProfile".to_string()],
        )
    } else {
        let sh = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        (sh, Vec::new())
    }
}

pub fn create_pty_session(
    cwd: &str,
    command: Option<&str>,
    args: Vec<String>,
    title: Option<&str>,
) -> Result<PtyInfo, String> {
    let norm_cwd = if cwd.trim().is_empty() {
        normalize_workspace_path(".")
    } else {
        normalize_workspace_path(cwd)
    };
    let (cmd_bin, cmd_args) = match command.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(c) => (c.to_string(), args),
        None => default_shell(),
    };

    let mut cmd = Command::new(&cmd_bin);
    cmd.args(&cmd_args)
        .current_dir(&norm_cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn PTY command '{}': {}", cmd_bin, e))?;

    let pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let id = gen_id("pty");
    let (tx, _) = broadcast::channel::<(usize, String)>(256);
    let (kill_tx, mut kill_rx) = tokio::sync::oneshot::channel::<()>();

    let session = Arc::new(PtySession {
        id: id.clone(),
        title: Mutex::new(
            title
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or(&cmd_bin)
                .to_string(),
        ),
        command: cmd_bin,
        cwd: norm_cwd.clone(),
        pid,
        created_ms: now_ms(),
        buffer: Mutex::new(PtyBuffer::new()),
        stdin: tokio::sync::Mutex::new(stdin),
        kill_tx: Mutex::new(Some(kill_tx)),
        tx,
    });

    {
        let mut map = registry().lock().map_err(|e| e.to_string())?;
        prune_exited(&mut map);
        map.insert(id.clone(), session.clone());
    }

    let info = session.info();
    emit_event(&norm_cwd, "pty.created", json!({ "info": info }));

    if let Some(mut out) = stdout {
        let sess = session.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 4096];
            loop {
                match out.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]).to_string();
                        let cursor = {
                            let mut guard = sess.buffer.lock().unwrap();
                            guard.append(&buf[..n]);
                            guard.cursor
                        };
                        let _ = sess.tx.send((cursor, text));
                    }
                }
            }
        });
    }

    if let Some(mut err) = stderr {
        let sess = session.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 4096];
            loop {
                match err.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]).to_string();
                        let cursor = {
                            let mut guard = sess.buffer.lock().unwrap();
                            guard.append(&buf[..n]);
                            guard.cursor
                        };
                        let _ = sess.tx.send((cursor, text));
                    }
                }
            }
        });
    }

    let sess_wait = session.clone();
    tokio::spawn(async move {
        let exit_code = tokio::select! {
            res = child.wait() => {
                res.ok().and_then(|s| s.code()).unwrap_or(-1)
            }
            _ = &mut kill_rx => {
                let _ = child.kill().await;
                -1
            }
        };
        {
            let mut guard = sess_wait.buffer.lock().unwrap();
            guard.status = "exited".to_string();
            guard.exit_code = Some(exit_code);
        }
        emit_event(
            &sess_wait.cwd,
            "pty.exited",
            json!({ "id": sess_wait.id, "exitCode": exit_code }),
        );
    });

    Ok(info)
}

pub async fn write_pty(id: &str, data: &str) -> Result<(), String> {
    let sess = {
        let map = registry().lock().map_err(|e| e.to_string())?;
        map.get(id)
            .cloned()
            .ok_or_else(|| "PTY session not found".to_string())?
    };
    let mut guard = sess.stdin.lock().await;
    let Some(stdin) = guard.as_mut() else {
        return Err("PTY stdin closed".to_string());
    };
    stdin
        .write_all(data.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    stdin.flush().await.map_err(|e| e.to_string())
}

pub fn remove_pty(id: &str) -> Result<bool, String> {
    let sess = {
        let mut map = registry().lock().map_err(|e| e.to_string())?;
        map.remove(id)
    };
    let Some(sess) = sess else {
        return Err("PTY session not found".to_string());
    };
    if let Ok(mut k) = sess.kill_tx.lock() {
        if let Some(tx) = k.take() {
            let _ = tx.send(());
        }
    }
    emit_event(&sess.cwd, "pty.deleted", json!({ "id": id }));
    Ok(true)
}

fn extract_dir(q: &HashMap<String, String>, headers: &HeaderMap) -> String {
    headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or(".")
        .to_string()
}

async fn handle_list() -> Response {
    let list: Vec<PtyInfo> = registry()
        .lock()
        .map(|map| map.values().map(|s| s.info()).collect())
        .unwrap_or_default();
    Json(list).into_response()
}

async fn handle_create(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let cwd = body
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| extract_dir(&q, &headers));
    let command = body.get("command").and_then(|v| v.as_str());
    let title = body.get("title").and_then(|v| v.as_str());
    let args: Vec<String> = body
        .get("args")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    match create_pty_session(&cwd, command, args, title) {
        Ok(info) => Json(info).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_get(
    AxumPath(id): AxumPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let sess = registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned());
    let Some(sess) = sess else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "PTY session not found" })),
        )
            .into_response();
    };
    let req_cursor = q.get("cursor").and_then(|s| s.parse::<isize>().ok());
    let (output, cursor) = sess.buffer.lock().unwrap().replay_from(req_cursor);
    let mut info = serde_json::to_value(sess.info()).unwrap_or_else(|_| json!({}));
    info["output"] = json!(output);
    info["cursor"] = json!(cursor);
    Json(info).into_response()
}

async fn handle_update(AxumPath(id): AxumPath<String>, Json(body): Json<Value>) -> Response {
    let sess = registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned());
    let Some(sess) = sess else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "PTY session not found" })),
        )
            .into_response();
    };
    if let Some(title) = body.get("title").and_then(|v| v.as_str()) {
        if !title.trim().is_empty() {
            *sess.title.lock().unwrap() = title.trim().to_string();
        }
    }
    Json(sess.info()).into_response()
}

async fn handle_delete(AxumPath(id): AxumPath<String>) -> Response {
    match remove_pty(&id) {
        Ok(ok) => Json(json!({ "deleted": ok })).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_write(AxumPath(id): AxumPath<String>, Json(body): Json<Value>) -> Response {
    let data = body.get("data").and_then(|v| v.as_str()).unwrap_or("");
    match write_pty(&id, data).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_stream(
    AxumPath(id): AxumPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let sess = registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned());
    let Some(sess) = sess else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "PTY session not found" })),
        )
            .into_response();
    };

    let req_cursor = q.get("cursor").and_then(|s| s.parse::<isize>().ok());
    let rx = sess.tx.subscribe();
    let (replay, cursor) = sess.buffer.lock().unwrap().replay_from(req_cursor);

    let initial = tokio_stream::iter(vec![Ok::<Event, Infallible>(
        Event::default()
            .event("replay")
            .data(json!({ "data": replay, "cursor": cursor }).to_string()),
    )]);
    let live = BroadcastStream::new(rx).filter_map(move |item| async move {
        match item {
            Ok((next_cursor, chunk)) if next_cursor > cursor => Some(Ok::<Event, Infallible>(
                Event::default()
                    .event("data")
                    .data(json!({ "data": chunk, "cursor": next_cursor }).to_string()),
            )),
            _ => None,
        }
    });

    Sse::new(initial.chain(live))
        .keep_alive(KeepAlive::default())
        .into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/api/pty", get(handle_list).post(handle_create))
        .route("/pty", get(handle_list).post(handle_create))
        .route(
            "/api/pty/:id",
            get(handle_get).put(handle_update).delete(handle_delete),
        )
        .route(
            "/pty/:id",
            get(handle_get).put(handle_update).delete(handle_delete),
        )
        .route("/api/pty/:id/write", post(handle_write))
        .route("/pty/:id/write", post(handle_write))
        .route("/api/pty/:id/stream", get(handle_stream))
        .route("/pty/:id/stream", get(handle_stream))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pty_buffer_replay_and_cursor() {
        let mut buf = PtyBuffer::new();
        buf.append(b"hello ");
        buf.append(b"world");
        let (all, cur_all) = buf.replay_from(None);
        assert_eq!(all, "hello world");
        assert_eq!(cur_all, 11);

        let (tail, cur_tail) = buf.replay_from(Some(6));
        assert_eq!(tail, "world");
        assert_eq!(cur_tail, 11);

        let (empty, _) = buf.replay_from(Some(-1));
        assert_eq!(empty, "");
    }

    #[tokio::test]
    async fn test_pty_create_write_and_remove() {
        let (cmd, args) = if cfg!(windows) {
            (
                "cmd.exe",
                vec!["/C".to_string(), "echo arunika_pty_ok".to_string()],
            )
        } else {
            (
                "sh",
                vec!["-c".to_string(), "echo arunika_pty_ok".to_string()],
            )
        };
        let info = create_pty_session(".", Some(cmd), args, Some("Test PTY")).unwrap();
        assert!(info.id.starts_with("pty"));
        let sess = registry().lock().unwrap().get(&info.id).cloned().unwrap();
        let mut output = String::new();
        let mut cursor = 0;
        for _ in 0..200 {
            let (out, cur) = sess.buffer.lock().unwrap().replay_from(None);
            output = out;
            cursor = cur;
            if output.contains("arunika_pty_ok") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        assert!(output.contains("arunika_pty_ok"));
        assert!(cursor > 0);
        assert!(remove_pty(&info.id).unwrap());
    }
}
