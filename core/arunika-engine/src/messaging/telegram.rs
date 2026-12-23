use super::{get_active_session_folder, get_active_session_info, read_config};
use crate::files::collect_files_recursive;
use crate::paths::{now_iso, now_ms};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex, OnceLock,
};

#[derive(Debug, Clone, Default)]
pub struct TelegramRuntimeState {
    pub connected: bool,
    pub bot_username: Option<String>,
    pub bot_first_name: Option<String>,
    pub last_active: Option<String>,
    pub last_error: Option<String>,
}

pub static TG_STATE: OnceLock<Mutex<TelegramRuntimeState>> = OnceLock::new();
pub static TG_GENERATION: AtomicU64 = AtomicU64::new(0);

pub async fn verify_telegram_token(tok: &str) -> Response {
    if tok.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "success": false,
                "error": "Bot token is empty"
            })),
        )
            .into_response();
    }
    let url = format!("https://api.telegram.org/bot{}/getMe", tok.trim());
    if let Ok(r) = reqwest::get(&url).await {
        if let Ok(data) = r.json::<Value>().await {
            if data.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let uname = data
                    .pointer("/result/username")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let fname = data
                    .pointer("/result/first_name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Ok(mut guard) = TG_STATE
                    .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
                    .lock()
                {
                    guard.connected = true;
                    guard.bot_username = uname.clone();
                    guard.bot_first_name = fname.clone();
                    guard.last_error = None;
                }
                return Json(json!({
                    "ok": true,
                    "success": true,
                    "botUsername": uname,
                    "botFirstName": fname
                }))
                .into_response();
            }
        }
    }
    Json(json!({
        "ok": false,
        "success": false,
        "error": "Invalid Telegram bot token"
    }))
    .into_response()
}

pub fn start_telegram_worker() {
    let gen = TG_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let cfg = read_config();
    let enabled = cfg
        .pointer("/telegram/enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let token = cfg
        .pointer("/telegram/botToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if !enabled || token.is_empty() {
        if let Ok(mut guard) = TG_STATE
            .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
            .lock()
        {
            guard.connected = false;
        }
        return;
    }

    tokio::spawn(async move {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(35))
            .build()
            .unwrap_or_default();

        let me_url = format!("https://api.telegram.org/bot{}/getMe", token);
        if let Ok(r) = client.get(&me_url).send().await {
            if let Ok(data) = r.json::<Value>().await {
                if data.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    if let Ok(mut guard) = TG_STATE
                        .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
                        .lock()
                    {
                        guard.connected = true;
                        guard.bot_username = data
                            .pointer("/result/username")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        guard.bot_first_name = data
                            .pointer("/result/first_name")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        guard.last_error = None;
                    }
                }
            }
        }

        let mut offset: i64 = load_telegram_offset();
        let mut backoff_secs: u64 = 5;
        while TG_GENERATION.load(Ordering::SeqCst) == gen {
            let poll_url = format!(
                "https://api.telegram.org/bot{}/getUpdates?offset={}&timeout=25",
                token, offset
            );
            match client.get(&poll_url).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if status == reqwest::StatusCode::UNAUTHORIZED {
                        if let Ok(mut guard) = TG_STATE
                            .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
                            .lock()
                        {
                            guard.last_error = Some("token tidak valid".to_string());
                            guard.connected = false;
                        }
                        break;
                    }
                    let body = resp.json::<Value>().await;
                    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                        let wait = body
                            .as_ref()
                            .ok()
                            .and_then(|d| d.pointer("/parameters/retry_after"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(backoff_secs)
                            .min(120);
                        if let Ok(mut guard) = TG_STATE
                            .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
                            .lock()
                        {
                            guard.last_error = Some(format!("HTTP 429 (retry_after={wait}s)"));
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                        backoff_secs = (backoff_secs * 2).min(120);
                        continue;
                    }
                    if status != reqwest::StatusCode::OK {
                        if let Ok(mut guard) = TG_STATE
                            .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
                            .lock()
                        {
                            guard.last_error = Some(format!("HTTP {}", status.as_u16()));
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)).await;
                        backoff_secs = (backoff_secs * 2).min(120);
                        continue;
                    }
                    match body {
                        Ok(data)
                            if data.get("ok").and_then(|v| v.as_bool()) == Some(true)
                                && data.get("result").and_then(|v| v.as_array()).is_some() =>
                        {
                            backoff_secs = 5;
                            let updates = data["result"].as_array().cloned().unwrap_or_default();
                            for upd in updates {
                                let next_offset = upd
                                    .get("update_id")
                                    .and_then(|v| v.as_i64())
                                    .map(|uid| uid + 1);
                                if let Some(msg) = upd.get("message") {
                                    handle_telegram_message(&client, &token, msg).await;
                                }
                                if let Some(off) = next_offset {
                                    offset = off;
                                    save_telegram_offset(offset);
                                }
                            }
                        }
                        _ => {
                            if let Ok(mut guard) = TG_STATE
                                .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
                                .lock()
                            {
                                guard.last_error = Some("Telegram API returned invalid payload".to_string());
                            }
                            tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)).await;
                            backoff_secs = (backoff_secs * 2).min(120);
                        }
                    }
                }
                Err(e) => {
                    let safe_err = sanitize_telegram_error(&e.without_url().to_string(), &token);
                    if let Ok(mut guard) = TG_STATE
                        .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
                        .lock()
                    {
                        guard.last_error = Some(safe_err);
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)).await;
                    backoff_secs = (backoff_secs * 2).min(120);
                }
            }
        }
    });
}

fn sanitize_telegram_error(msg: &str, token: &str) -> String {
    if token.is_empty() {
        msg.to_string()
    } else {
        msg.replace(token, "[REDACTED]")
    }
}

fn telegram_offset_path() -> std::path::PathBuf {
    crate::arunika_dot_dir().join("telegram-offset.json")
}

fn load_telegram_offset() -> i64 {
    let path = telegram_offset_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("offset").and_then(|o| o.as_i64()))
        .unwrap_or(0)
}

fn save_telegram_offset(offset: i64) {
    let path = telegram_offset_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(payload) = serde_json::to_string(&json!({ "offset": offset })) {
        if std::fs::write(&tmp, payload.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub async fn handle_telegram_message(client: &reqwest::Client, token: &str, msg: &Value) {
    handle_telegram_message_on(crate::EngineRuntime::shared(), client, token, msg).await
}

pub async fn handle_telegram_message_on(
    rt: &crate::EngineRuntime,
    client: &reqwest::Client,
    token: &str,
    msg: &Value,
) {
    let chat_id = msg
        .pointer("/chat/id")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if chat_id == 0 {
        return;
    }
    let sender_id = msg
        .pointer("/from/id")
        .and_then(|v| v.as_i64())
        .map(|n| n.to_string())
        .unwrap_or_default();
    let sender_username = msg
        .pointer("/from/username")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let text = msg
        .get("text")
        .or_else(|| msg.get("caption"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if text.is_empty() {
        return;
    }

    let cfg = read_config();
    let allowed = cfg
        .pointer("/telegram/allowedUserId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    if text == "/id" {
        let _ = client
            .post(format!("https://api.telegram.org/bot{}/sendMessage", token))
            .json(&json!({
                "chat_id": chat_id,
                "text": format!("ID pengirim Anda: {}", sender_id)
            }))
            .send()
            .await;
        return;
    }

    let allowed_is_numeric = !allowed.is_empty() && allowed.chars().all(|c| c.is_ascii_digit());
    if !allowed_is_numeric {
        return;
    }
    if sender_id != allowed {
        return;
    }
    if let Some(chat_ids) = cfg.pointer("/telegram/allowedChatIds").and_then(|v| v.as_array()) {
        if !chat_ids.is_empty() {
            let chat_str = chat_id.to_string();
            let chat_allowed = chat_ids.iter().any(|v| {
                v.as_str().map(|s| s.trim() == chat_str).unwrap_or(false)
                    || v.as_i64().map(|n| n == chat_id).unwrap_or(false)
            });
            if !chat_allowed {
                return;
            }
        }
    }
    let _ = sender_username;

    let mut cfg_mut = cfg.clone();
    cfg_mut["telegram"]["activeChatId"] = json!(chat_id.to_string());
    super::write_config(&cfg_mut);

    let target_dir = cfg
        .pointer("/telegram/targetFolder")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| get_active_session_folder())
        .or_else(|| {
            crate::desktop::require_workspace_root()
                .ok()
                .map(|p| p.to_string_lossy().to_string())
        });

    if let Ok(mut guard) = TG_STATE
        .get_or_init(|| Mutex::new(TelegramRuntimeState::default()))
        .lock()
    {
        guard.last_active = Some(now_iso());
    }

    let Some(target_dir) = target_dir else {
        let _ = client
            .post(format!(
                "https://api.telegram.org/bot{}/sendMessage",
                token
            ))
            .json(&json!({
                "chat_id": chat_id,
                "text": "workspace_not_set: Pilih folder kerja di Arunika Desktop terlebih dahulu."
            }))
            .send()
            .await;
        return;
    };

    let reply_text = match text.as_str() {
        "/start" | "/help" => format!(
            "Arunika Desktop Document Agent\nActive Folder: {}\n\nCommands:\n/files - List files in folder\n/status - Engine & folder status\nOr send any instruction to process documents.",
            target_dir
        ),
        "/status" => format!(
            "Arunika Rust Engine Active\nWorkspace: {}",
            target_dir
        ),
        "/files" => {
            let base = Path::new(&target_dir);
            let mut files = Vec::new();
            collect_files_recursive(base, base, &mut files, 50);
            let names: Vec<String> = files
                .into_iter()
                .map(|f| {
                    f.strip_prefix(base)
                        .unwrap_or(&f)
                        .to_string_lossy()
                        .replace('\\', "/")
                })
                .collect();
            if names.is_empty() {
                format!("No files found in {}", target_dir)
            } else {
                format!("Files in {}:\n- {}", target_dir, names.join("\n- "))
            }
        }
        _ => {
            let _ = client
                .post(format!(
                    "https://api.telegram.org/bot{}/sendChatAction",
                    token
                ))
                .json(&json!({ "chat_id": chat_id, "action": "typing" }))
                .send()
                .await;

            let user_tag = if !sender_username.is_empty() {
                format!("[Telegram @{}]", sender_username)
            } else {
                format!("[Telegram {}]", sender_id)
            };

            let active_info = get_active_session_info(Some(&target_dir));
            let (target_sid, dir_to_use) = if let Some((active_sid, active_dir)) = active_info {
                (active_sid, if active_dir.trim().is_empty() { target_dir.clone() } else { active_dir })
            } else {
                (format!("ses_tg_{}", now_ms()), target_dir.clone())
            };

            rt.llm
                .run_session_prompt_sync(&target_sid, &dir_to_use, &text, Some(&user_tag))
                .await
        }
    };

    let _ = client
        .post(format!(
            "https://api.telegram.org/bot{}/sendMessage",
            token
        ))
        .json(&json!({
            "chat_id": chat_id,
            "text": reply_text
        }))
        .send()
        .await;
}
