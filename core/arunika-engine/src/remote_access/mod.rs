use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::pairing;
use crate::paths::{arunika_data_dir, arunika_dot_dir, now_ms};
use crate::session::message::emit_event;

static STORE_LOCK: Mutex<()> = Mutex::new(());
static CONFIG_CACHE: OnceLock<Mutex<Option<RemoteAccessConfig>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAccessConfig {
    pub enabled: bool,
    pub bind_hostname: String,
    pub public_url: Option<String>,
    pub allowed_origins: Vec<String>,
    pub require_pairing: bool,
    pub updated_ms: u64,
}

impl Default for RemoteAccessConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_hostname: "127.0.0.1".to_string(),
            public_url: None,
            allowed_origins: Vec::new(),
            require_pairing: true,
            updated_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAccessStatus {
    pub enabled: bool,
    pub bind_hostname: String,
    pub listen_url: Option<String>,
    pub public_url: Option<String>,
    pub allowed_origins: Vec<String>,
    pub require_pairing: bool,
    pub auth_configured: bool,
    pub paired_devices_count: usize,
    pub pending_challenges_count: usize,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAccessPatch {
    pub enabled: Option<bool>,
    #[serde(alias = "bind_hostname")]
    pub bind_hostname: Option<String>,
    #[serde(alias = "public_url")]
    pub public_url: Option<String>,
    #[serde(alias = "allowed_origins")]
    pub allowed_origins: Option<Vec<String>>,
    #[serde(alias = "require_pairing")]
    pub require_pairing: Option<bool>,
}

fn config_cache() -> &'static Mutex<Option<RemoteAccessConfig>> {
    CONFIG_CACHE.get_or_init(|| Mutex::new(None))
}

fn invalidate_cache() {
    if let Ok(mut guard) = config_cache().lock() {
        *guard = None;
    }
}

pub fn default_config_path() -> PathBuf {
    arunika_data_dir().join("remote-access.json")
}

pub fn load_config_from(path: &Path) -> RemoteAccessConfig {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return RemoteAccessConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_config_to(path: &Path, cfg: &RemoteAccessConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

fn cached_config() -> RemoteAccessConfig {
    if let Ok(mut guard) = config_cache().lock() {
        if let Some(cfg) = guard.as_ref() {
            return cfg.clone();
        }
        let loaded = load_config_from(&default_config_path());
        *guard = Some(loaded.clone());
        return loaded;
    }
    load_config_from(&default_config_path())
}

pub fn is_enabled() -> bool {
    cached_config().enabled
}

pub fn requires_pairing() -> bool {
    cached_config().require_pairing
}

pub fn effective_bind_hostname() -> String {
    let cfg = cached_config();
    if cfg.enabled && !cfg.bind_hostname.trim().is_empty() {
        cfg.bind_hostname
    } else {
        "127.0.0.1".to_string()
    }
}

pub fn is_remote_origin_allowed(origin: &str) -> bool {
    let cfg = cached_config();
    if !cfg.enabled {
        return false;
    }
    let trimmed = origin.trim().trim_end_matches('/');
    cfg.allowed_origins
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(trimmed))
}

fn validate_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("URL cannot be empty".to_string());
    }
    if trimmed.contains(char::is_whitespace) {
        return Err("URL cannot contain whitespace".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return Err("URL must use http:// or https://".to_string());
    };
    if rest.is_empty() || rest.starts_with('/') {
        return Err("URL must include a host".to_string());
    }
    Ok(trimmed.to_string())
}

fn validate_origin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed == "*" || trimmed.eq_ignore_ascii_case("null") {
        return Err("Wildcard or null origins are not allowed".to_string());
    }
    let validated = validate_http_url(trimmed)?;
    let after_scheme = validated
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or("");
    if after_scheme.contains('/') || after_scheme.contains('?') || after_scheme.contains('#') {
        return Err("Origin must not contain path, query, or fragment".to_string());
    }
    Ok(validated)
}

fn validate_bind_hostname(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) || trimmed.contains('/') {
        return Err("Invalid bind hostname".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn update_config_at(
    path: &Path,
    patch: RemoteAccessPatch,
) -> Result<RemoteAccessConfig, String> {
    let _g = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut cfg = load_config_from(path);

    if let Some(enabled) = patch.enabled {
        cfg.enabled = enabled;
    }
    if let Some(host) = patch.bind_hostname {
        cfg.bind_hostname = validate_bind_hostname(&host)?;
    }
    if let Some(public_url) = patch.public_url {
        let trimmed = public_url.trim();
        if trimmed.is_empty() {
            cfg.public_url = None;
        } else {
            cfg.public_url = Some(validate_http_url(trimmed)?);
        }
    }
    if let Some(origins) = patch.allowed_origins {
        let mut clean = Vec::with_capacity(origins.len());
        for o in origins {
            let valid = validate_origin(&o)?;
            if !clean.iter().any(|x: &String| x.eq_ignore_ascii_case(&valid)) {
                clean.push(valid);
            }
        }
        cfg.allowed_origins = clean;
    }
    if let Some(req_pair) = patch.require_pairing {
        cfg.require_pairing = req_pair;
    }
    cfg.updated_ms = now_ms();

    save_config_to(path, &cfg)?;
    invalidate_cache();
    Ok(cfg)
}

fn read_listen_url() -> Option<String> {
    let info_path = arunika_dot_dir().join("engine-info.json");
    let raw = std::fs::read_to_string(info_path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    val.get("url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn has_server_password() -> bool {
    std::env::var("Arunika_SERVER_PASSWORD")
        .or_else(|_| std::env::var("ARUNIKA_SERVER_PASSWORD"))
        .map(|p| !p.is_empty())
        .unwrap_or(false)
}

pub fn status_from(cfg: &RemoteAccessConfig, pairing_path: &Path) -> RemoteAccessStatus {
    let (pending, paired) = pairing::active_counts_at(pairing_path);
    RemoteAccessStatus {
        enabled: cfg.enabled,
        bind_hostname: cfg.bind_hostname.clone(),
        listen_url: read_listen_url(),
        public_url: cfg.public_url.clone(),
        allowed_origins: cfg.allowed_origins.clone(),
        require_pairing: cfg.require_pairing,
        auth_configured: has_server_password() || paired > 0,
        paired_devices_count: paired,
        pending_challenges_count: pending,
        updated_ms: cfg.updated_ms,
    }
}

async fn handle_status() -> Response {
    let cfg = cached_config();
    Json(status_from(&cfg, &pairing::default_store_path())).into_response()
}

async fn handle_update(Json(patch): Json<RemoteAccessPatch>) -> Response {
    match update_config_at(&default_config_path(), patch) {
        Ok(cfg) => {
            let status = status_from(&cfg, &pairing::default_store_path());
            emit_event(
                "global",
                "remote_access.updated",
                json!({
                    "enabled": status.enabled,
                    "requirePairing": status.require_pairing,
                    "publicUrl": status.public_url
                }),
            );
            Json(status).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn handle_disable() -> Response {
    let patch = RemoteAccessPatch {
        enabled: Some(false),
        ..Default::default()
    };
    match update_config_at(&default_config_path(), patch) {
        Ok(cfg) => {
            let status = status_from(&cfg, &pairing::default_store_path());
            emit_event(
                "global",
                "remote_access.updated",
                json!({ "enabled": false }),
            );
            Json(status).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route(
            "/api/remote-access",
            get(handle_status)
                .post(handle_update)
                .patch(handle_update)
                .put(handle_update),
        )
        .route(
            "/remote-access",
            get(handle_status)
                .post(handle_update)
                .patch(handle_update)
                .put(handle_update),
        )
        .route(
            "/api/remote",
            get(handle_status)
                .post(handle_update)
                .patch(handle_update)
                .put(handle_update),
        )
        .route(
            "/remote",
            get(handle_status)
                .post(handle_update)
                .patch(handle_update)
                .put(handle_update),
        )
        .route("/api/remote-access/disable", post(handle_disable))
        .route("/remote-access/disable", post(handle_disable))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("arunika_remote_test_{}_{}.json", name, now_ms()))
    }

    #[test]
    fn test_remote_access_update_and_validation() {
        let cfg_path = temp_path("cfg");
        let pair_path = temp_path("pair");

        let cfg = update_config_at(
            &cfg_path,
            RemoteAccessPatch {
                enabled: Some(true),
                bind_hostname: Some("0.0.0.0".to_string()),
                public_url: Some("https://arunika.example.ts.net/".to_string()),
                allowed_origins: Some(vec![
                    "https://app.arunika.dev/".to_string(),
                    "https://app.arunika.dev".to_string(),
                ]),
                require_pairing: Some(true),
            },
        )
        .unwrap();

        assert!(cfg.enabled);
        assert_eq!(cfg.bind_hostname, "0.0.0.0");
        assert_eq!(
            cfg.public_url.as_deref(),
            Some("https://arunika.example.ts.net")
        );
        assert_eq!(cfg.allowed_origins, vec!["https://app.arunika.dev"]);

        let status = status_from(&cfg, &pair_path);
        assert!(status.enabled);
        assert_eq!(status.paired_devices_count, 0);

        let bad_origin = update_config_at(
            &cfg_path,
            RemoteAccessPatch {
                allowed_origins: Some(vec!["*".to_string()]),
                ..Default::default()
            },
        );
        assert!(bad_origin.is_err());

        let bad_scheme = update_config_at(
            &cfg_path,
            RemoteAccessPatch {
                public_url: Some("ftp://bad.host".to_string()),
                ..Default::default()
            },
        );
        assert!(bad_scheme.is_err());

        let _ = std::fs::remove_file(cfg_path);
        let _ = std::fs::remove_file(pair_path);
    }
}
