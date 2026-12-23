use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path as AxumPath, Query,
    },
    http::{HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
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
const REPLAY_CHUNK: usize = 64 * 1024;
const TICKET_TTL_MS: u64 = 60_000;
const TICKET_CAPACITY: usize = 10_000;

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
        let buf = self.buffer.lock().unwrap_or_else(|e| e.into_inner());
        let title = self.title.lock().unwrap_or_else(|e| e.into_inner()).clone();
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

struct ConnectTicket {
    pty_id: String,
    expires_at_ms: u64,
}

static PTY_TICKETS: OnceLock<Mutex<HashMap<String, ConnectTicket>>> = OnceLock::new();

fn tickets() -> &'static Mutex<HashMap<String, ConnectTicket>> {
    PTY_TICKETS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(windows)]
fn random_bytes(out: &mut [u8]) -> bool {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut std::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            out.as_mut_ptr(),
            out.len() as u32,
            0x0000_0002,
        ) == 0
    }
}

#[cfg(not(windows))]
fn random_bytes(out: &mut [u8]) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open("/dev/urandom") else {
        return false;
    };
    file.read_exact(out).is_ok()
}

fn generate_ticket() -> String {
    use sha2::{Digest, Sha256};
    let mut raw = [0u8; 32];
    if !random_bytes(&mut raw) {
        let mut hasher = Sha256::new();
        hasher.update(now_ms().to_le_bytes());
        hasher.update(std::process::id().to_le_bytes());
        let marker = 0u8;
        hasher.update((&marker as *const u8 as usize).to_le_bytes());
        hasher.update(gen_id("ticket").as_bytes());
        raw.copy_from_slice(&hasher.finalize());
    }
    raw.iter().map(|b| format!("{:02x}", b)).collect()
}

fn issue_ticket(pty_id: &str) -> (String, u64) {
    let now = now_ms();
    let mut map = tickets().lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|_, t| t.expires_at_ms > now);
    if map.len() >= TICKET_CAPACITY {
        if let Some(oldest) = map
            .iter()
            .min_by_key(|(_, t)| t.expires_at_ms)
            .map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
    }
    let ticket = generate_ticket();
    map.insert(
        ticket.clone(),
        ConnectTicket {
            pty_id: pty_id.to_string(),
            expires_at_ms: now + TICKET_TTL_MS,
        },
    );
    (ticket, TICKET_TTL_MS / 1000)
}

fn consume_ticket(pty_id: &str, ticket: &str) -> bool {
    let now = now_ms();
    let mut map = tickets().lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|_, t| t.expires_at_ms > now);
    let matches = map
        .get(ticket)
        .map(|t| t.pty_id == pty_id)
        .unwrap_or(false);
    if matches {
        map.remove(ticket);
    }
    matches
}

pub fn is_connect_ticket_uri(uri: &axum::http::Uri) -> bool {
    let parts: Vec<&str> = uri.path().trim_matches('/').split('/').collect();
    let is_connect = (parts.len() == 3 && parts[0] == "pty" && parts[2] == "connect")
        || (parts.len() == 4
            && parts[0] == "api"
            && parts[1] == "pty"
            && parts[3] == "connect");
    if !is_connect {
        return false;
    }
    uri.query()
        .map(|q| {
            q.split('&').any(|pair| {
                pair.split_once('=')
                    .map(|(k, v)| k == "ticket" && !v.is_empty())
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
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
                            let mut guard = sess.buffer.lock().unwrap_or_else(|e| e.into_inner());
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
                            let mut guard = sess.buffer.lock().unwrap_or_else(|e| e.into_inner());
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
            let mut guard = sess_wait.buffer.lock().unwrap_or_else(|e| e.into_inner());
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
    let (output, cursor) = sess.buffer.lock().unwrap_or_else(|e| e.into_inner()).replay_from(req_cursor);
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
            *sess.title.lock().unwrap_or_else(|e| e.into_inner()) = title.trim().to_string();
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
    let (replay, cursor) = sess.buffer.lock().unwrap_or_else(|e| e.into_inner()).replay_from(req_cursor);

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

fn replay_chunks(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + REPLAY_CHUNK).min(text.len());
        while end < text.len() && !text.is_char_boundary(end) {
            end -= 1;
        }
        chunks.push(text[start..end].to_string());
        start = end;
    }
    chunks
}

async fn run_pty_socket(
    socket: WebSocket,
    id: String,
    sess: Arc<PtySession>,
    req_cursor: Option<isize>,
) {
    let (mut sender, mut receiver) = socket.split();
    let rx = sess.tx.subscribe();
    let (replay, cursor) = sess.buffer.lock().unwrap_or_else(|e| e.into_inner()).replay_from(req_cursor);
    for chunk in replay_chunks(&replay) {
        if sender.send(Message::Text(chunk)).await.is_err() {
            return;
        }
    }
    let meta = format!("\0{}", json!({ "cursor": cursor }));
    if sender.send(Message::Binary(meta.into_bytes())).await.is_err() {
        return;
    }
    let write_task = async {
        let mut live = Box::pin(BroadcastStream::new(rx).filter_map(move |item| async move {
            match item {
                Ok((next_cursor, chunk)) if next_cursor > cursor => Some(Message::Text(chunk)),
                _ => None,
            }
        }));
        while let Some(msg) = live.next().await {
            if sender.send(msg).await.is_err() {
                break;
            }
        }
    };
    let read_task = async {
        while let Some(Ok(msg)) = receiver.next().await {
            let data = match msg {
                Message::Text(text) => text,
                Message::Binary(bytes) => match String::from_utf8(bytes) {
                    Ok(text) => text,
                    Err(_) => continue,
                },
                Message::Close(_) => break,
                _ => continue,
            };
            if write_pty(&id, &data).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = write_task => {}
        _ = read_task => {}
    }
}

async fn handle_connect_token(AxumPath(id): AxumPath<String>, headers: HeaderMap) -> Response {
    let has_marker = headers
        .get("x-arunika-ticket")
        .or_else(|| headers.get("x-opencode-ticket"))
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim() == "1")
        .unwrap_or(false);
    if !has_marker {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Invalid PTY connect token request" })),
        )
            .into_response();
    }
    let running = registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned())
        .map(|sess| sess.info().status == "running")
        .unwrap_or(false);
    if !running {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "PTY session not found" })),
        )
            .into_response();
    }
    let (ticket, expires_in) = issue_ticket(&id);
    Json(json!({ "ticket": ticket, "expires_in": expires_in })).into_response()
}

async fn handle_connect(
    ws: WebSocketUpgrade,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(ticket) = q.get("ticket").filter(|s| !s.is_empty()) {
        if !consume_ticket(&id, ticket) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let sess = registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned())
        .filter(|s| s.info().status == "running");
    let Some(sess) = sess else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let req_cursor = q
        .get("cursor")
        .and_then(|s| s.parse::<isize>().ok())
        .filter(|c| *c >= -1);
    ws.on_upgrade(move |socket| run_pty_socket(socket, id, sess, req_cursor))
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
        .route("/api/pty/:id/connect-token", post(handle_connect_token))
        .route("/pty/:id/connect-token", post(handle_connect_token))
        .route("/api/pty/:id/connect", get(handle_connect))
        .route("/pty/:id/connect", get(handle_connect))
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
        let sess = registry().lock().unwrap_or_else(|e| e.into_inner()).get(&info.id).cloned().unwrap();
        let mut output = String::new();
        let mut cursor = 0;
        for _ in 0..200 {
            let (out, cur) = sess.buffer.lock().unwrap_or_else(|e| e.into_inner()).replay_from(None);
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

    #[test]
    fn test_connect_ticket_single_use_and_scope() {
        let (ticket, expires_in) = issue_ticket("pty_a");
        assert_eq!(expires_in, 60);
        assert_eq!(ticket.len(), 64);
        assert!(!consume_ticket("pty_b", &ticket));
        assert!(consume_ticket("pty_a", &ticket));
        assert!(!consume_ticket("pty_a", &ticket));
        assert_ne!(generate_ticket(), generate_ticket());
    }

    #[test]
    fn test_connect_ticket_uri_detection() {
        let parse = |s: &str| s.parse::<axum::http::Uri>().unwrap();
        assert!(is_connect_ticket_uri(&parse("/pty/abc/connect?ticket=xyz")));
        assert!(is_connect_ticket_uri(&parse(
            "/api/pty/abc/connect?directory=x&ticket=xyz"
        )));
        assert!(!is_connect_ticket_uri(&parse("/pty/abc/connect")));
        assert!(!is_connect_ticket_uri(&parse("/pty/abc/connect?ticket=")));
        assert!(!is_connect_ticket_uri(&parse(
            "/pty/abc/connect-token?ticket=xyz"
        )));
        assert!(!is_connect_ticket_uri(&parse("/pty/abc/stream?ticket=xyz")));
    }

    #[test]
    fn test_replay_chunks_respects_char_boundaries() {
        let text = "a".repeat(REPLAY_CHUNK - 1) + "é" + "b";
        let chunks = replay_chunks(&text);
        assert!(chunks.len() >= 2);
        assert_eq!(chunks.concat(), text);
        assert!(replay_chunks("").is_empty());
    }

    #[tokio::test]
    async fn test_connect_token_http_route() {
        use tower::ServiceExt;

        let info = create_pty_session(".", None, Vec::new(), Some("Ticket PTY")).unwrap();
        let app = router();
        let req = axum::http::Request::builder()
            .method("POST")
            .uri(format!("/api/pty/{}/connect-token", info.id))
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        let req = axum::http::Request::builder()
            .method("POST")
            .uri(format!("/api/pty/{}/connect-token", info.id))
            .header("x-arunika-ticket", "1")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let val: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(val["expires_in"], 60);
        let ticket = val["ticket"].as_str().unwrap().to_string();
        assert!(consume_ticket(&info.id, &ticket));

        let req = axum::http::Request::builder()
            .method("POST")
            .uri("/api/pty/missing/connect-token")
            .header("x-opencode-ticket", "1")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        remove_pty(&info.id).unwrap();
    }

    async fn read_frame(stream: &mut tokio::net::TcpStream) -> (u8, Vec<u8>) {
        use tokio::io::AsyncReadExt;
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).await.unwrap();
        let opcode = head[0] & 0x0f;
        let masked = head[1] & 0x80 != 0;
        let mut len = (head[1] & 0x7f) as usize;
        if len == 126 {
            let mut b = [0u8; 2];
            stream.read_exact(&mut b).await.unwrap();
            len = u16::from_be_bytes(b) as usize;
        } else if len == 127 {
            let mut b = [0u8; 8];
            stream.read_exact(&mut b).await.unwrap();
            len = u64::from_be_bytes(b) as usize;
        }
        let mut data = vec![0u8; len];
        if len > 0 {
            stream.read_exact(&mut data).await.unwrap();
        }
        if masked {
            let mut mask = [0u8; 4];
            stream.read_exact(&mut mask).await.unwrap();
            for (i, b) in data.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        (opcode, data)
    }

    async fn write_masked_text(stream: &mut tokio::net::TcpStream, payload: &str) {
        use tokio::io::AsyncWriteExt;
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let bytes = payload.as_bytes();
        let mut frame = vec![0x81u8];
        if bytes.len() < 126 {
            frame.push(0x80 | bytes.len() as u8);
        } else {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, b) in bytes.iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }
        stream.write_all(&frame).await.unwrap();
    }

    async fn read_ws_headers(stream: &mut tokio::net::TcpStream) -> String {
        use tokio::io::AsyncReadExt;
        let mut header = Vec::new();
        loop {
            let mut b = [0u8; 1];
            stream.read_exact(&mut b).await.unwrap();
            header.push(b[0]);
            if header.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        String::from_utf8_lossy(&header).to_string()
    }

    #[tokio::test]
    async fn test_pty_websocket_replay_meta_and_input() {
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, router()).await;
        });

        let (cmd, args) = if cfg!(windows) {
            (
                "cmd.exe",
                vec!["/C".to_string(), "more".to_string()],
            )
        } else {
            ("cat", Vec::new())
        };
        let info = create_pty_session(".", Some(cmd), args, Some("WS PTY")).unwrap();
        let (ticket, _) = issue_ticket(&info.id);

        let outcome = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            {
                let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
                let request = format!(
                    "GET /pty/{}/connect?ticket={} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
                    info.id, ticket, addr.port()
                );
                stream.write_all(request.as_bytes()).await.unwrap();
                let headers = read_ws_headers(&mut stream).await;
                assert!(headers.starts_with("HTTP/1.1 101"), "{}", headers);

                write_masked_text(&mut stream, "arunika_ws_input\r\n").await;
                let mut saw_meta = false;
                let mut saw_echo = false;
                for _ in 0..40 {
                    let (opcode, data) = read_frame(&mut stream).await;
                    if opcode == 2 {
                        if data.first() == Some(&0) {
                            let meta: Value = serde_json::from_slice(&data[1..]).unwrap();
                            assert!(meta["cursor"].as_u64().is_some());
                            saw_meta = true;
                        }
                    } else if opcode == 1 {
                        let text = String::from_utf8_lossy(&data);
                        if text.contains("arunika_ws_input") {
                            saw_echo = true;
                        }
                    }
                    if saw_meta && saw_echo {
                        break;
                    }
                }
                assert!(saw_meta, "meta frame missing");
                assert!(saw_echo, "echoed input missing");
                let _ = stream.shutdown().await;
            }
            {
                let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
                let request = format!(
                    "GET /pty/{}/connect?ticket=invalid HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
                    info.id,
                    addr.port()
                );
                stream.write_all(request.as_bytes()).await.unwrap();
                let headers = read_ws_headers(&mut stream).await;
                assert!(headers.starts_with("HTTP/1.1 403"), "{}", headers);
            }
        })
        .await;
        assert!(outcome.is_ok(), "pty websocket test timed out");
        let _ = remove_pty(&info.id);
        server.abort();
    }
}
