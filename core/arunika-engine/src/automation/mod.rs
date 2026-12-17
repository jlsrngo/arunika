use axum::{
    extract::{Path as AxumPath, Query},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::paths::{arunika_data_dir, gen_id, normalize_workspace_path, now_ms};

static STORE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationItem {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub directory: String,
    pub interval_secs: u64,
    pub enabled: bool,
    pub created_ms: u64,
    pub last_run_ms: Option<u64>,
    pub next_run_ms: Option<u64>,
    pub last_status: Option<String>,
    pub last_output: Option<String>,
}

fn default_store_path() -> PathBuf {
    arunika_data_dir().join("automations.json")
}

pub fn load_automations_from(path: &Path) -> Vec<AutomationItem> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_automations_to(path: &Path, items: &[AutomationItem]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

pub fn create_automation_at(
    path: &Path,
    name: &str,
    prompt: &str,
    directory: &str,
    interval_secs: u64,
    enabled: bool,
) -> Result<AutomationItem, String> {
    if name.trim().is_empty() || prompt.trim().is_empty() {
        return Err("Automation name and prompt are required".to_string());
    }
    let interval = interval_secs.max(60);
    let now = now_ms();
    let item = AutomationItem {
        id: gen_id("auto"),
        name: name.trim().to_string(),
        prompt: prompt.trim().to_string(),
        directory: normalize_workspace_path(directory),
        interval_secs: interval,
        enabled,
        created_ms: now,
        last_run_ms: None,
        next_run_ms: if enabled {
            Some(now + interval * 1000)
        } else {
            None
        },
        last_status: None,
        last_output: None,
    };
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut items = load_automations_from(path);
    items.push(item.clone());
    save_automations_to(path, &items)?;
    Ok(item)
}

pub fn toggle_automation_at(
    path: &Path,
    id: &str,
    enabled: Option<bool>,
) -> Result<AutomationItem, String> {
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut items = load_automations_from(path);
    let Some(item) = items.iter_mut().find(|a| a.id == id) else {
        return Err("Automation not found".to_string());
    };
    let next_enabled = enabled.unwrap_or(!item.enabled);
    item.enabled = next_enabled;
    item.next_run_ms = if next_enabled {
        Some(now_ms() + item.interval_secs * 1000)
    } else {
        None
    };
    let cloned = item.clone();
    save_automations_to(path, &items)?;
    Ok(cloned)
}

pub fn delete_automation_at(path: &Path, id: &str) -> Result<bool, String> {
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut items = load_automations_from(path);
    let before = items.len();
    items.retain(|a| a.id != id);
    if items.len() == before {
        return Err("Automation not found".to_string());
    }
    save_automations_to(path, &items)?;
    Ok(true)
}

pub async fn run_automation_now(id: &str) -> Result<AutomationItem, String> {
    run_automation_now_on(crate::EngineRuntime::shared(), id).await
}

pub async fn run_automation_now_on(
    rt: &crate::EngineRuntime,
    id: &str,
) -> Result<AutomationItem, String> {
    let path = default_store_path();
    let target = {
        let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
        let items = load_automations_from(&path);
        items
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| "Automation not found".to_string())?
    };

    let run_sid = gen_id("ses_auto");
    let now = now_ms();
    rt.session_state.with_store(|store| {
        store.sessions.insert(
            run_sid.clone(),
            json!({
                "id": run_sid,
                "title": format!("Automation: {}", target.name),
                "directory": target.directory,
                "time": { "created": now, "updated": now }
            }),
        );
        rt.session_state.save_store(store);
    });

    let reply = rt
        .llm
        .run_session_prompt_sync(&run_sid, &target.directory, &target.prompt, Some("automation"))
        .await;

    let snippet: String = reply.chars().take(500).collect();
    let finished = now_ms();
    let updated = {
        let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
        let mut items = load_automations_from(&path);
        let Some(item) = items.iter_mut().find(|a| a.id == id) else {
            return Err("Automation not found".to_string());
        };
        item.last_run_ms = Some(finished);
        item.next_run_ms = if item.enabled {
            Some(finished + item.interval_secs * 1000)
        } else {
            None
        };
        item.last_status = Some(if reply.starts_with("[Error") {
            "error".to_string()
        } else {
            "ok".to_string()
        });
        item.last_output = Some(snippet);
        let cloned = item.clone();
        save_automations_to(&path, &items)?;
        cloned
    };

    rt.events.emit(
        &updated.directory,
        "automation.executed",
        json!({
            "id": updated.id,
            "sessionID": run_sid,
            "status": updated.last_status
        }),
    );

    Ok(updated)
}

pub fn spawn_scheduler() {
    spawn_scheduler_for(crate::EngineRuntime::shared().clone());
}

pub fn spawn_scheduler_for(rt: std::sync::Arc<crate::EngineRuntime>) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(30));
        loop {
            ticker.tick().await;
            let now = now_ms();
            let due_ids: Vec<String> = {
                let Ok(_g) = STORE_LOCK.lock() else {
                    continue;
                };
                load_automations_from(&default_store_path())
                    .into_iter()
                    .filter(|a| {
                        a.enabled
                            && a.next_run_ms.map(|t| now >= t).unwrap_or(false)
                    })
                    .map(|a| a.id)
                    .collect()
            };
            for id in due_ids {
                let _ = run_automation_now_on(&rt, &id).await;
            }
        }
    });
}

fn extract_dir(q: &HashMap<String, String>, headers: &HeaderMap) -> String {
    headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or("")
        .to_string()
}

async fn handle_list(Query(q): Query<HashMap<String, String>>, headers: HeaderMap) -> Response {
    let dir = extract_dir(&q, &headers);
    let norm = if dir.trim().is_empty() {
        String::new()
    } else {
        normalize_workspace_path(&dir)
    };
    let items: Vec<AutomationItem> = load_automations_from(&default_store_path())
        .into_iter()
        .filter(|a| norm.is_empty() || a.directory.eq_ignore_ascii_case(&norm))
        .collect();
    Json(items).into_response()
}

async fn handle_create(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let prompt = body.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
    let dir = body
        .get("directory")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| extract_dir(&q, &headers));
    let interval_secs = body
        .get("interval_secs")
        .or_else(|| body.get("intervalSecs"))
        .and_then(|v| v.as_u64())
        .unwrap_or(3600);
    let enabled = body
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    match create_automation_at(
        &default_store_path(),
        name,
        prompt,
        &dir,
        interval_secs,
        enabled,
    ) {
        Ok(item) => Json(item).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_delete(AxumPath(id): AxumPath<String>) -> Response {
    match delete_automation_at(&default_store_path(), &id) {
        Ok(ok) => Json(json!({ "deleted": ok })).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_toggle(
    AxumPath(id): AxumPath<String>,
    body: Option<Json<Value>>,
) -> Response {
    let enabled = body
        .as_ref()
        .and_then(|b| b.get("enabled"))
        .and_then(|v| v.as_bool());
    match toggle_automation_at(&default_store_path(), &id, enabled) {
        Ok(item) => Json(item).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_run(
    rt: Option<axum::Extension<std::sync::Arc<crate::EngineRuntime>>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let res = match rt {
        Some(axum::Extension(r)) => run_automation_now_on(&r, &id).await,
        None => run_automation_now(&id).await,
    };
    match res {
        Ok(item) => Json(item).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route("/api/automation", get(handle_list).post(handle_create))
        .route("/automation", get(handle_list).post(handle_create))
        .route("/api/automation/:id", delete(handle_delete))
        .route("/automation/:id", delete(handle_delete))
        .route("/api/automation/:id/toggle", post(handle_toggle))
        .route("/automation/:id/toggle", post(handle_toggle))
        .route("/api/automation/:id/run", post(handle_run))
        .route("/automation/:id/run", post(handle_run))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_automation_crud_and_toggle() {
        let store_path =
            std::env::temp_dir().join(format!("arunika_auto_test_{}.json", now_ms()));
        let created = create_automation_at(
            &store_path,
            "Daily Digest",
            "Summarize workspace changes",
            ".",
            120,
            true,
        )
        .unwrap();
        assert!(created.enabled);
        assert!(created.next_run_ms.is_some());

        let list = load_automations_from(&store_path);
        assert_eq!(list.len(), 1);

        let toggled = toggle_automation_at(&store_path, &created.id, Some(false)).unwrap();
        assert!(!toggled.enabled);
        assert!(toggled.next_run_ms.is_none());

        assert!(delete_automation_at(&store_path, &created.id).unwrap());
        assert!(load_automations_from(&store_path).is_empty());

        let _ = std::fs::remove_file(store_path);
    }
}
