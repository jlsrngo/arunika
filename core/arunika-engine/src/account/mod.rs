use axum::{
    extract::Path,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountOrg {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountEntry {
    pub id: String,
    pub email: String,
    pub url: String,
    pub access_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_org_id: Option<String>,
    #[serde(default)]
    pub orgs: Vec<AccountOrg>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountsStore {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_account_id: Option<String>,
    #[serde(default)]
    pub accounts: Vec<AccountEntry>,
}

static ACCOUNT_LOCK: Mutex<()> = Mutex::new(());

pub fn accounts_path() -> PathBuf {
    if let Ok(p) = std::env::var("ARUNIKA_ACCOUNTS_PATH") {
        if !p.trim().is_empty() {
            return PathBuf::from(p.trim());
        }
    }
    arunika_contracts::paths::arunika_data_dir().join("accounts.json")
}

fn read_store_unlocked(path: &std::path::Path) -> AccountsStore {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return AccountsStore::default();
    };
    serde_json::from_str::<AccountsStore>(&raw).unwrap_or_default()
}

fn write_store_unlocked(path: &std::path::Path, store: &AccountsStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

pub fn load_accounts() -> AccountsStore {
    let _g = ACCOUNT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read_store_unlocked(&accounts_path())
}

pub fn active_account() -> Option<AccountEntry> {
    let store = load_accounts();
    let active_id = store.active_account_id.as_deref()?;
    store.accounts.into_iter().find(|a| a.id == active_id)
}

pub fn upsert_account(entry: AccountEntry, make_active: bool) -> Result<(), String> {
    let _g = ACCOUNT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = accounts_path();
    let mut store = read_store_unlocked(&path);
    let id = entry.id.clone();
    if let Some(existing) = store.accounts.iter_mut().find(|a| a.id == id) {
        *existing = entry;
    } else {
        store.accounts.push(entry);
    }
    if make_active || store.active_account_id.is_none() {
        store.active_account_id = Some(id);
    }
    write_store_unlocked(&path, &store)
}

pub fn set_active_org(account_id: &str, org_id: Option<&str>) -> Result<AccountEntry, String> {
    let _g = ACCOUNT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = accounts_path();
    let mut store = read_store_unlocked(&path);
    let Some(acc) = store.accounts.iter_mut().find(|a| a.id == account_id) else {
        return Err(format!("Account '{}' not found", account_id));
    };
    acc.active_org_id = org_id.map(|s| s.to_string());
    let updated = acc.clone();
    store.active_account_id = Some(account_id.to_string());
    write_store_unlocked(&path, &store)?;
    Ok(updated)
}

pub fn remove_account(account_id: &str) -> Result<bool, String> {
    let _g = ACCOUNT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = accounts_path();
    let mut store = read_store_unlocked(&path);
    let before = store.accounts.len();
    store.accounts.retain(|a| a.id != account_id);
    if store.active_account_id.as_deref() == Some(account_id) {
        store.active_account_id = store.accounts.first().map(|a| a.id.clone());
    }
    let removed = store.accounts.len() < before;
    write_store_unlocked(&path, &store)?;
    Ok(removed)
}

pub async fn start_device_login(server_url: &str) -> Result<Value, String> {
    let base = server_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Missing server url".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(format!("{}/oauth/device/code", base))
        .json(&json!({ "client_id": "arunika" }))
        .send()
        .await
        .map_err(|e| format!("Device login request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Device login returned status {}", resp.status()));
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

pub async fn poll_device_login(server_url: &str, device_code: &str) -> Result<Value, String> {
    let base = server_url.trim().trim_end_matches('/');
    if base.is_empty() || device_code.trim().is_empty() {
        return Err("Missing server url or device_code".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(format!("{}/oauth/device/token", base))
        .json(&json!({
            "client_id": "arunika",
            "device_code": device_code,
            "grant_type": "urn:ietf:params:oauth:grant-type:device_code"
        }))
        .send()
        .await
        .map_err(|e| format!("Device poll failed: {}", e))?;
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
        let status = match err {
            "authorization_pending" => "pending",
            "slow_down" => "slow",
            "expired_token" => "expired",
            "access_denied" => "denied",
            _ => "error",
        };
        return Ok(json!({ "status": status, "error": err }));
    }
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing access_token in device token response".to_string())?
        .to_string();
    let email = val
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("user@arunika")
        .to_string();
    let account_id = val
        .get("account_id")
        .or_else(|| val.get("accountId"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| crate::paths::gen_id("acc"));
    let expires_at = val
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .map(|s| crate::paths::now_ms() / 1000 + s);
    let orgs: Vec<AccountOrg> = val
        .get("orgs")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let active_org_id = orgs.first().map(|o| o.id.clone());

    let entry = AccountEntry {
        id: account_id,
        email,
        url: base.to_string(),
        access_token,
        refresh_token: val
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        expires_at,
        active_org_id,
        orgs,
    };
    upsert_account(entry.clone(), true)?;
    Ok(json!({ "status": "success", "account": entry }))
}

pub async fn fetch_active_org_config() -> Option<Value> {
    let acc = active_account()?;
    let org_id = acc.active_org_id?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;
    let url = format!(
        "{}/api/org/{}/config",
        acc.url.trim_end_matches('/'),
        org_id
    );
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", acc.access_token))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    val.get("config")
        .filter(|v| v.is_object())
        .cloned()
        .or_else(|| if val.is_object() { Some(val) } else { None })
}

async fn handle_list_accounts() -> Response {
    Json(load_accounts()).into_response()
}

async fn handle_account_login(Json(body): Json<Value>) -> Response {
    let url = body
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://opencode.ai");
    match start_device_login(url).await {
        Ok(val) => Json(val).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

async fn handle_account_poll(Json(body): Json<Value>) -> Response {
    let url = body
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://opencode.ai");
    let code = body
        .get("deviceCode")
        .or_else(|| body.get("device_code"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match poll_device_login(url, code).await {
        Ok(val) => Json(val).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

async fn handle_account_active(Json(body): Json<Value>) -> Response {
    let Some(account_id) = body
        .get("accountId")
        .or_else(|| body.get("account_id"))
        .and_then(|v| v.as_str())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing accountId" })),
        )
            .into_response();
    };
    let org_id = body
        .get("orgId")
        .or_else(|| body.get("org_id"))
        .and_then(|v| v.as_str());
    match set_active_org(account_id, org_id) {
        Ok(acc) => Json(acc).into_response(),
        Err(err) => (StatusCode::NOT_FOUND, Json(json!({ "error": err }))).into_response(),
    }
}

async fn handle_account_remove(Path(id): Path<String>) -> Response {
    match remove_account(&id) {
        Ok(removed) => Json(json!({ "removed": removed })).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": err })),
        )
            .into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route("/api/account", get(handle_list_accounts))
        .route("/account", get(handle_list_accounts))
        .route("/api/account/login", post(handle_account_login))
        .route("/account/login", post(handle_account_login))
        .route("/api/account/poll", post(handle_account_poll))
        .route("/account/poll", post(handle_account_poll))
        .route("/api/account/active", post(handle_account_active))
        .route("/account/active", post(handle_account_active))
        .route("/api/account/:id", delete(handle_account_remove))
        .route("/account/:id", delete(handle_account_remove))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[tokio::test]
    async fn test_account_device_login_poll_org_switch_and_remote_config() {
        let dir = std::env::temp_dir().join(format!(
            "arunika_acc_test_{}",
            crate::paths::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let acc_path = dir.join("accounts.json");
        std::env::set_var("ARUNIKA_ACCOUNTS_PATH", &acc_path);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for idx in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let (status, body) = if req_str.starts_with("POST /oauth/device/code") {
                    (
                        "200 OK",
                        r#"{"device_code":"dev_1","user_code":"ABCD-1234","interval":1}"#,
                    )
                } else if req_str.starts_with("POST /oauth/device/token") && idx == 1 {
                    ("200 OK", r#"{"error":"authorization_pending"}"#)
                } else if req_str.starts_with("POST /oauth/device/token") {
                    (
                        "200 OK",
                        r#"{"access_token":"acc_tok_1","email":"dev@arunika.ai","account_id":"acc_1","expires_in":3600,"orgs":[{"id":"org_1","name":"Acme"}]}"#,
                    )
                } else if req_str.starts_with("GET /api/org/org_1/config") {
                    ("200 OK", r#"{"config":{"model":"org/default"}}"#)
                } else {
                    ("404 Not Found", "{}")
                };
                let resp = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let base_url = format!("http://{}", addr);
        let started = start_device_login(&base_url).await.unwrap();
        assert_eq!(started["device_code"], "dev_1");

        let pending = poll_device_login(&base_url, "dev_1").await.unwrap();
        assert_eq!(pending["status"], "pending");

        let ok = poll_device_login(&base_url, "dev_1").await.unwrap();
        assert_eq!(ok["status"], "success");
        assert_eq!(active_account().unwrap().email, "dev@arunika.ai");

        let org_cfg = fetch_active_org_config().await.unwrap();
        assert_eq!(org_cfg["model"], "org/default");

        let switched = set_active_org("acc_1", Some("org_1")).unwrap();
        assert_eq!(switched.active_org_id.as_deref(), Some("org_1"));
        assert!(remove_account("acc_1").unwrap());
        assert!(active_account().is_none());

        std::env::remove_var("ARUNIKA_ACCOUNTS_PATH");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
